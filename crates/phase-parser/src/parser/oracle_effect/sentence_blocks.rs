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
//! - CR 608.2k: "Count the colors of the sacrificed creature, then search your library for
//!   a creature card that's exactly that many colors plus one." (Evolving Door)
//! - CR 701.20a: "Target opponent reveals their hand. You choose an artifact or creature
//!   card from it, then choose an artifact or creature card from their graveyard. Exile the
//!   chosen cards." (Dreams of Steel and Oil); "… a nonland card from it or a card from
//!   their graveyard. Exile that card." (Agonizing Remorse)
//! - CR 701.9a: "Each player discards a card. Each opponent who discarded a card that
//!   shares a card type with the card you discarded loses 3 life." (Creeping Dread)
//! - CR 707.12: "Exile it. Then that player copies each instant or sorcery card exiled with
//!   this enchantment. For each copy, the player may cast the copy without paying its mana
//!   cost." (Eye of the Storm)
//! - CR 608.2d: "Each player may bid life. You start the bidding with a bid of any number.
//!   In turn order, each player may top the high bid. The bidding ends if the high bid
//!   stands. The high bidder loses life equal to the high bid and draws four cards."
//!   (Pain's Reward); also Illicit Auction and Mages' Contest
//! - CR 702.26a: "For each land target player controls in excess of the number you control,
//!   choose a land that player controls, then the chosen permanents phase out. Repeat this
//!   process for artifacts and creatures." (Equipoise)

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
use crate::parser::oracle_target::parse_type_phrase_folding;
use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, AdditionalCostOrigin, BidPrize, BidRivals,
    CardCopyTemplate, CastFromZoneDriver, Chooser, Comparator, ContinuousModification,
    ControllerRef, DigRestOrder, DigRestRemainder, DigSource, Effect, EffectOutcomeSignal,
    EffectScope, FilterProp, LibraryShuffleMode, MultiTargetSpec, ObjectHistoryClaim, ObjectScope,
    ObjectSelectionCardinality, PlayerFilter, PlayerScope, QuantityExpr, QuantityRef,
    RepeatContinuation, RevealUntilDisposition, RuntimeHandler, SacrificeSelection, SharedQuality,
    SubAbilityLink, TargetChoiceTiming, TargetFilter, ThisWayCause, TypeFilter, TypedFilter,
    ZoneChoiceCandidateSource, ZoneOwner,
};
use crate::types::identifiers::TrackedSetId;
use crate::types::keywords::Keyword;
use crate::types::mana::ManaCost;
use crate::types::statics::StaticMode;
use crate::types::zones::{EtbTapState, Zone};

/// The whole block, one clause per element, already joined with ". ".
pub(super) fn try_parse(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let text = text.trim().trim_end_matches('.');
    let lower = text.to_lowercase();
    if let Some(block) = rebuilt_permanent(text, &lower, kind)
        .or_else(|| strip_and_borrow_copies(&lower, kind))
        .or_else(|| one_more_color(&lower, kind))
        .or_else(|| matching_discards(&lower, kind))
        .or_else(|| storm_of_copies(&lower, kind))
        .or_else(|| sacrificed_by_its_controller(&lower, kind))
        .or_else(|| marked_among_the_tapped(text, &lower, kind))
        .or_else(|| sought_by_name(&lower, kind))
        .or_else(|| spoils_shared_out(&lower, kind))
        .or_else(|| back_to_hand_as_you_untap(text, &lower, kind))
        .or_else(|| graveyard_card_gains_encore(&lower, kind))
        .or_else(|| excess_spills_over(text, &lower, kind))
        .or_else(|| cast_from_among_with_keyword(text, &lower, kind))
        .or_else(|| one_exiled_one_kept(&lower, kind))
        .or_else(|| blockers_split_in_two(&lower, kind))
        .or_else(|| two_cards_offered(&lower, kind))
        .or_else(|| echoed_per_namesake(&lower, kind))
        .or_else(|| suspicion_passed_on(&lower, kind))
        .or_else(|| milled_until(&lower, kind))
        .or_else(|| back_with_a_milled_card(&lower, kind))
        .or_else(|| copies_cast_one_by_one(&lower, kind))
        .or_else(|| one_buried_one_back(&lower, kind))
    {
        return Some(block);
    }
    let (_, block) = all_consuming(alt((
        map(hand_keepers, |kept| shuffle_the_rest_of_hand(kept, kind)),
        map(capped_reveal, |hit| capped_reveal_block(hit, kind)),
        map(mixed_exile, |count| mixed_exile_step(count, kind)),
        map(hand_and_graveyard_picks, |picks| {
            exile_picked_cards(picks, kind)
        }),
        map(excess_of_each_type, |types| phase_out_excess(types, kind)),
        map(one_more_per_payment, |life| {
            one_more_per_payment_block(life, kind)
        }),
    )))
    .parse(&lower)
    .ok()?;
    Some(block)
}

/// A block whose head repeats: the clause built from a block has no place for a repetition,
/// so the head goes one step down.
fn under_a_head(kind: AbilityKind, def: AbilityDefinition) -> AbilityDefinition {
    step(kind, Effect::NoOp, Some(def))
}

fn step(kind: AbilityKind, effect: Effect, next: Option<AbilityDefinition>) -> AbilityDefinition {
    let mut def = AbilityDefinition::new(kind, effect);
    def.sub_ability = next.map(Box::new);
    def.sub_link = SubAbilityLink::SequentialSibling;
    def
}

/// What stands between two clauses of one sentence: the splitter that hands them here joins
/// every pair with ". ".
fn clause_joint(input: &str) -> OracleResult<'_, &str> {
    alt((tag(" and "), tag(". "), tag(", "))).parse(input)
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

fn sought_type(input: &str) -> OracleResult<'_, TypeFilter> {
    alt((
        value(TypeFilter::Artifact, tag("artifact")),
        value(TypeFilter::Creature, tag("creature")),
        value(TypeFilter::Land, tag("land")),
    ))
    .parse(input)
}

