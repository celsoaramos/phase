//! Instructions printed over several clauses whose later clauses name what an earlier
//! one set apart, read together because no clause stands on its own.
//!
//! - CR 701.24 + CR 608.2d: "Each player chooses up to seven cards in their hand, then
//!   shuffles the rest into their library." (Worldpurge)
//! - CR 701.20a: "Target opponent reveals cards from the top of their library until an
//!   artifact card or X cards are revealed, whichever comes first. If an artifact card
//!   is revealed this way, put it onto the battlefield under your control and sacrifice
//!   this artifact. Put the rest of the revealed cards into that player's graveyard."
//!   (Thought Dissector)
//! - CR 613.1: "This artifact becomes a 9/9 Phyrexian Construct artifact creature, loses
//!   all abilities, and gains indestructible and toxic 9." (Monument to Perfection)
//! - CR 607.2: "Exile target card … from an opponent's graveyard. Search that player's
//!   graveyard, hand, and library … Then that player shuffles. For as long as you control
//!   ~, you may play one of the exiled cards …" (Kotose, the Silent Spider)
//! - CR 601.2b: "Destroy target artifact. For each additional {1}{R} you paid, destroy
//!   another target artifact. For each additional {1}{G} you paid, destroy another target
//!   artifact, and you gain 1 life." (Primitive Justice)
//! - CR 608.2d: "Each player exiles X permanents they control and/or cards from their
//!   hand, where X is the number of despair counters on this enchantment." (Descent into
//!   Madness)

use nom::branch::alt;
use nom::bytes::complete::{is_not, tag, take_until};
use nom::character::complete::char;
use nom::combinator::{all_consuming, map, opt, recognize, rest, value};
use nom::multi::many1;
use nom::sequence::{delimited, preceded, terminated};
use nom::Parser;

use super::parse_effect_chain;
use crate::parser::oracle_nom::error::{oracle_err, OracleResult};
use crate::parser::oracle_nom::primitives as nom_primitives;
use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, AdditionalCostOrigin, ControllerRef,
    DigRestOrder, Effect, FilterProp, LibraryShuffleMode, MultiTargetSpec, ObjectScope,
    PlayerFilter, PlayerScope, QuantityExpr, QuantityRef, RevealUntilDisposition,
    SacrificeSelection, SubAbilityLink, TargetChoiceTiming, TargetFilter, TypeFilter, TypedFilter,
};
use crate::types::zones::{EtbTapState, Zone};

/// The whole block, one clause per element, already joined with ". ".
pub(super) fn try_parse(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let text = text.trim().trim_end_matches('.');
    let lower = text.to_lowercase();
    if let Some(block) =
        rebuilt_permanent(text, &lower, kind).or_else(|| strip_and_borrow_copies(&lower, kind))
    {
        return Some(block);
    }
    let (_, block) = all_consuming(alt((
        map(hand_keepers, |kept| shuffle_the_rest_of_hand(kept, kind)),
        map(capped_reveal, |hit| capped_reveal_block(hit, kind)),
        map(mixed_exile, |count| mixed_exile_step(count, kind)),
        map(one_more_per_payment, |life| {
            one_more_per_payment_block(life, kind)
        }),
    )))
    .parse(&lower)
    .ok()?;
    Some(block)
}

fn step(kind: AbilityKind, effect: Effect, next: Option<AbilityDefinition>) -> AbilityDefinition {
    let mut def = AbilityDefinition::new(kind, effect);
    def.sub_ability = next.map(Box::new);
    def.sub_link = SubAbilityLink::SequentialSibling;
    def
}

fn move_to(destination: Zone, target: TargetFilter, origin: Option<Zone>) -> Effect {
    Effect::ChangeZone {
        actor: Default::default(),
        origin,
        destination,
        target,
        owner_library: false,
        library_shuffle: LibraryShuffleMode::PerObject,
        enter_transformed: false,
        enters_under: None,
        enter_tapped: EtbTapState::Unspecified,
        enters_attacking: false,
        up_to: false,
        enter_with_counters: Vec::new(),
        conditional_enter_with_counters: Vec::new(),
        face_down_profile: None,
        enters_modified_if: None,
    }
}

// ---------------------------------------------------------------------------
// Keeping some of a hand and shuffling the rest away
// ---------------------------------------------------------------------------

