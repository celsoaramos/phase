//! CR 115.1 + CR 608.2d: two announced creatures of one opponent that meet different
//! fates, that player deciding which is which.
//!
//! - "Choose two target creatures controlled by the same opponent. That player chooses
//!   one of those creatures. ~ deals 5 damage to that creature, and the other can't
//!   block this turn." (Trial of Agony)
//! - "Choose two target creatures controlled by the same opponent. That player chooses
//!   and sacrifices one of those creatures. Put a -1/-1 counter on the other."
//!   (Retribution)
//! - "Choose two target creatures controlled by the same player. Their controller
//!   chooses and sacrifices one of them. Return the other to its owner's hand."
//!   (Barrin's Spite)
//!
//! The choice hands the chosen target to the instruction after it, and the other target
//! to the one after that, the same shape as Cannibalize's "one of those … the other".

use nom::branch::alt;
use nom::bytes::complete::{tag, take_until};
use nom::combinator::{all_consuming, opt, rest, value};
use nom::sequence::{preceded, terminated};
use nom::Parser;

use super::parse_effect_chain;
use crate::parser::oracle_nom::error::OracleResult;
use crate::types::ability::{
    AbilityDefinition, AbilityKind, CardSelectionMode, ControllerRef, Effect, MultiTargetSpec,
    QuantityExpr, SacrificeSelection, SharedQualityRelation, SubAbilityLink, TargetFilter,
    TypedFilter, ZoneChoiceCandidateSource, ZoneChoiceChooser, ZoneOwner,
};
use crate::types::game_state_kinds::TargetSelectionConstraint;
use crate::types::zones::Zone;

/// What happens to the creature that player picks.
#[derive(Clone)]
enum PickedFate<'a> {
    Sacrificed,
    /// A later instruction about "that creature".
    Instructed(&'a str),
}

/// Whose two creatures: one opponent's, or any one player's.
fn same_controller(input: &str) -> OracleResult<'_, Option<ControllerRef>> {
    alt((
        value(Some(ControllerRef::Opponent), tag("opponent")),
        value(None, tag("player")),
    ))
    .parse(input)
}

fn two_fates(input: &str) -> OracleResult<'_, (Option<ControllerRef>, PickedFate<'_>, &str)> {
    let (input, _) = tag("choose two target creatures controlled by the same ").parse(input)?;
    let (input, controller) = terminated(same_controller, tag(". ")).parse(input)?;
    let (input, _) = alt((
        tag("that player chooses "),
        tag("their controller chooses "),
    ))
    .parse(input)?;
    let (input, sacrificed) = opt(tag("and sacrifices ")).parse(input)?;
    let (input, _) = alt((tag("one of those creatures. "), tag("one of them. "))).parse(input)?;
    if sacrificed.is_some() {
        return Ok(("", (controller, PickedFate::Sacrificed, input)));
    }
    let (after, picked) = take_until("the other ").parse(input)?;
    let (_, picked) = terminated(
        alt((take_until(". "), take_until(", and "))),
        alt((
            value((), (tag(". "), opt(tag("and ")))),
            value((), tag(", and ")),
        )),
    )
    .parse(picked)?;
    Ok(("", (controller, PickedFate::Instructed(picked), after)))
}

/// An instruction about "the other", restated about "that creature".
fn restate_the_other(instruction: &str) -> Option<String> {
    let as_subject: OracleResult<'_, &str> =
        all_consuming(preceded(tag("the other "), rest)).parse(instruction);
    if let Ok((_, predicate)) = as_subject {
        return Some(format!("that creature {predicate}"));
    }
    let as_recipient: OracleResult<'_, &str> = all_consuming(terminated(
        take_until(" on the other"),
        (tag(" on the other"), opt(tag("."))),
    ))
    .parse(instruction);
    if let Ok((_, instruction)) = as_recipient {
        return Some(format!("{instruction} on that creature"));
    }
    // "return the other to its owner's hand" (Barrin's Spite): the other as the
    // instruction's object.
    let as_object: OracleResult<'_, (&str, &str)> = all_consuming((
        terminated(take_until(" the other"), tag(" the other")),
        rest,
    ))
    .parse(instruction);
    let (_, (verb, tail)) = as_object.ok()?;
    Some(format!("{verb} that creature{tail}"))
}

/// The whole block, one sentence per element, already joined with ". ".
pub(super) fn try_parse(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let lower = text.trim().trim_end_matches('.').to_lowercase();
    let (_, (controller, picked, other)) = all_consuming(two_fates).parse(&lower).ok()?;
    let mut picked = match picked {
        PickedFate::Sacrificed => AbilityDefinition::new(
            kind,
            Effect::Sacrifice {
                target: TargetFilter::ParentTarget,
                count: SacrificeSelection::Count(QuantityExpr::Fixed { value: 1 }),
                min_count: 0,
            },
        ),
        PickedFate::Instructed(instruction) => parse_effect_chain(instruction, kind),
    };
    let other = parse_effect_chain(&restate_the_other(other)?, kind);
    if picked.sub_ability.is_some() {
        return None;
    }
    picked.sub_ability = Some(Box::new(other));
    let mut choice = AbilityDefinition::new(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Battlefield,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Controller,
            filter: None,
            chooser: ZoneChoiceChooser::AnnouncedTargetsController,
            candidate_source: ZoneChoiceCandidateSource::ParentTargets,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: CardSelectionMode::Chosen,
            constraint: None,
        },
    );
    choice.sub_ability = Some(Box::new(picked));
    choice.sub_link = SubAbilityLink::SequentialSibling;
    let mut announce = AbilityDefinition::new(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Typed(match controller {
                Some(controller) => TypedFilter::creature().controller(controller),
                None => TypedFilter::creature(),
            }),
        },
    )
    .multi_target(MultiTargetSpec::fixed(2, 2));
    announce
        .target_constraints
        .push(TargetSelectionConstraint::ObjectControllers {
            relation: SharedQualityRelation::Shares,
        });
    announce.sub_ability = Some(Box::new(choice));
    announce.sub_link = SubAbilityLink::SequentialSibling;
    // The clause that heads the block carries no target count of its own, so the
    // targets are declared one step in.
    let mut head = AbilityDefinition::new(kind, Effect::NoOp);
    head.sub_ability = Some(Box::new(announce));
    Some(head)
}