fn parse_card_type(input: &str) -> OracleResult<'_, TypeFilter> {
    preceded(
        alt((tag("an "), tag("a "))),
        terminated(sought_type, tag(" card")),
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

// ---------------------------------------------------------------------------
// A creature of one more color than the one sacrificed
// ---------------------------------------------------------------------------

fn one_more_color(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, (&str, &str)> = all_consuming((
        preceded(
            (
                tag("count the colors of the sacrificed creature"),
                alt((tag(", then "), tag(". "))),
            ),
            terminated(
                recognize((
                    tag("search your library for "),
                    take_until(" that's exactly "),
                )),
                tag(" that's exactly that many colors plus one"),
            ),
        ),
        rest,
    ))
    .parse(lower);
    let (_, (search, then)) = parsed.ok()?;
    let mut block = parse_effect_chain(&format!("{search}{then}"), kind);
    let Effect::SearchLibrary { filter, .. } = &mut *block.effect else {
        return None;
    };
    let TargetFilter::Typed(sought) = filter else {
        return None;
    };
    sought.properties.push(FilterProp::History {
        claim: ObjectHistoryClaim::MoreColorsThanCostPaidObject { more: 1 },
    });
    // CR 608.2g: "You may cast the exiled card" with no later window named is part of the
    // same resolution, and the card is paid for as it is cast.
    let mut step = Some(&mut block);
    while let Some(current) = step {
        if let Effect::CastFromZone {
            duration: None,
            driver,
            ..
        } = &mut *current.effect
        {
            *driver = CastFromZoneDriver::DuringResolution;
        }
        step = current.sub_ability.as_deref_mut();
    }
    Some(block)
}

// ---------------------------------------------------------------------------
// Picking from a revealed hand and from that player's graveyard
// ---------------------------------------------------------------------------

/// The cards you may pick, one choice each: where they are and what they are.
struct Pick {
    candidates: Vec<(Zone, TargetFilter)>,
}

fn picked_card(input: &str) -> OracleResult<'_, TargetFilter> {
    let (input, _) = nom_primitives::parse_article(input)?;
    let (input, noun) = recognize((take_until("card"), tag("card"))).parse(input)?;
    let (filter, unread) = parse_type_phrase_folding(noun);
    if unread.trim().is_empty() && !matches!(filter, TargetFilter::Any | TargetFilter::None) {
        Ok((input, filter))
    } else {
        Err(oracle_err(input))
    }
}

fn hand_and_graveyard_picks(input: &str) -> OracleResult<'_, Vec<Pick>> {
    let (input, _) = tag("target opponent reveals their hand. you choose ").parse(input)?;
    let (input, in_hand) = terminated(picked_card, tag(" from it")).parse(input)?;
    let hand = (Zone::Hand, in_hand);
    let picks: OracleResult<'_, Vec<Pick>> = alt((
        map(
            delimited(
                alt((
                    tag(", then choose "),
                    tag(". choose "),
                    tag(". then choose "),
                )),
                picked_card,
                tag(" from their graveyard. exile the chosen cards"),
            ),
            |buried| {
                vec![
                    Pick {
                        candidates: vec![hand.clone()],
                    },
                    Pick {
                        candidates: vec![(Zone::Graveyard, buried)],
                    },
                ]
            },
        ),
        map(
            delimited(
                tag(" or "),
                picked_card,
                tag(" from their graveyard. exile that card"),
            ),
            |buried| {
                vec![Pick {
                    candidates: vec![hand.clone(), (Zone::Graveyard, buried)],
                }]
            },
        ),
    ))
    .parse(input);
    picks
}

/// CR 608.2c: nothing happens between the picks, so each card is exiled as it is picked.
fn exile_picked_cards(picks: Vec<Pick>, kind: AbilityKind) -> AbilityDefinition {
    let opponent = TargetFilter::Typed(TypedFilter::default().controller(ControllerRef::Opponent));
    let mut next: Option<AbilityDefinition> = None;
    for pick in picks.into_iter().rev() {
        let exile = step(
            kind,
            move_to(
                Zone::Exile,
                TargetFilter::TrackedSet {
                    id: TrackedSetId(0),
                },
                None,
            ),
            next.take(),
        );
        let zones: Vec<Zone> = pick.candidates.iter().map(|(zone, _)| *zone).collect();
        let lone = pick.candidates.len() == 1;
        let mut filters: Vec<TargetFilter> = pick
            .candidates
            .into_iter()
            .map(|(zone, filter)| {
                if lone {
                    return filter;
                }
                TargetFilter::And {
                    filters: vec![
                        filter,
                        TargetFilter::Typed(
                            TypedFilter::default().properties(vec![FilterProp::InZone { zone }]),
                        ),
                    ],
                }
            })
            .collect();
        next = Some(step(
            kind,
            Effect::ChooseFromZone {
                count: 1,
                zone: zones[0],
                additional_zones: zones[1..].to_vec(),
                zone_owner: ZoneOwner::TargetedPlayer,
                filter: Some(if lone {
                    filters.remove(0)
                } else {
                    TargetFilter::Or { filters }
                }),
                chooser: Chooser::Controller.into(),
                candidate_source: ZoneChoiceCandidateSource::Direct,
                reciprocal_role: None,
                gather_role: None,
                up_to: false,
                selection: Default::default(),
                constraint: None,
            },
            Some(exile),
        ));
    }
    let mut reveal = parse_effect_chain("target opponent reveals their hand", kind);
    if !matches!(*reveal.effect, Effect::RevealHand { .. }) || reveal.sub_ability.is_some() {
        reveal = step(kind, Effect::TargetOnly { target: opponent }, None);
    }
    reveal.sub_ability = next.map(Box::new);
    reveal
}

// ---------------------------------------------------------------------------
// Everyone discards, and those whose card matches yours pay for it
// ---------------------------------------------------------------------------

fn matching_discards(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, i32> = all_consuming(delimited(
        tag("each player discards a card. each opponent who discarded a card that shares a card type with the card you discarded loses "),
        nom::combinator::map_res(nom_primitives::parse_number, i32::try_from),
        tag(" life"),
    ))
    .parse(lower);
    let (_, life) = parsed.ok()?;
    let mut discard = parse_effect_chain("each player discards a card", kind);
    let mut loss = parse_effect_chain("each opponent loses 1 life", kind);
    if !matches!(*discard.effect, Effect::Discard { .. })
        || loss.player_scope != Some(PlayerFilter::Opponent)
    {
        return None;
    }
    let Effect::LoseLife { amount, .. } = &mut *loss.effect else {
        return None;
    };
    let discarded_by = |who: ControllerRef, mut properties: Vec<FilterProp>| {
        properties.push(FilterProp::Owned { controller: who });
        TargetFilter::Typed(TypedFilter::card().properties(properties))
    };
    let yours = TargetFilter::TrackedSetFiltered {
        id: TrackedSetId(0),
        filter: Box::new(discarded_by(ControllerRef::You, Vec::new())),
        caused_by: Some(ThisWayCause::Discarded),
    };
    let matching = QuantityExpr::Ref {
        qty: QuantityRef::FilteredTrackedSetSize {
            filter: Box::new(discarded_by(
                ControllerRef::ScopedPlayer,
                vec![FilterProp::SharesQuality {
                    quality: SharedQuality::CardType,
                    reference: Some(Box::new(yours)),
                    relation: Default::default(),
                }],
            )),
            caused_by: Some(ThisWayCause::Discarded),
            destination: None,
        },
    };
    *amount = QuantityExpr::Multiply {
        factor: life,
        inner: Box::new(QuantityExpr::Min {
            exprs: vec![QuantityExpr::Fixed { value: 1 }, matching],
        }),
    };
    loss.sub_link = SubAbilityLink::SequentialSibling;
    discard.sub_ability = Some(Box::new(loss));
    Some(step(kind, Effect::NoOp, Some(discard)))
}

