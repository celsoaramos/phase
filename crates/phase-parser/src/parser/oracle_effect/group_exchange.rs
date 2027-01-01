//! CR 701.12a + CR 608.2d: exchanges of control whose permanents are chosen as the
//! instruction resolves, by one or both sides, instead of being targeted.
//!
//! - "You and target player exchange control of the creature you each control with the
//!   greatest mana value. Then exchange control of artifacts the same way. If two or
//!   more permanents a player controls are tied for greatest, their controller chooses
//!   one of them." (Juxtapose)
//! - "Choose any number of creatures target player controls. Choose the same number of
//!   creatures another target player controls. Those players exchange control of those
//!   creatures." (Cultural Exchange)
//!
//! Both lower to a battlefield choice that publishes the chosen permanents as the
//! chain's tracked set, followed by an `ExchangeControl` over that set.

use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{all_consuming, opt, value};
use nom::sequence::{delimited, preceded, terminated};
use nom::Parser;

use crate::parser::oracle_nom::error::OracleError;
use crate::parser::oracle_nom::error::OracleResult;
use crate::types::ability::{
    AbilityDefinition, AbilityKind, AggregateFunction, CardSelectionMode, CardTypeSetSource,
    ChooseFromZoneConstraint, ChosenGroupId, Comparator, ControllerRef, Effect, FilterProp,
    ObjectProperty, PerPlayerScope, PropertyAggregate, QuantityExpr, QuantityRef, SubAbilityLink,
    TargetFilter, TypeFilter, TypedFilter, ZoneChoiceCandidateSource, ZoneChoiceChooser, ZoneOwner,
};
use crate::types::identifiers::TrackedSetId;
use crate::types::zones::Zone;

/// The whole block, one sentence per element, already joined with ". ".
pub(super) fn try_parse(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let lower = text.trim().to_lowercase();
    if let Ok((_, (first, second))) = all_consuming(greatest_each_controls).parse(&lower) {
        let mut steps = vec![target_player(kind, TargetFilter::Player)];
        for permanents in [first, second] {
            steps.push(each_side_picks_greatest(kind, permanents)?);
            steps.push(exchange_chosen(kind));
        }
        return Some(chain(steps));
    }
    let (_, permanents) = all_consuming(same_number_of_each).parse(&lower).ok()?;
    let groups = [0, 1].map(ChosenGroupId::declared_player);
    let mut first = target_player(kind, TargetFilter::Player);
    first.declares_chosen_group = Some(groups[0]);
    let mut second = target_player(
        kind,
        TargetFilter::Typed(
            TypedFilter::default().properties(vec![FilterProp::OtherThanEarlierTargets]),
        ),
    );
    second.declares_chosen_group = Some(groups[1]);
    let pool = TargetFilter::Or {
        filters: groups
            .map(|group| {
                TargetFilter::Typed(
                    TypedFilter::new(permanents.clone())
                        .controller(ControllerRef::DeclaredPlayer { group }),
                )
            })
            .to_vec(),
    };
    let pick = AbilityDefinition::new(
        kind,
        Effect::ChooseFromZone {
            count: u32::MAX,
            zone: Zone::Battlefield,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::AllOwners,
            filter: Some(pool),
            chooser: ZoneChoiceChooser::Controller,
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: true,
            selection: CardSelectionMode::Chosen,
            constraint: Some(ChooseFromZoneConstraint::SameNumberPerController),
        },
    );
    // The clause that heads the block carries neither a declared group nor its own
    // target count ("any number of creatures" is the later choice's), so the first
    // player is declared one step in.
    let head = AbilityDefinition::new(kind, Effect::NoOp);
    Some(chain(vec![
        head,
        first,
        second,
        pick,
        exchange_chosen(kind),
    ]))
}

fn plural_permanents(input: &str) -> OracleResult<'_, TypeFilter> {
    alt((
        value(TypeFilter::Creature, tag("creatures")),
        value(TypeFilter::Artifact, tag("artifacts")),
        value(TypeFilter::Enchantment, tag("enchantments")),
        value(TypeFilter::Land, tag("lands")),
        value(TypeFilter::Permanent, tag("permanents")),
    ))
    .parse(input)
}