/// How many cards a player may keep: exactly that many, or up to it.
struct Kept {
    most: i32,
    up_to: bool,
}

fn hand_keepers(input: &str) -> OracleResult<'_, Kept> {
    let (input, _) = tag("each player chooses ").parse(input)?;
    let (input, up_to) = opt(tag("up to ")).parse(input)?;
    let (input, most) = nom_primitives::parse_number(input)?;
    let (input, _) = (
        alt((tag(" cards"), tag(" card"))),
        tag(" in their hand"),
        alt((tag(". "), tag(", then "))),
        alt((tag("shuffles "), tag("shuffle "))),
        tag("the rest into their library"),
    )
        .parse(input)?;
    Ok((
        input,
        Kept {
            most: i32::try_from(most).map_err(|_| oracle_err(input))?,
            up_to: up_to.is_some(),
        },
    ))
}

/// CR 608.2d: keeping N cards and shuffling the rest is shuffling all but N of them,
/// chosen by that player; one who may keep fewer may shuffle in more.
fn shuffle_the_rest_of_hand(kept: Kept, kind: AbilityKind) -> AbilityDefinition {
    let hand_size = QuantityExpr::Ref {
        qty: QuantityRef::HandSize {
            player: PlayerScope::ScopedPlayer,
        },
    };
    let others = QuantityExpr::ClampMin {
        inner: Box::new(QuantityExpr::Offset {
            inner: Box::new(hand_size.clone()),
            offset: -kept.most,
        }),
        minimum: 0,
    };
    let bounds = MultiTargetSpec {
        min: others.clone(),
        max: Some(if kept.up_to { hand_size } else { others }),
    };
    let mut put_away = step(
        kind,
        move_to(
            Zone::Library,
            TargetFilter::Typed(
                TypedFilter::card()
                    .controller(ControllerRef::ScopedPlayer)
                    .properties(vec![FilterProp::InZone { zone: Zone::Hand }]),
            ),
            Some(Zone::Hand),
        ),
        Some(AbilityDefinition::new(
            kind,
            Effect::Shuffle {
                target: TargetFilter::ScopedPlayer,
            },
        )),
    )
    .multi_target(bounds);
    put_away.target_choice_timing = TargetChoiceTiming::Resolution;
    put_away.player_scope = Some(PlayerFilter::All);
    step(kind, Effect::NoOp, Some(put_away))
}

// ---------------------------------------------------------------------------
// A reveal that also stops after X cards
// ---------------------------------------------------------------------------

fn parse_card_type(input: &str) -> OracleResult<'_, TypeFilter> {
    preceded(
        alt((tag("an "), tag("a "))),
        terminated(
            alt((
                value(TypeFilter::Artifact, tag("artifact")),
                value(TypeFilter::Creature, tag("creature")),
                value(TypeFilter::Land, tag("land")),
            )),
            tag(" card"),
        ),
    )
    .parse(input)
}

fn capped_reveal(input: &str) -> OracleResult<'_, TypeFilter> {
    let (input, _) =
        tag("target opponent reveals cards from the top of their library until ").parse(input)?;
    let (input, sought) = parse_card_type(input)?;
    let (input, _) = tag(" or x cards are revealed, whichever comes first. if ").parse(input)?;
    let (input, found) = parse_card_type(input)?;
    let (input, _) = (
        tag(" is revealed this way, put it onto the battlefield under your control"),
        alt((tag(" and "), tag(". and "), tag(". "))),
        tag("sacrifice "),
        alt((tag("~"), tag("this artifact"))),
        tag(". put the rest of the revealed cards into that player's graveyard"),
    )
        .parse(input)?;
    if sought != found {
        return Err(oracle_err(input));
    }
    Ok((input, sought))
}