// ---------------------------------------------------------------------------
// Phasing out what a player has beyond what you have, type by type
// ---------------------------------------------------------------------------

fn excess_of_each_type(input: &str) -> OracleResult<'_, Vec<TypeFilter>> {
    fn plural(input: &str) -> OracleResult<'_, TypeFilter> {
        alt((
            value(TypeFilter::Artifact, tag("artifacts")),
            value(TypeFilter::Creature, tag("creatures")),
            value(TypeFilter::Enchantment, tag("enchantments")),
            value(TypeFilter::Land, tag("lands")),
        ))
        .parse(input)
    }
    let (input, _) = tag("for each land target player controls in excess of the number you control, choose a land that player controls").parse(input)?;
    let (input, _) = alt((tag(", then "), tag(". "))).parse(input)?;
    let (input, _) =
        tag("the chosen permanents phase out. repeat this process for ").parse(input)?;
    let (input, others) =
        nom::multi::separated_list1(alt((tag(", and "), tag(" and "), tag(", "))), plural)
            .parse(input)?;
    let mut types = vec![TypeFilter::Land];
    types.extend(others);
    Ok((input, types))
}

/// CR 608.2c + CR 608.2d: one type after another, each count taken as its turn comes, so an
/// artifact land phased out as a land no longer counts as an artifact.
fn phase_out_excess(types: Vec<TypeFilter>, kind: AbilityKind) -> AbilityDefinition {
    let mut next: Option<AbilityDefinition> = None;
    for kind_of_permanent in types.into_iter().rev() {
        let controlled_by = |who: ControllerRef| {
            TargetFilter::Typed(TypedFilter::new(kind_of_permanent.clone()).controller(who))
        };
        let count = |who: ControllerRef| QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: controlled_by(who),
            },
        };
        let excess = QuantityExpr::ClampMin {
            inner: Box::new(QuantityExpr::Sum {
                exprs: vec![
                    count(ControllerRef::TargetPlayer),
                    QuantityExpr::Multiply {
                        factor: -1,
                        inner: Box::new(count(ControllerRef::You)),
                    },
                ],
            }),
            minimum: 0,
        };
        let phase_out = step(
            kind,
            Effect::PhaseOut {
                target: TargetFilter::TrackedSet {
                    id: TrackedSetId(0),
                },
            },
            next.take(),
        );
        next = Some(
            step(
                kind,
                Effect::ChooseObjectsIntoTrackedSet {
                    chooser: TargetFilter::Controller,
                    filter: controlled_by(ControllerRef::TargetPlayer),
                    min: 0,
                    max: None,
                    cardinality: None,
                    eligibility: None,
                    constraint: None,
                },
                Some(phase_out),
            )
            .multi_target(MultiTargetSpec::exact(excess)),
        );
    }
    step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Player,
        },
        next,
    )
}

// ---------------------------------------------------------------------------
// The caster casts copies of everything exiled so far
// ---------------------------------------------------------------------------

/// CR 707.12: the player who cast the spell makes the copies and casts any of them.
fn storm_of_copies(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("exile it"),
        alt((tag(". then "), tag(". "), tag(", then "))),
        tag("that player copies each instant or sorcery card exiled with "),
        alt((tag("~"), tag("this enchantment"), tag("this artifact"))),
        tag(". for each copy, "),
        alt((tag("the player"), tag("that player"))),
        tag(" may cast the copy without paying its mana cost"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut cast = step(
        kind,
        Effect::CastCopyOfCard {
            target: TargetFilter::And {
                filters: vec![
                    TargetFilter::Or {
                        filters: vec![
                            TargetFilter::Typed(TypedFilter::new(TypeFilter::Instant)),
                            TargetFilter::Typed(TypedFilter::new(TypeFilter::Sorcery)),
                        ],
                    },
                    TargetFilter::ExiledBySource,
                ],
            },
            cost: crate::types::mana::ManaCost::zero(),
            count: None,
            constraint: None,
            obligation: Default::default(),
        },
        None,
    );
    cast.player_scope = Some(PlayerFilter::TriggeringPlayer);
    Some(step(
        kind,
        move_to(Zone::Exile, TargetFilter::TriggeringSource, None),
        Some(cast),
    ))
}

// ---------------------------------------------------------------------------
// Bidding life
// ---------------------------------------------------------------------------

/// What the bidding is over: nothing named, a target creature, or a target spell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BidStake {
    Unnamed,
    Creature,
    Spell,
}

/// The whole text of a bidding spell. Its sentences name bids no clause parser knows, so it
/// is read before the text is split.
pub(super) fn try_parse_bidding(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let text = text.trim().trim_end_matches('.');
    bidding(&text.to_lowercase(), kind)
}