fn singular_permanent(input: &str) -> OracleResult<'_, TypeFilter> {
    alt((
        value(TypeFilter::Creature, tag("creature")),
        value(TypeFilter::Artifact, tag("artifact")),
        value(TypeFilter::Enchantment, tag("enchantment")),
        value(TypeFilter::Land, tag("land")),
        value(TypeFilter::Permanent, tag("permanent")),
    ))
    .parse(input)
}

fn greatest_each_controls(input: &str) -> OracleResult<'_, (TypeFilter, TypeFilter)> {
    let (input, first) = delimited(
        tag("you and target player exchange control of the "),
        singular_permanent,
        tag(" you each control with the greatest mana value"),
    )
    .parse(input)?;
    let (input, second) = delimited(
        (tag(". "), opt(tag("then ")), tag("exchange control of ")),
        plural_permanents,
        tag(" the same way"),
    )
    .parse(input)?;
    let (input, _) = (
        tag(". if two or more permanents a player controls are tied for greatest"),
        tag(", their controller chooses one of them"),
        opt(tag(".")),
    )
        .parse(input)?;
    Ok((input, (first, second)))
}

fn same_number_of_each(input: &str) -> OracleResult<'_, TypeFilter> {
    let (rest, permanents) = delimited(
        tag("choose any number of "),
        plural_permanents,
        tag(" target player controls. "),
    )
    .parse(input)?;
    let (rest, same) = delimited(
        tag("choose the same number of "),
        plural_permanents,
        tag(" another target player controls. "),
    )
    .parse(rest)?;
    let (rest, exchanged) = preceded(
        tag("those players exchange control of those "),
        terminated(plural_permanents, opt(tag("."))),
    )
    .parse(rest)?;
    if same != permanents || exchanged != permanents {
        return Err(nom::Err::Error(OracleError::new(
            input,
            nom::error::ErrorKind::Verify,
        )));
    }
    Ok((rest, permanents))
}

fn target_player(kind: AbilityKind, target: TargetFilter) -> AbilityDefinition {
    AbilityDefinition::new(kind, Effect::TargetOnly { target })
}

/// CR 202.3 + CR 608.2d: you and the target player each pick, among the permanents of
/// that type they control with the greatest mana value.
fn each_side_picks_greatest(
    kind: AbilityKind,
    permanents: TypeFilter,
) -> Option<AbilityDefinition> {
    let theirs = TypedFilter::new(permanents).controller(ControllerRef::ScopedPlayer);
    let greatest = FilterProp::Cmc {
        comparator: Comparator::EQ,
        value: QuantityExpr::Ref {
            qty: QuantityRef::PropertyAggregate(
                PropertyAggregate::new(
                    AggregateFunction::Max,
                    ObjectProperty::ManaValue,
                    CardTypeSetSource::Objects {
                        filter: TargetFilter::Typed(theirs.clone()),
                    },
                )
                .ok()?,
            ),
        },
    };
    Some(AbilityDefinition::new(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Battlefield,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Each(PerPlayerScope::ControllerAndTargetedPlayers),
            filter: Some(TargetFilter::Typed(theirs.properties(vec![greatest]))),
            chooser: ZoneChoiceChooser::OwningPlayer,
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: CardSelectionMode::Chosen,
            constraint: None,
        },
    ))
}

fn exchange_chosen(kind: AbilityKind) -> AbilityDefinition {
    let chosen = TargetFilter::TrackedSet {
        id: TrackedSetId(0),
    };
    AbilityDefinition::new(
        kind,
        Effect::ExchangeControl {
            target_a: chosen.clone(),
            target_b: chosen,
        },
    )
}

fn chain(steps: Vec<AbilityDefinition>) -> AbilityDefinition {
    steps
        .into_iter()
        .rev()
        .reduce(|next, mut step| {
            let mut next = next;
            next.sub_link = SubAbilityLink::SequentialSibling;
            step.sub_ability = Some(Box::new(next));
            step
        })
        .expect("a group exchange has steps")
}