fn capped_reveal_block(sought: TypeFilter, kind: AbilityKind) -> AbilityDefinition {
    let sought = TargetFilter::Typed(TypedFilter::new(sought));
    let mut sacrifice = step(
        kind,
        Effect::Sacrifice {
            target: TargetFilter::SelfRef,
            count: SacrificeSelection::Count(QuantityExpr::Fixed { value: 1 }),
            min_count: 0,
        },
        None,
    );
    // Only the sought card can match among the cards this reveal moved.
    sacrifice.condition = Some(AbilityCondition::ZoneChangedThisWay {
        filter: sought.clone(),
        destination: None,
        arrival_controller: None,
    });
    step(
        kind,
        Effect::RevealUntil {
            player: TargetFilter::Typed(TypedFilter::default().controller(ControllerRef::Opponent)),
            filter: sought,
            count: QuantityExpr::Fixed { value: 1 },
            matched_disposition: RevealUntilDisposition::KeepEachOfFirstX,
            kept_destination: Zone::Battlefield,
            rest_destination: Zone::Graveyard,
            rest_order: DigRestOrder::Preserve,
            enter_tapped: EtbTapState::Unspecified,
            enters_attacking: false,
            kept_optional_to: None,
            enters_under: Some(ControllerRef::You),
            kept_destination_if: None,
        },
        Some(sacrifice),
    )
}

// ---------------------------------------------------------------------------
// Becoming something else, stripped of its abilities, with new ones
// ---------------------------------------------------------------------------

/// CR 613.1 + CR 613.7a: one instruction, one continuous effect — the new
/// characteristics, the loss of every ability and the abilities gained.
fn rebuilt_permanent(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, (&str, &str, &str)> = all_consuming((
        alt((tag("~"), tag("this artifact"), tag("this creature"))),
        preceded(
            tag(" becomes "),
            take_until(". loses all abilities. gains "),
        ),
        preceded(tag(". loses all abilities. gains "), rest),
    ))
    .parse(lower);
    let (_, (subject, body, gained)) = parsed.ok()?;
    // Subtypes are read by their printed capitals.
    let start = subject.len() + " becomes ".len();
    let body = text.get(start..start + body.len())?;
    let mut becomes = parse_effect_chain(
        &format!("{subject} becomes {body} and loses all abilities"),
        kind,
    );
    let gains = parse_effect_chain(&format!("{subject} gains {gained}"), kind);
    if becomes.sub_ability.is_some() || gains.sub_ability.is_some() {
        return None;
    }
    let Effect::GenericEffect {
        static_abilities: gained,
        ..
    } = &*gains.effect
    else {
        return None;
    };
    let Effect::GenericEffect {
        static_abilities: rebuilt,
        ..
    } = &mut *becomes.effect
    else {
        return None;
    };
    let ([rebuilt], [gained]) = (rebuilt.as_mut_slice(), gained.as_slice()) else {
        return None;
    };
    rebuilt.modifications.extend(gained.modifications.clone());
    Some(becomes)
}

// ---------------------------------------------------------------------------
// Exiling a card, every copy of it, and playing one of them
// ---------------------------------------------------------------------------

/// CR 404.2 + CR 607.2: "that player" is the owner of the card exiled from their
/// graveyard, and "the exiled cards" are that card and the copies found.
fn strip_and_borrow_copies(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, (&str, &str)> = all_consuming((
        terminated(
            recognize((
                tag("exile target "),
                take_until(" from an opponent's graveyard"),
                tag(" from an opponent's graveyard. "),
            )),
            tag("search that player's "),
        ),
        rest,
    ))
    .parse(lower);
    let (_, (exiled, search)) = parsed.ok()?;
    let (search, play) =
        nom_primitives::split_once_on(search, "you may play one of the exiled cards")
            .ok()
            .map(|(_, parts)| parts)?;
    Some(parse_effect_chain(
        &format!("{exiled}search its owner's {search}you may play one of those cards{play}"),
        kind,
    ))
}

// ---------------------------------------------------------------------------
// One more target for each payment of either additional cost
// ---------------------------------------------------------------------------

/// A printed mana cost, in the block's lowercase text.
fn printed_cost(input: &str) -> OracleResult<'_, &str> {
    recognize(many1(delimited(char('{'), is_not("{}"), char('}')))).parse(input)
}

/// The life gained for each payment of the second cost.
fn one_more_per_payment(input: &str) -> OracleResult<'_, i32> {
    let (input, _) = tag("destroy target artifact. for each additional ").parse(input)?;
    let (input, _) = printed_cost(input)?;
    let (input, _) =
        tag(" you paid, destroy another target artifact. for each additional ").parse(input)?;
    let (input, _) = printed_cost(input)?;
    let (input, _) = tag(" you paid, destroy another target artifact").parse(input)?;
    let (input, _) = alt((tag(", and "), tag(". and "), tag(" and "), tag(". "))).parse(input)?;
    let (input, life) =
        delimited(tag("you gain "), nom_primitives::parse_number, tag(" life")).parse(input)?;
    let life = i32::try_from(life).map_err(|_| oracle_err(input))?;
    Ok((input, life))
}