fn bidding(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    fn rules(input: &str) -> OracleResult<'_, (BidStake, Option<u32>)> {
        let (input, stake) = alt((
            value(
                BidStake::Creature,
                tag("each player may bid life for control of target creature"),
            ),
            value(BidStake::Unnamed, tag("each player may bid life")),
            value(
                BidStake::Spell,
                tag("you and target spell's controller bid life"),
            ),
        ))
        .parse(input)?;
        let (input, _) = tag(". you start the bidding with a bid of ").parse(input)?;
        let (input, opening) = alt((
            value(None, tag("any number")),
            value(Some(0), tag("0")),
            map(nom_primitives::parse_number, Some),
        ))
        .parse(input)?;
        let (input, _) = tag(". in turn order, each player may top the high bid. the bidding ends if the high bid stands. the high bidder loses life equal to the high bid").parse(input)?;
        Ok((input, (stake, opening)))
    }
    let (rest, (stake, opening)) = rules(lower).ok()?;
    let (prize_for, instruction) = match stake {
        BidStake::Spell => {
            let spoils: OracleResult<'_, &str> = all_consuming(preceded(
                tag(". if you win the bidding, "),
                nom::combinator::rest,
            ))
            .parse(rest);
            (BidPrize::YouAlone, spoils.ok()?.1)
        }
        BidStake::Unnamed | BidStake::Creature => {
            let spoils: OracleResult<'_, &str> = all_consuming(preceded(
                alt((tag(" and "), tag(". and "))),
                nom::combinator::rest,
            ))
            .parse(rest);
            (BidPrize::HighBidder, spoils.ok()?.1)
        }
    };
    let winner_effect = match (stake, instruction) {
        (BidStake::Spell, "counter that spell") => AbilityDefinition::new(
            kind,
            Effect::Counter {
                target: TargetFilter::ParentTarget,
                source_rider: None,
                countered_spell_zone: None,
            },
        ),
        (BidStake::Creature, "gains control of the creature") => AbilityDefinition::new(
            kind,
            Effect::GainControl {
                target: TargetFilter::ParentTarget,
            },
        )
        .duration(crate::types::ability::Duration::Permanent),
        (BidStake::Unnamed, instruction) => {
            let won = parse_effect_chain(&format!("each player {instruction}"), kind);
            if won.player_scope != Some(PlayerFilter::All) {
                return None;
            }
            AbilityDefinition {
                player_scope: None,
                ..won
            }
        }
        _ => return None,
    };
    let bid = step(
        kind,
        Effect::BidLife {
            rivals: match stake {
                BidStake::Spell => BidRivals::TargetController,
                BidStake::Unnamed | BidStake::Creature => BidRivals::EveryPlayer,
            },
            opening,
            prize_for,
            winner_effect: Box::new(winner_effect),
            standing: None,
        },
        None,
    );
    let target = match stake {
        BidStake::Unnamed => return Some(bid),
        BidStake::Creature => TargetFilter::Typed(TypedFilter::creature()),
        BidStake::Spell => TargetFilter::StackSpell,
    };
    Some(step(kind, Effect::TargetOnly { target }, Some(bid)))
}

// ---------------------------------------------------------------------------
// A population sacrificed by whoever controls each member
// ---------------------------------------------------------------------------

/// "Each nontoken permanent with a name originally printed in the Antiquities expansion is
/// sacrificed by its controller" (Golgothian Sylex).
fn sacrificed_by_its_controller(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, &str> = all_consuming(delimited(
        tag("each "),
        take_until(" is sacrificed by its controller"),
        tag(" is sacrificed by its controller"),
    ))
    .parse(lower);
    let (_, noun) = parsed.ok()?;
    let (filter, unread) = parse_type_phrase_folding(noun);
    if !unread.trim().is_empty() {
        return None;
    }
    // The instruction before a block carries no player of its own.
    let sacrifice = each_controller_sacrifices(&filter, kind)?;
    Some(step(kind, Effect::NoOp, Some(sacrifice)))
}

/// CR 701.21a: only its controller can sacrifice a permanent, so each player sacrifices all
/// of `population` they control, everyone at once.
pub(crate) fn each_controller_sacrifices(
    population: &TargetFilter,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let TargetFilter::Typed(population) = population else {
        return None;
    };
    let theirs = TargetFilter::Typed(population.clone().controller(ControllerRef::ScopedPlayer));
    let mut block = parse_effect_chain("each player sacrifices all permanents they control", kind);
    let Effect::Sacrifice {
        target,
        count:
            SacrificeSelection::Count(QuantityExpr::Ref {
                qty: QuantityRef::ObjectCount { filter },
            }),
        ..
    } = &mut *block.effect
    else {
        return None;
    };
    *target = theirs.clone();
    *filter = theirs;
    Some(block)
}

// ---------------------------------------------------------------------------
// Counters on as many of the tapped creatures as you paid for
// ---------------------------------------------------------------------------

/// "Tap all creatures target player controls. You may pay any amount of {E}. If you do,
/// choose up to that many creatures tapped this way. Put a stun counter on each of them."
/// (Suppression Ray) — CR 608.2c: the creatures are among those this spell tapped, not any
/// creature tapped already.
fn marked_among_the_tapped(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    const PAY: &str = ". you may pay any amount of {e}. if you do, choose up to that many ";
    let parsed: OracleResult<'_, (&str, &str, &str)> = all_consuming((
        recognize((tag("tap all "), take_until(PAY))),
        preceded(tag(PAY), take_until(" tapped this way. put a ")),
        delimited(
            tag(" tapped this way. put a "),
            take_until(" counter on each of them"),
            tag(" counter on each of them"),
        ),
    ))
    .parse(lower);
    let (_, (tap, noun, counter)) = parsed.ok()?;
    let (chosen, unread) = parse_type_phrase_folding(noun);
    if !unread.trim().is_empty() {
        return None;
    }
    let mut block = parse_effect_chain(&text[..tap.len()], kind);
    let mut pay = parse_effect_chain("you may pay any amount of {E}", kind);
    let marks = parse_effect_chain(&format!("put a {counter} counter on target creature"), kind);
    let Effect::PutCounter { counter_type, .. } = &*marks.effect else {
        return None;
    };
    if block.sub_ability.is_some() || !matches!(*pay.effect, Effect::PayCost { .. }) {
        return None;
    }
    let mark = step(
        kind,
        Effect::PutCounterAll {
            counter_type: counter_type.clone(),
            count: QuantityExpr::Fixed { value: 1 },
            target: TargetFilter::TrackedSet {
                id: TrackedSetId(0),
            },
        },
        None,
    );
    let mut choose = step(
        kind,
        Effect::ChooseObjectsIntoTrackedSet {
            chooser: TargetFilter::Controller,
            filter: TargetFilter::TrackedSetFiltered {
                id: TrackedSetId(0),
                filter: Box::new(chosen),
                caused_by: Some(ThisWayCause::Tapped),
            },
            min: 0,
            max: None,
            cardinality: None,
            eligibility: None,
            constraint: None,
        },
        Some(mark),
    )
    .multi_target(MultiTargetSpec::up_to(QuantityExpr::Ref {
        qty: QuantityRef::EventContextAmount,
    }));
    choose.condition = Some(AbilityCondition::EffectOutcome {
        signal: EffectOutcomeSignal::OptionalEffectPerformed,
    });
    pay.sub_ability = Some(Box::new(choose));
    pay.sub_link = SubAbilityLink::SequentialSibling;
    block.sub_ability = Some(Box::new(pay));
    Some(block)
}

// ---------------------------------------------------------------------------
// Digging for the named card
// ---------------------------------------------------------------------------

/// "Choose a card name. Target player reveals cards from the top of their library until a
/// card with that name is revealed. If it is, that player puts the rest of the revealed
/// cards into their graveyard and puts the card with the chosen name on top of their
/// library. Otherwise, the player shuffles." (Tunnel Vision)
fn sought_by_name(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose a card name"),
        alt((tag(". "), tag(". then "), tag(", then "))),
        tag("target player reveals cards from the top of their library until a card with that name is revealed. if it is, that player puts the rest of the revealed cards into their graveyard"),
        clause_joint,
        tag("puts the card with the chosen name on top of their library. otherwise, the player shuffles"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut block = parse_effect_chain("choose a card name", kind);
    let library = TargetFilter::And {
        filters: vec![
            TargetFilter::HasChosenName,
            TargetFilter::Typed(TypedFilter::card().properties(vec![
                FilterProp::InZone {
                    zone: Zone::Library,
                },
                FilterProp::Owned {
                    controller: ControllerRef::TargetPlayer,
                },
            ])),
        ],
    };
    // CR 701.20a: a card that isn't there is known to be missing only once the whole
    // library is revealed.
    let mut miss = step(
        kind,
        Effect::RevealTop {
            player: TargetFilter::ParentTarget,
            count: Effect::REVEAL_TOP_WHOLE_LIBRARY,
        },
        Some(step(
            kind,
            Effect::Shuffle {
                target: TargetFilter::ParentTarget,
            },
            None,
        )),
    );
    miss.sub_link = SubAbilityLink::SequentialSibling;
    let mut hit = step(
        kind,
        Effect::RevealUntil {
            player: TargetFilter::ParentTarget,
            filter: TargetFilter::HasChosenName,
            count: QuantityExpr::Fixed { value: 1 },
            matched_disposition: RevealUntilDisposition::KeepEachOnTop,
            kept_destination: Zone::Library,
            rest_destination: Zone::Graveyard,
            rest_order: DigRestOrder::Preserve,
            enter_tapped: EtbTapState::Unspecified,
            enters_attacking: false,
            kept_optional_to: None,
            enters_under: None,
            kept_destination_if: None,
        },
        None,
    );
    hit.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount { filter: library },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    });
    hit.else_ability = Some(Box::new(miss));
    block.sub_ability = Some(Box::new(step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Player,
        },
        Some(hit),
    )));
    Some(block)
}

// ---------------------------------------------------------------------------
// Taking turns to pick from what was exiled
// ---------------------------------------------------------------------------

/// "Exile all nontoken permanents. Starting with you, each player chooses one of the exiled
/// cards and puts it onto the battlefield tapped under their control. Repeat this process
/// until all cards exiled this way have been chosen." (Thieves' Auction)
///
/// CR 101.4 + CR 608.2c: each pick is made and put onto the battlefield before the next
/// player's, and the rounds go on until one puts nothing onto the battlefield: the pile is
/// empty, or only Auras with nothing to enchant are left in it (CR 303.4g).
fn spoils_shared_out(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, &str> = all_consuming(terminated(
        recognize((tag("exile all "), take_until(". starting with you"))),
        (
            tag(". starting with you"),
            clause_joint,
            tag("each player chooses one of the exiled cards"),
            clause_joint,
            tag("puts it onto the battlefield tapped under their control. repeat this process until all cards exiled this way have been chosen"),
        ),
    ))
    .parse(lower);
    let (_, exile) = parsed.ok()?;
    let mut block = parse_effect_chain(exile, kind);
    if !matches!(*block.effect, Effect::ChangeZoneAll { .. }) || block.sub_ability.is_some() {
        return None;
    }
    let mut pick = step(
        kind,
        move_to(Zone::Battlefield, TargetFilter::ExiledBySource, None),
        None,
    );
    if let Effect::ChangeZone {
        origin,
        enter_tapped,
        enters_under,
        ..
    } = &mut *pick.effect
    {
        *origin = Some(Zone::Exile);
        *enter_tapped = EtbTapState::Tapped;
        *enters_under = Some(ControllerRef::ScopedPlayer);
    }
    pick.target_choice_timing = TargetChoiceTiming::Resolution;
    pick.player_scope = Some(PlayerFilter::All);
    pick.starting_with = Some(ControllerRef::You.into());
    pick.repeat_until = Some(RepeatContinuation::WhileCondition {
        condition: Box::new(AbilityCondition::ZoneChangedThisWay {
            filter: TargetFilter::Any,
            destination: Some(Zone::Battlefield),
            arrival_controller: None,
        }),
        max_iterations: None,
    });
    pick.sub_link = SubAbilityLink::SequentialSibling;
    block.sub_ability = Some(Box::new(pick));
    Some(block)
}

// ---------------------------------------------------------------------------
// Going back to hand with the next untap
// ---------------------------------------------------------------------------

/// "{T}: Add one mana of any color. During your next untap step, as you untap your
/// permanents, return this land to its owner's hand." (Undiscovered Paradise) — CR 502.3:
/// part of the untapping, so nothing uses the stack. The window is the one a permanent that
/// "doesn't untap during your next untap step" has.
fn back_to_hand_as_you_untap(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    const THEN: &str = ". during your next untap step, as you untap your permanents";
    let parsed: OracleResult<'_, &str> = all_consuming(terminated(
        take_until(THEN),
        (
            tag(THEN),
            clause_joint,
            tag("return "),
            alt((
                tag("~"),
                tag("it"),
                tag("this land"),
                tag("this artifact"),
                tag("this creature"),
            )),
            tag(" to its owner's hand"),
        ),
    ))
    .parse(lower);
    let (_, first) = parsed.ok()?;
    let mut block = parse_effect_chain(&text[..first.len()], kind);
    let mut back = parse_effect_chain("~ doesn't untap during your next untap step", kind);
    let Effect::GenericEffect {
        static_abilities, ..
    } = &mut *back.effect
    else {
        return None;
    };
    let [window] = static_abilities.as_mut_slice() else {
        return None;
    };
    let mode = StaticMode::Other(crate::types::statics::RETURNS_AS_YOU_UNTAP.to_string());
    window.mode = StaticMode::Continuous;
    window.modifications = vec![ContinuousModification::AddStaticMode { mode }];
    if block.sub_ability.is_some() {
        return None;
    }
    back.sub_link = SubAbilityLink::SequentialSibling;
    block.sub_ability = Some(Box::new(back));
    Some(block)
}