/// CR 601.2c: every target is announced together, one for the spell and one for each
/// payment; the listed costs are counted apart (CR 601.2b), in the order printed.
fn one_more_per_payment_block(life: i32, kind: AbilityKind) -> AbilityDefinition {
    let paid = |ordinal: u32| QuantityExpr::Ref {
        qty: QuantityRef::AdditionalCostPaymentCountFor {
            measure: Default::default(),
            origin: AdditionalCostOrigin::Printed,
            origin_ordinal: Some(ordinal),
        },
    };
    let destroy = step(
        kind,
        Effect::Destroy {
            target: TargetFilter::Typed(TypedFilter::new(TypeFilter::Artifact)),
            cant_regenerate: false,
        },
        Some(step(
            kind,
            Effect::GainLife {
                amount: QuantityExpr::Multiply {
                    factor: life,
                    inner: Box::new(paid(1)),
                },
                player: TargetFilter::Controller,
            },
            None,
        )),
    )
    .multi_target(MultiTargetSpec::exact(QuantityExpr::Sum {
        exprs: vec![QuantityExpr::Fixed { value: 1 }, paid(0), paid(1)],
    }));
    step(kind, Effect::NoOp, Some(destroy))
}

// ---------------------------------------------------------------------------
// Exiling from the battlefield and the hand together
// ---------------------------------------------------------------------------

fn mixed_exile(input: &str) -> OracleResult<'_, QuantityExpr> {
    let x = || QuantityExpr::Ref {
        qty: QuantityRef::Variable {
            name: "X".to_string(),
        },
    };
    let (input, count) = preceded(
        tag("each player exiles "),
        alt((
            value(None, tag("x")),
            map(nom_primitives::parse_number, |count| {
                i32::try_from(count).ok()
            }),
        )),
    )
    .parse(input)?;
    let (input, _) = tag(" permanents they control and/or cards from their hand").parse(input)?;
    if let Some(value) = count {
        return Ok((input, QuantityExpr::Fixed { value }));
    }
    let (input, counters) = opt(delimited(
        alt((
            tag(", where x is the number of "),
            tag(". where x is the number of "),
        )),
        nom_primitives::parse_counter_type_typed,
        (
            tag(" counters on "),
            alt((tag("~"), tag("this enchantment"), tag("this artifact"))),
        ),
    ))
    .parse(input)?;
    Ok((
        input,
        counters.map_or_else(x, |counter_type| QuantityExpr::Ref {
            qty: QuantityRef::CountersOn {
                scope: ObjectScope::Source,
                counter_type: Some(counter_type),
            },
        }),
    ))
}

/// CR 609.3: a player with fewer of both exiles all they have.
fn mixed_exile_step(count: QuantityExpr, kind: AbilityKind) -> AbilityDefinition {
    let permanents = TypedFilter::new(TypeFilter::Permanent)
        .controller(ControllerRef::ScopedPlayer)
        .properties(vec![FilterProp::InZone {
            zone: Zone::Battlefield,
        }]);
    let hand = TypedFilter::card()
        .controller(ControllerRef::ScopedPlayer)
        .properties(vec![FilterProp::InZone { zone: Zone::Hand }]);
    let available = QuantityExpr::Sum {
        exprs: vec![
            QuantityExpr::Ref {
                qty: QuantityRef::HandSize {
                    player: PlayerScope::ScopedPlayer,
                },
            },
            QuantityExpr::Ref {
                qty: QuantityRef::ObjectCount {
                    filter: TargetFilter::Typed(permanents.clone()),
                },
            },
        ],
    };
    let mut exile = step(
        kind,
        move_to(
            Zone::Exile,
            TargetFilter::Or {
                filters: vec![TargetFilter::Typed(permanents), TargetFilter::Typed(hand)],
            },
            None,
        ),
        None,
    )
    .multi_target(MultiTargetSpec::exact(QuantityExpr::Min {
        exprs: vec![count, available],
    }));
    exile.target_choice_timing = TargetChoiceTiming::Resolution;
    exile.player_scope = Some(PlayerFilter::All);
    step(kind, Effect::NoOp, Some(exile))
}