// ---------------------------------------------------------------------------
// Encore for a card in your graveyard
// ---------------------------------------------------------------------------

/// "Target creature card in your graveyard gains encore until end of turn. The encore cost
/// is equal to its mana cost." (Araumi of the Dead Tide) — CR 702.141a, granted the way
/// flashback is to an instant or sorcery card there.
fn graveyard_card_gains_encore(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, &str> = all_consuming(delimited(
        tag("target "),
        take_until(" gains encore until end of turn"),
        (
            tag(" gains encore until end of turn. "),
            alt((tag("the"), tag("its"))),
            tag(" encore cost is equal to its mana cost"),
        ),
    ))
    .parse(lower);
    let (_, noun) = parsed.ok()?;
    let (card, unread) = parse_type_phrase_folding(noun);
    if !unread.trim().is_empty() {
        return None;
    }
    let mut block = parse_effect_chain(
        "target instant card in your graveyard gains flashback until end of turn",
        kind,
    );
    let Effect::GenericEffect {
        static_abilities,
        target,
        ..
    } = &mut *block.effect
    else {
        return None;
    };
    let [grant] = static_abilities.as_mut_slice() else {
        return None;
    };
    grant.modifications = vec![ContinuousModification::AddKeyword {
        keyword: Keyword::Encore(ManaCost::SelfManaCost),
    }];
    *target = Some(card);
    Some(block)
}

// ---------------------------------------------------------------------------
// Excess damage for the controller, and something for you
// ---------------------------------------------------------------------------

/// "… deals damage … to target creature. If excess damage would be dealt to that creature
/// this way, instead that damage is dealt to that creature's controller and you convert
/// Megatron." (Megatron, Destructive Force) — CR 120.4a: the excess is dealt to the
/// controller in the same event, and the last instruction follows only if there was any.
fn excess_spills_over(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    const SPILL: &str = ". if excess damage would be dealt to that creature this way, instead that damage is dealt to that creature's controller and you ";
    let parsed: OracleResult<'_, (&str, &str)> =
        all_consuming((take_until(SPILL), preceded(tag(SPILL), rest))).parse(lower);
    let (_, (deals, then)) = parsed.ok()?;
    let then = &text[text.len() - then.len()..];
    Some(parse_effect_chain(
        &format!(
            "{}. Excess damage is dealt to that creature's controller instead. If excess damage was dealt to that creature this way, {then}",
            &text[..deals.len()]
        ),
        kind,
    ))
}

// ---------------------------------------------------------------------------
// A spell from among the exiled cards that has a keyword of its own
// ---------------------------------------------------------------------------

/// "Exile the top five cards of your library. You may cast an artifact spell from among them
/// this turn. If you do, it has affinity for artifacts." (Chiss-Goria, Forge Tyrant)
///
/// CR 601.2f: affinity changes what the spell costs, so the cards have it before the cast,
/// while the permission lasts.
fn cast_from_among_with_keyword(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    const AMONG: &str = " from among them this turn. if you do, it has ";
    let parsed: OracleResult<'_, (&str, &str)> = all_consuming((
        recognize((take_until(". you may cast "), take_until(AMONG))),
        preceded(tag(AMONG), rest),
    ))
    .parse(lower);
    let (_, (casts, keyword)) = parsed.ok()?;
    let mut block = parse_effect_chain(
        &format!("{} from among them this turn", &text[..casts.len()]),
        kind,
    );
    let mut gains = parse_effect_chain(
        &format!("target creature gains {keyword} until end of turn"),
        kind,
    );
    let Effect::GenericEffect {
        static_abilities,
        target,
        ..
    } = &mut *gains.effect
    else {
        return None;
    };
    let [grant] = static_abilities.as_mut_slice() else {
        return None;
    };
    if !matches!(
        grant.modifications.as_slice(),
        [ContinuousModification::AddKeyword { .. }]
    ) {
        return None;
    }
    *target = None;
    grant.affected = Some(TargetFilter::TrackedSetFiltered {
        id: TrackedSetId(0),
        filter: Box::new(TargetFilter::Typed(TypedFilter::card())),
        caused_by: Some(ThisWayCause::Exiled),
    });
    gains.sub_link = SubAbilityLink::SequentialSibling;
    let mut last = &mut block;
    while last.sub_ability.is_some() {
        last = last.sub_ability.as_deref_mut()?;
    }
    last.sub_ability = Some(Box::new(gains));
    Some(block)
}

// ---------------------------------------------------------------------------
// One card for exile, the other for your hand
// ---------------------------------------------------------------------------

/// "Look at the top two cards of your library. Exile one of them and put the other into your
/// hand." (Ashiok, Wicked Manipulator) — the pick goes to exile, the rest to hand.
fn one_exiled_one_kept(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, &str> = all_consuming(terminated(
        recognize((
            tag("look at the top two cards of "),
            alt((tag("your library"), tag("their library"))),
        )),
        (
            tag(". exile one of them"),
            clause_joint,
            tag("put the other into your hand"),
        ),
    ))
    .parse(lower);
    let (_, look) = parsed.ok()?;
    let mut block = parse_effect_chain(
        &format!("{look}. put one of them into your hand and the other into your graveyard"),
        kind,
    );
    let Effect::Dig {
        destination,
        rest_destination,
        ..
    } = &mut *block.effect
    else {
        return None;
    };
    *destination = Some(Zone::Exile);
    *rest_destination = Some(Zone::Hand);
    block.sub_ability.is_none().then_some(block)
}

// ---------------------------------------------------------------------------
// Blockers on one side or the other
// ---------------------------------------------------------------------------

/// "Each defending player divides all creatures without flying they control into a "left" pile
/// and a "right" pile. Then, for each attacking creature you control, choose "left" or
/// "right." That creature can't be blocked this combat except by creatures with flying and
/// creatures in a pile with the chosen label." (Raging River)
fn blockers_split_in_two(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    // The labels are quoted, and the sentence's period stands inside the last quotation.
    let unquoted: String = lower
        .chars()
        .filter(|c| !matches!(c, '"' | '“' | '”'))
        .collect();
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("each defending player divides all creatures without flying they control into a left pile and a right pile"),
        alt((tag(". then, "), clause_joint)),
        tag("for each attacking creature you control, choose left or right. "),
        tag("that creature can't be blocked this combat except by creatures with flying and creatures in a pile with the chosen label"),
    ))
    .parse(unquoted.trim());
    parsed.ok()?;
    Some(step(kind, Effect::SplitBlockers { standing: None }, None))
}

// ---------------------------------------------------------------------------
// Two cards from outside the game, one of them for you
// ---------------------------------------------------------------------------

/// "You may reveal exactly two cards you own with different names from outside the game. An
/// opponent chooses one of them. You put that card into your hand." (Extrapolate the
/// Impossible)
fn two_cards_offered(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag(
            "you may reveal exactly two cards you own with different names from outside the game. ",
        ),
        tag("an opponent chooses one of them. you put that card into your hand"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut block = step(kind, Effect::OfferFromOutside { standing: None }, None);
    block.optional = true;
    Some(block)
}

// ---------------------------------------------------------------------------
// The land's mana again for each of its namesakes
// ---------------------------------------------------------------------------

/// "… add an additional one mana of any type that land produced for each other land you
/// control with the same name as it" (Sasaya's Essence) — CR 106.12a: one mana, of a type
/// picked anew, for each of them.
fn echoed_per_namesake(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("add an additional one mana of any type that land produced"),
        tag(" for each other land you control with the same name as it"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut echo = parse_effect_chain("add one mana of any type that land produced", kind);
    if !matches!(*echo.effect, Effect::Mana { .. }) {
        return None;
    }
    let tapped = || Box::new(TargetFilter::TriggeringSource);
    let mut namesakes = TypedFilter::new(TypeFilter::Land).controller(ControllerRef::You);
    namesakes.properties = vec![
        FilterProp::DistinctFrom {
            reference: tapped(),
        },
        FilterProp::SharesQuality {
            quality: SharedQuality::Name,
            reference: Some(tapped()),
            relation: Default::default(),
        },
    ];
    echo.repeat_for = Some(QuantityExpr::Ref {
        qty: QuantityRef::ObjectCount {
            filter: TargetFilter::Typed(namesakes),
        },
    });
    Some(under_a_head(kind, echo))
}

// ---------------------------------------------------------------------------
// Another creature takes the blame
// ---------------------------------------------------------------------------

/// "You may suspect one of the other creatures. If you do, this creature is no longer
/// suspected." (Frantic Scapegoat) — CR 608.2d: one of the creatures that entered, chosen as
/// this resolves.
fn suspicion_passed_on(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        opt(alt((
            tag("if ~ is suspected, "),
            tag("if this creature is suspected, "),
        ))),
        opt(tag("you may ")),
        tag("suspect one of the other creatures. if you do, "),
        alt((tag("~"), tag("this creature"))),
        tag(" is no longer suspected"),
    ))
    .parse(lower);
    let (_, (while_suspected, offered, ..)) = parsed.ok()?;
    let performed = || {
        Some(AbilityCondition::EffectOutcome {
            signal: EffectOutcomeSignal::OptionalEffectPerformed,
        })
    };
    let mut cleared = step(
        kind,
        Effect::Unsuspect {
            target: TargetFilter::SelfRef,
            scope: EffectScope::Single,
        },
        None,
    );
    cleared.condition = performed();
    let mut blamed = step(
        kind,
        Effect::Suspect {
            target: TargetFilter::TrackedSet {
                id: TrackedSetId(0),
            },
            scope: EffectScope::All,
        },
        Some(cleared),
    );
    blamed.condition = performed();
    let mut pick = step(
        kind,
        Effect::ChooseObjectsIntoTrackedSet {
            chooser: TargetFilter::Controller,
            filter: TargetFilter::Typed(
                TypedFilter::creature().properties(vec![FilterProp::TriggerBatchMember]),
            ),
            min: 1,
            max: Some(1),
            cardinality: Some(ObjectSelectionCardinality::Exactly { count: 1 }),
            eligibility: None,
            constraint: None,
        },
        Some(blamed),
    );
    pick.condition = while_suspected.map(|_| AbilityCondition::SourceMatchesFilter {
        filter: TargetFilter::Typed(TypedFilter::default().properties(vec![FilterProp::Suspected])),
    });
    // The trigger itself is offered when its own "you may" was read there.
    pick.optional = offered.is_some();
    Some(pick)
}

// ---------------------------------------------------------------------------
// Milling one card at a time
// ---------------------------------------------------------------------------

/// "Target opponent mills a card, then repeats this process until a creature card or X cards
/// have been put into their graveyard this way, whichever comes first. If one or more
/// creature cards were put into that graveyard this way, sacrifice this artifact and put one
/// of them onto the battlefield under your control." (Helm of Obedience)
///
/// CR 608.2c + CR 614.6: each pass is a mill of its own, and a card a replacement sent
/// elsewhere was not put into the graveyard, so the process goes on past it. CR 609.3: it
/// ends with the library, when a pass can't mill.
fn milled_until(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    fn sentence(input: &str) -> OracleResult<'_, TypeFilter> {
        let (input, _) = (
            tag("target opponent mills a card"),
            alt((tag(", then "), tag(". then "), tag(". "))),
            tag("repeats this process until "),
        )
            .parse(input)?;
        let (input, sought) = parse_card_type(input)?;
        let (input, _) = tag(" or x cards have been put into their graveyard this way, whichever comes first. if one or more ").parse(input)?;
        let (rest, found) = sought_type(input)?;
        if sought != found {
            return Err(oracle_err(input));
        }
        let (input, _) = (
            tag(" cards were put into that graveyard this way, sacrifice "),
            alt((tag("~"), tag("this artifact"))),
            clause_joint,
            opt(tag("and ")),
            tag("put one of them onto the battlefield under your control"),
        )
            .parse(rest)?;
        Ok((input, sought))
    }
    let (_, sought) = all_consuming(sentence).parse(lower).ok()?;
    let in_graveyard = |sought: TypeFilter| {
        TargetFilter::Typed(
            TypedFilter::new(sought).properties(vec![FilterProp::InZone {
                zone: Zone::Graveyard,
            }]),
        )
    };
    let found = AbilityCondition::ZoneChangedThisWay {
        filter: TargetFilter::Typed(TypedFilter::new(sought.clone())),
        destination: Some(Zone::Graveyard),
        arrival_controller: None,
    };
    let mut put = move_to(
        Zone::Battlefield,
        TargetFilter::TrackedSetFiltered {
            id: TrackedSetId(0),
            filter: Box::new(in_graveyard(sought)),
            caused_by: Some(ThisWayCause::Milled),
        },
        None,
    );
    if let Effect::ChangeZone { enters_under, .. } = &mut put {
        *enters_under = Some(ControllerRef::You);
    }
    let mut put = step(kind, put, None);
    put.sub_link = SubAbilityLink::ContinuationStep;
    let mut sacrifice = step(
        kind,
        Effect::Sacrifice {
            target: TargetFilter::SelfRef,
            count: SacrificeSelection::Count(QuantityExpr::Fixed { value: 1 }),
            min_count: 0,
        },
        Some(put),
    );
    sacrifice.condition = Some(found.clone());
    // The predicate decides whether the process repeats; this marks where it ends.
    let again = step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::RepeatProcess,
        },
        Some(sacrifice),
    );
    let goes_on = AbilityCondition::And {
        conditions: vec![
            AbilityCondition::QuantityCheck {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::PreviousEffectCount,
                },
                comparator: Comparator::GE,
                rhs: QuantityExpr::Fixed { value: 1 },
            },
            AbilityCondition::Not {
                condition: Box::new(found),
            },
            AbilityCondition::QuantityCheck {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::RepeatedProcessSetSize {
                        filter: Box::new(in_graveyard(TypeFilter::Card)),
                    },
                },
                comparator: Comparator::LT,
                rhs: QuantityExpr::Ref {
                    qty: QuantityRef::Variable {
                        name: "X".to_string(),
                    },
                },
            },
        ],
    };
    let mut mill = parse_effect_chain("target opponent mills a card", kind);
    if !matches!(*mill.effect, Effect::Mill { .. }) || mill.sub_ability.is_some() {
        return None;
    }
    mill.sub_ability = Some(Box::new(again));
    mill.repeat_until = Some(RepeatContinuation::WhileCondition {
        condition: Box::new(goes_on),
        max_iterations: None,
    });
    Some(mill)
}

// ---------------------------------------------------------------------------
// The card and one it milled, returned together
// ---------------------------------------------------------------------------

/// "Return this card to its owner's hand and up to one creature card milled this way to the
/// battlefield under your control." (Avatar Destiny) — CR 608.2c: one verb, two returns.
fn back_with_a_milled_card(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            tag("return "),
            alt((tag("~"), tag("this card"))),
            tag(" to its owner's hand"),
        )),
        clause_joint,
        opt(tag("return ")),
        tag("up to one "),
        sought_type,
        tag(" card milled this way to the battlefield under your control"),
    ))
    .parse(lower);
    let (_, (own, _, _, _, sought, _)) = parsed.ok()?;
    let mut own = parse_effect_chain(own, kind);
    if own.sub_ability.is_some() {
        return None;
    }
    let mut milled = move_to(
        Zone::Battlefield,
        TargetFilter::TrackedSetFiltered {
            id: TrackedSetId(0),
            filter: Box::new(TargetFilter::Typed(TypedFilter::new(sought))),
            caused_by: Some(ThisWayCause::Milled),
        },
        None,
    );
    if let Effect::ChangeZone {
        enters_under,
        up_to,
        ..
    } = &mut milled
    {
        *enters_under = Some(ControllerRef::You);
        *up_to = true;
    }
    own.sub_ability = Some(Box::new(step(kind, milled, None)));
    Some(own)
}

// ---------------------------------------------------------------------------
// Copies of several exiled cards, cast for their costs
// ---------------------------------------------------------------------------

/// "Exile any number of target … cards from your graveyard. Copy them. You may cast any
/// number of the copies." (The Tale of Tamiyo) — CR 707.12: each card's copy is created in
/// exile and cast there, its costs paid, or left to cease to exist (CR 707.12a).
fn copies_cast_one_by_one(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(terminated(
        recognize((
            tag("exile any number of target "),
            take_until(". copy them"),
        )),
        tag(". copy them. you may cast any number of the copies"),
    ))
    .parse(lower);
    let (_, exiled) = parsed.ok()?;
    let mut exile = parse_effect_chain(exiled, kind);
    if !matches!(
        *exile.effect,
        Effect::ChangeZone {
            destination: Zone::Exile,
            ..
        }
    ) || exile.sub_ability.is_some()
    {
        return None;
    }
    let mut cast = parse_effect_chain("you may cast that card", kind);
    let Effect::CastFromZone { target, driver, .. } = &mut *cast.effect else {
        return None;
    };
    *target = TargetFilter::LastCreated;
    *driver = CastFromZoneDriver::DuringResolution;
    cast.optional = true;
    cast.target_choice_timing = TargetChoiceTiming::Resolution;
    cast.sub_link = SubAbilityLink::ContinuationStep;
    let mut copy = step(
        kind,
        Effect::CreateCardCopyByName {
            name: None,
            template: CardCopyTemplate::Object {
                of: TargetFilter::ParentTarget,
            },
            destination: Zone::Exile,
            count: QuantityExpr::Fixed { value: 1 },
        },
        Some(cast),
    );
    copy.repeat_for = Some(QuantityExpr::Ref {
        qty: QuantityRef::TrackedSetSize,
    });
    exile.sub_ability = Some(Box::new(copy));
    Some(exile)
}

// ---------------------------------------------------------------------------
// Two cards looked at, one of them buried
// ---------------------------------------------------------------------------

/// "Look at the top two cards of your library. Put one of them into your graveyard [and the
/// other back on top of your library]." (Jace, the Living Guildpact; Scion of Halaster) —
/// CR 608.2d: one of them, chosen as this resolves. CR 701.20e: a card looked at hasn't left
/// the library, so the other one stays where it is, named or not.
fn one_buried_one_back(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        delimited(
            tag("look at the top "),
            nom_primitives::parse_number,
            tag(" cards of your library"),
        ),
        clause_joint,
        opt(tag("then ")),
        tag("put one of them into your graveyard"),
        opt((
            clause_joint,
            opt(tag("put ")),
            alt((tag("the other"), tag("the rest"))),
            tag(" back on top of your library"),
        )),
    ))
    .parse(lower);
    let (_, (seen, ..)) = parsed.ok()?;
    Some(step(
        kind,
        Effect::Dig {
            player: TargetFilter::Controller,
            count: QuantityExpr::Fixed {
                value: i32::try_from(seen).ok()?,
            },
            destination: Some(Zone::Graveyard),
            keep_count: Some(1),
            keep_count_expr: None,
            up_to: false,
            filter: TargetFilter::Any,
            rest_destination: None,
            rest_remainder: DigRestRemainder::StayInLibrary,
            rest_split_top_count: None,
            rest_order: DigRestOrder::Preserve,
            reveal: false,
            enter_tapped: false,
            enters_attacking: false,
            source: DigSource::Library,
            enter_with_counters: Vec::new(),
            conditional_enter_with_counters: Vec::new(),
            second_keep: None,
            constraint: None,
            selection: Default::default(),
        },
        None,
    ))
}
