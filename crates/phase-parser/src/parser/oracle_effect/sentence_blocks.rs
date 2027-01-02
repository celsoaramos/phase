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
use crate::parser::oracle_keyword::parse_countering_restriction;
use crate::parser::oracle_nom::error::{oracle_err, OracleError, OracleResult};
use crate::parser::oracle_nom::primitives as nom_primitives;
use crate::parser::oracle_target::{parse_target, parse_type_phrase_folding};
use crate::types::ability::{
    AbilityCondition, AbilityCost, AbilityDefinition, AbilityKind, AdditionalCostOrigin,
    AggregateFunction, BidPrize, BidRivals, CardCopyTemplate, CardSelectionMode,
    CastFromZoneDriver, CastPermissionConstraint, CastingPermission, Chooser, Comparator,
    ContinuousModification, ControllerRef, CountScope, DamageChannel, DamageKindFilter,
    DigRestOrder, DigRestRemainder, DigSource, Effect, EffectOutcomeSignal, EffectScope,
    FilterProp, LibraryPosition, LibraryShuffleMode, MultiTargetSpec, ObjectHistoryClaim,
    ObjectScope, ObjectSelectionCardinality, PlayerFilter, PlayerScope, PowerTargetSlot,
    QuantityExpr, QuantityRef, RepeatContinuation, RevealUntilDisposition, RoundingMode,
    RuntimeHandler, SacrificeSelection, SharedQuality, SubAbilityLink, TargetChoiceTiming,
    TargetFilter, ThisWayCause, TypeFilter, TypedFilter, UnlessPayModifier,
    ZoneChoiceCandidateSource, ZoneOwner, ZoneRef,
};
use crate::types::ability::{
    AttachSelection, AttachmentReading, AttachmentReferent, BeforehandPayment, BlockInstruction,
    BlockPairDirection, CardTypeSetSource, CastManaObjectScope, CastManaSpentMetric, ChoiceType,
    ChosenGroupId, CoinFlipRun, CombatRelation, CombatRelationSubject, CreatureTypeSource,
    DamageSource, DelayedTriggerCondition, DelayedTriggerLifetime, DistributedZoneChoice, Duration,
    FaceDownProfile, ManaProduction, ObjectProperty, ObjectSelectionEligibility, OpponentMayScope,
    PerPlayerScope, PropertyAggregate, PtStat, PtValue, PtValueScope, StaticDefinition,
    TapStateChange, TopCardContest, TriggerDefinition, TurnOrderAnchor, ZoneChoiceChooser,
};
use crate::types::ability::{
    CombatDamageScope, ManaModification, ManaReplacementScope, PreventionAmount, ReplacedMana,
    ReplacementCondition, ReplacementDefinition, RestrictionExpiry,
};
use crate::types::game_state_kinds::{NextSpellModifier, RetargetScope};
use crate::types::identifiers::TrackedSetId;
use crate::types::keywords::Keyword;
use crate::types::mana::{ManaColor, ManaCost, ManaType};
use crate::types::phase::Phase;
use crate::types::player::PlayerCounterKind;
use crate::types::replacements::ReplacementEvent;
use crate::types::statics::StaticMode;
use crate::types::triggers::{ControlChangeSide, TriggerMode};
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
        .or_else(|| kept_by_condition(&lower, kind))
        .or_else(|| a_card_per_opponent(&lower, kind))
        .or_else(|| library_out_chosen_in(&lower, kind))
        .or_else(|| random_craft_material(&lower, kind))
        .or_else(|| next_adaptation(&lower, kind))
        .or_else(|| token_sized_by_its_maker(&lower, kind))
        .or_else(|| top_portion_search(&lower, kind))
        .or_else(|| revealed_below_the_result(&lower, kind))
        .or_else(|| uncounterable_by(&lower, kind))
        .or_else(|| life_for_what_it_had(text, &lower, kind))
        .or_else(|| back_to_hand_as_it_resolves(&lower, kind))
        .or_else(|| play_several_of_those(text, &lower, kind))
        .or_else(|| milled_card_by_waterbending(text, &lower, kind))
        .or_else(|| hands_exiled_for_energy(&lower, kind))
        .or_else(|| unless_you_waterbend(text, &lower, kind))
        .or_else(|| target_players_may_each_search(&lower, kind))
        .or_else(|| one_spared_by_each(&lower, kind))
        .or_else(|| doubling_coin_stakes(&lower, kind))
        .or_else(|| note_a_creature_type(&lower, kind))
        .or_else(|| creature_hidden_in_a_cloaked_pile(text, &lower, kind))
        .or_else(|| noted_spell_card_as_a_creature(text, &lower, kind))
        .or_else(|| cast_a_copy_of_the_noted_card(&lower, kind))
        .or_else(|| greatest_revealed_card_changes_targets(&lower, kind))
        .or_else(|| found_lands_shared_with_an_opponent(text, &lower, kind))
        .or_else(|| something_and_chaos_ensues(text, &lower, kind))
        .or_else(|| commanded_to_play(&lower, kind))
        .or_else(|| cast_behind_a_mask(&lower, kind))
        .or_else(|| sought_inside_and_outside(text, &lower, kind))
        .or_else(|| four_names_an_opponent_halves(text, &lower, kind))
        .or_else(|| blocked_only_in_their_sector(&lower, kind))
        .or_else(|| to_the_sector_of_your_choice(text, &lower, kind))
        .or_else(|| draw_for_each_noted_type(text, &lower, kind))
        .or_else(|| highest_life_wins(text, &lower, kind))
        .or_else(|| swept_with_its_source(text, &lower, kind))
        .or_else(|| lands_of_one_type_become_another(&lower, kind))
        .or_else(|| one_creature_type_for_another(text, &lower, kind))
        .or_else(|| votes_chosen_for_everyone(text, &lower, kind))
        .or_else(|| announced_x_becomes(&lower, kind))
        .or_else(|| control_while_attached(&lower, kind))
        .or_else(|| tapped_states_swapped(&lower, kind))
        .or_else(|| its_only_target_changes(&lower, kind))
        .or_else(|| enchanted_creature_strikes_outside_combat(&lower, kind))
        .or_else(|| later_unless_paid_before(&lower, kind))
        .or_else(|| mana_of_a_hybrid_symbol(&lower, kind))
        .or_else(|| spared_by_tapping(&lower, kind))
        .or_else(|| destroy_a_matching_pair(&lower, kind))
        .or_else(|| a_sword_whose_victims_are_exiled(&lower, kind))
        .or_else(|| held_revealed_in_hand(&lower, kind))
        .or_else(|| shielded_by_a_shared_color(&lower, kind))
        .or_else(|| one_or_two_creatures_held_back(&lower, kind))
        .or_else(|| a_card_back_or_everyone_hurt(&lower, kind))
        .or_else(|| one_spell_paid_with_any_mana(&lower, kind))
        .or_else(|| reborn_for_the_blocked(&lower, kind))
        .or_else(|| each_arranges_the_others_library(&lower, kind))
        .or_else(|| struck_through_its_equipment(text, &lower, kind))
        .or_else(|| converts_with_a_strong_attack(text, &lower, kind))
        .or_else(|| countered_for_its_name(&lower, kind))
        .or_else(|| discarded_if_anyone_pays(&lower, kind))
        .or_else(|| sacrifice_or_damage_ends_it(text, &lower, kind))
        .or_else(|| grows_by_the_exiled_creature(&lower, kind))
        .or_else(|| their_next_untap_step(text, &lower, kind))
        .or_else(|| blocks_rearranged(&lower, kind))
        .or_else(|| back_under_the_targets_control(&lower, kind))
        .or_else(|| phased_both_ways(&lower, kind))
        .or_else(|| twins_leave_together(&lower, kind))
        .or_else(|| punished_for_the_revealed_name(&lower, kind))
        .or_else(|| life_or_all_but_that_many(&lower, kind))
        .or_else(|| players_set_on_each_other(&lower, kind))
        .or_else(|| its_victims_return(&lower, kind))
        .or_else(|| drawn_with_the_helper(&lower, kind))
        .or_else(|| toughness_from_its_opponent(&lower, kind))
        .or_else(|| both_libraries_send_a_fighter(&lower, kind))
        .or_else(|| played_while_it_stays_on_top(&lower, kind))
        .or_else(|| counters_for_the_blocked_creature(text, &lower, kind))
        .or_else(|| countered_for_the_paid_name(&lower, kind))
        .or_else(|| thrown_with_its_creatures(&lower, kind))
        .or_else(|| auras_swept_by_owner(&lower, kind))
        .or_else(|| hand_exiled_by_turns(&lower, kind))
        .or_else(|| shielded_from_what_targets_it(&lower, kind))
        .or_else(|| shielded_with_its_color(&lower, kind))
        .or_else(|| tapped_for_colorless_instead(&lower, kind))
        .or_else(|| one_manifested_of_two(&lower, kind))
        .or_else(|| copy_of_the_imprinted_card(text, &lower, kind))
        .or_else(|| first_strike_unless_paid(&lower, kind))
        .or_else(|| band_gains_trample(&lower, kind))
        .or_else(|| only_walls_beside_it(&lower, kind))
        .or_else(|| boost_past_the_tapped_creature(text, &lower, kind))
        .or_else(|| aura_passed_to_another_land(&lower, kind))
        .or_else(|| sized_by_its_opponent_in_combat(&lower, kind))
        .or_else(|| kept_by_a_discard_that_destroys(text, &lower, kind))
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
/// The permanent itself, by its name or by what it is.
fn itself(input: &str) -> OracleResult<'_, &str> {
    alt((
        tag("~"),
        tag("this creature"),
        tag("this artifact"),
        tag("this enchantment"),
    ))
    .parse(input)
}

/// Whether `lower` is exactly `pieces`, however the clause splitter joined them.
fn says_in_turn(lower: &str, pieces: &[&'static str]) -> bool {
    let mut left = lower;
    for (index, piece) in pieces.iter().enumerate() {
        let joint: OracleResult<'_, _> = (
            clause_joint,
            opt(alt((tag("and then "), tag("and "), tag("then ")))),
        )
            .parse(left);
        if index > 0 {
            let Ok((after, _)) = joint else {
                return false;
            };
            left = after;
        }
        let said: OracleResult<'_, &str> = tag(*piece).parse(left);
        let Ok((after, _)) = said else {
            return false;
        };
        left = after;
    }
    left.is_empty()
}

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

fn move_all(destination: Zone, target: TargetFilter, origin: Option<Zone>) -> Effect {
    Effect::ChangeZoneAll {
        actor: Default::default(),
        origin,
        destination,
        target,
        enters_under: None,
        enter_tapped: EtbTapState::Unspecified,
        enters_attacking: false,
        enter_with_counters: Vec::new(),
        conditional_enter_with_counters: Vec::new(),
        face_down_profile: None,
        library_position: None,
        library_shuffle: LibraryShuffleMode::PerObject,
        random_order: false,
        host_restriction: None,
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
/// A body whose first instruction opens with an "if" that describes what it moves, read
/// before the clause splitter takes that "if" for a condition.
pub(super) fn try_parse_its_own_if(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let lower = text.trim().trim_end_matches('.').to_lowercase();
    its_victims_return(&lower, kind).or_else(|| shielded_from_what_targets_it(&lower, kind))
}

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
/// while the permission lasts. The same holds only for the other keywords that pay for a spell.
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
        [ContinuousModification::AddKeyword {
            keyword: Keyword::Affinity(_) | Keyword::Convoke | Keyword::Improvise | Keyword::Delve
        }]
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

// ---------------------------------------------------------------------------
// How many of the looked-at cards to keep, by a condition
// ---------------------------------------------------------------------------

/// "Look at the top five cards of your library. If you control more creatures than each other
/// player, put two of those cards into your hand. Otherwise, put one of them into your hand.
/// Then put the rest on the bottom of your library in any order." (Advice from the Fae) —
/// CR 608.2c: one look, kept one way or the other. Looking changes nothing the condition
/// reads, so each branch is the whole instruction with its own count.
fn kept_by_condition(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            tag("look at the top "),
            nom_primitives::parse_number,
            tag(" cards of your library"),
        )),
        tag(". if "),
        take_until(", put "),
        tag(", put "),
        nom_primitives::parse_number,
        tag(" of those cards into your hand. otherwise, put "),
        nom_primitives::parse_number,
        alt((tag(" of them"), tag(" of those cards"))),
        tag(" into your hand"),
        clause_joint,
        opt(tag("then ")),
        tag("put the rest on the bottom of your library in any order"),
    ))
    .parse(lower);
    let (_, (look, _, condition, _, more, _, fewer, ..)) = parsed.ok()?;
    let gate = parse_effect_chain(&format!("if {condition}, draw a card"), kind).condition?;
    let keeping = |count: u32| {
        let whole = format!(
            "{look}. put {count} of them into your hand and the rest on the bottom of your library in any order"
        );
        let dig = parse_effect_chain(&whole, kind);
        matches!(&*dig.effect, Effect::Dig { keep_count: Some(kept), .. } if *kept == count)
            .then_some(dig)
    };
    let mut kept = keeping(more)?;
    kept.condition = Some(gate);
    kept.else_ability = Some(Box::new(keeping(fewer)?));
    Some(under_a_head(kind, kept))
}

// ---------------------------------------------------------------------------
// One milled card for each opponent, back unless they pay
// ---------------------------------------------------------------------------

/// "For each opponent, you mill a card, then return that card from your graveyard to your hand
/// unless that player pays 3 life." (Sivriss, Nightmare Speaker) — CR 608.2c: the whole
/// process once per opponent. CR 118.12a: the payment stops the return alone.
fn a_card_per_opponent(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(delimited(
        (
            tag("for each opponent, you mill a card"),
            alt((tag(", then "), tag(". then "), tag(". "))),
            tag("return that card from your graveyard to your hand unless that player pays "),
        ),
        nom_primitives::parse_number,
        tag(" life"),
    ))
    .parse(lower);
    let (_, life) = parsed.ok()?;
    let mut back = step(
        kind,
        move_to(
            Zone::Hand,
            TargetFilter::ParentTarget,
            Some(Zone::Graveyard),
        ),
        None,
    );
    back.unless_pay = Some(UnlessPayModifier {
        cost: AbilityCost::PayLife {
            amount: QuantityExpr::Fixed {
                value: i32::try_from(life).ok()?,
            },
        },
        payer: TargetFilter::ScopedPlayer,
    });
    back.target_choice_timing = TargetChoiceTiming::Resolution;
    back.sub_link = SubAbilityLink::ContinuationStep;
    let mut mill = parse_effect_chain("mill a card", kind);
    mill.forward_result = true;
    mill.sub_ability = Some(Box::new(back));
    mill.repeat_for = Some(QuantityExpr::Ref {
        qty: QuantityRef::PlayerCount {
            filter: PlayerFilter::Opponent,
        },
    });
    Some(under_a_head(kind, mill))
}

// ---------------------------------------------------------------------------
// The library exiled, and a few exiled cards put in its place
// ---------------------------------------------------------------------------

/// "Choose up to seven face-up exiled cards you own. Exile all the cards from your library,
/// then put the chosen cards on top of your library." (Mirror of Fate) — CR 608.2d: chosen
/// before the library goes, so none of its cards can be.
fn library_out_chosen_in(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        delimited(
            tag("choose up to "),
            nom_primitives::parse_number,
            tag(" face-up exiled cards you own. exile all the cards from your library"),
        ),
        alt((tag(", then "), tag(". then "), tag(". "))),
        tag("put the chosen cards on top of your library"),
    ))
    .parse(lower);
    let (_, (most, ..)) = parsed.ok()?;
    let put = step(
        kind,
        Effect::PutAtLibraryPosition {
            target: TargetFilter::ParentTarget,
            count: QuantityExpr::Fixed {
                value: i32::try_from(most).ok()?,
            },
            position: LibraryPosition::Top,
            arranger: None,
        },
        None,
    );
    let mut exile = parse_effect_chain("exile all cards from your library", kind);
    if !matches!(*exile.effect, Effect::ChangeZoneAll { .. }) || exile.sub_ability.is_some() {
        return None;
    }
    exile.sub_ability = Some(Box::new(put));
    exile.sub_link = SubAbilityLink::SequentialSibling;
    // "The chosen cards" are the picks for both steps, not the two halves of a partition.
    let mut exile = step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::ParentTarget,
        },
        Some(exile),
    );
    exile.target_choice_timing = TargetChoiceTiming::Resolution;
    Some(step(
        kind,
        Effect::ChooseFromZone {
            count: most,
            zone: Zone::Exile,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Controller,
            filter: Some(TargetFilter::Not {
                filter: Box::new(TargetFilter::Typed(
                    TypedFilter::default().properties(vec![FilterProp::FaceDown]),
                )),
            }),
            chooser: Chooser::Controller.into(),
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: true,
            selection: Default::default(),
            constraint: None,
        },
        Some(exile),
    ))
}

// ---------------------------------------------------------------------------
// A craft material at random
// ---------------------------------------------------------------------------

/// "Choose an exiled card used to craft this artifact at random. You may cast that card
/// without paying its mana cost." (Cosmium Catalyst) — CR 702.167c: the cards its craft
/// exiled, as long as they are still there.
fn random_craft_material(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose an exiled card used to craft "),
        alt((tag("~"), tag("this artifact"), tag("this permanent"))),
        tag(" at random. "),
        recognize((
            tag("you may cast that card without paying its mana cost"),
            opt(char('.')),
        )),
    ))
    .parse(lower);
    let (_, (_, _, _, cast)) = parsed.ok()?;
    let mut cast = parse_effect_chain(cast, kind);
    let Effect::CastFromZone { target, driver, .. } = &mut *cast.effect else {
        return None;
    };
    *target = TargetFilter::ParentTarget;
    *driver = CastFromZoneDriver::DuringResolution;
    cast.optional = true;
    cast.target_choice_timing = TargetChoiceTiming::Resolution;
    cast.sub_link = SubAbilityLink::SequentialSibling;
    Some(step(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Exile,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::AllOwners,
            filter: Some(TargetFilter::ExiledBySource),
            chooser: Chooser::Controller.into(),
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: CardSelectionMode::Random,
            constraint: None,
        },
        Some(cast),
    ))
}

// ---------------------------------------------------------------------------
// The next adaptation
// ---------------------------------------------------------------------------

/// "The next time target creature adapts this turn, it adapts as though it had no +1/+1
/// counters on it." (Biomancer's Familiar) — CR 701.46a.
fn next_adaptation(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(delimited(
        tag("the next time "),
        take_until(" adapts this turn, it adapts"),
        tag(" adapts this turn, it adapts as though it had no +1/+1 counters on it"),
    ))
    .parse(lower);
    let (_, creature) = parsed.ok()?;
    let (target, unread) = parse_target(creature);
    if !unread.trim().is_empty() {
        return None;
    }
    Some(step(kind, Effect::AdaptIgnoringCounters { target }, None))
}

// ---------------------------------------------------------------------------
// A token whose size is another sentence
// ---------------------------------------------------------------------------

/// "Create a green Saproling creature token. It has "This token's power and toughness are each
/// equal to the number of fade counters on Saproling Burst."" (Saproling Burst) — CR 208.2a:
/// the same token "with" that ability makes (Gutter Grime).
fn token_sized_by_its_maker(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            tag("create a "),
            take_until(" token. it has \""),
            tag(" token"),
        )),
        tag(". it has "),
        recognize((
            alt((tag("\"~'s"), tag("\"this token's"))),
            tag(" power and toughness are each equal to "),
            rest,
        )),
    ))
    .parse(lower);
    let (_, (token, _, size)) = parsed.ok()?;
    let token = parse_effect_chain(&format!("{token} with {size}"), kind);
    matches!(*token.effect, Effect::Token { .. }).then_some(token)
}

// ---------------------------------------------------------------------------
// Searching part of a library
// ---------------------------------------------------------------------------

/// "Search the top third of your library, rounded up, for a card. Put that card into your hand,
/// then shuffle." (Assemble the Team) — CR 701.23a + CR 107.1a.
fn top_portion_search(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        preceded(
            tag("search the top "),
            alt((
                value(2, tag("half")),
                value(3, tag("third")),
                value(4, tag("quarter")),
            )),
        ),
        tag(" of your library, rounded "),
        alt((
            value(RoundingMode::Up, tag("up")),
            value(RoundingMode::Down, tag("down")),
        )),
        tag(", for "),
        take_until(". put that card into your hand"),
        tag(". put that card into your hand"),
        alt((tag(", then "), tag(". then "), tag(". "))),
        tag("shuffle"),
    ))
    .parse(lower);
    let (_, (divisor, _, rounding, _, sought, ..)) = parsed.ok()?;
    let mut search = parse_effect_chain(
        &format!("search your library for {sought}, put that card into your hand, then shuffle"),
        kind,
    );
    let Effect::SearchLibrary { filter, .. } = &mut *search.effect else {
        return None;
    };
    let portion =
        TargetFilter::Typed(
            TypedFilter::card().properties(vec![FilterProp::InTopOfLibrary {
                count: Box::new(QuantityExpr::DivideRounded {
                    inner: Box::new(QuantityExpr::Ref {
                        qty: QuantityRef::ZoneCardCount {
                            zone: ZoneRef::Library,
                            card_types: Vec::new(),
                            filter: None,
                            scope: CountScope::Controller,
                        },
                    }),
                    divisor,
                    rounding,
                }),
            }]),
        );
    *filter = match std::mem::replace(filter, TargetFilter::Any) {
        TargetFilter::Any => portion,
        described => TargetFilter::And {
            filters: vec![described, portion],
        },
    };
    Some(search)
}

// ---------------------------------------------------------------------------
// A reveal measured against a die roll
// ---------------------------------------------------------------------------

/// "Reveal the top card of your library. Whenever you reveal a card with mana value less than
/// the result this way, you may exile it. If you do, you may play it this turn." (Priority
/// Boarding) — CR 706.2: "the result" is that of the roll the ability triggered on.
fn revealed_below_the_result(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            opt(tag("you may ")),
            tag("reveal the top card of your library"),
            char('.'),
        )),
        tag(" whenever you reveal a card with mana value less than the result this way,"),
        recognize((
            tag(" you may exile it. if you do, you may play it this turn"),
            opt(char('.')),
        )),
    ))
    .parse(lower);
    let (_, (reveal, _, exile)) = parsed.ok()?;
    let mut block = parse_effect_chain(&format!("{reveal}{exile}"), kind);
    let offered = block.sub_ability.as_deref_mut()?;
    if !matches!(
        *offered.effect,
        Effect::ChangeZone {
            destination: Zone::Exile,
            ..
        }
    ) || offered.condition.is_some()
    {
        return None;
    }
    // CR 603.12: "whenever you reveal … this way" is a reflexive trigger, on the stack by itself.
    offered.condition = Some(AbilityCondition::And {
        conditions: vec![
            AbilityCondition::WhenYouDo,
            AbilityCondition::RevealedHasCardType {
                card_types: Vec::new(),
                additional_filter: Some(FilterProp::Cmc {
                    comparator: Comparator::LT,
                    value: QuantityExpr::Ref {
                        qty: QuantityRef::EventContextAmount,
                    },
                }),
                subtype_filter: None,
            },
        ],
    });
    Some(block)
}

// ---------------------------------------------------------------------------
// Spells only some spells can't counter
// ---------------------------------------------------------------------------

/// "Spells you control can't be countered by blue or black spells this turn[, and creatures you
/// control can't be the targets of blue or black spells this turn]." (Autumn's Veil) —
/// CR 101.2: the blanket prohibition (Veil of Summer) with a description of what it stops.
fn uncounterable_by(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            opt(nom_primitives::parse_color),
            opt(char(' ')),
            tag("spells you control "),
        )),
        parse_countering_restriction,
        tag(" this turn"),
        opt(preceded(alt((tag(", and "), tag(". "))), rest)),
    ))
    .parse(lower);
    let (_, (spells, restriction, _, second)) = parsed.ok()?;
    let mut first = parse_effect_chain(&format!("{spells}can't be countered this turn"), kind);
    let Effect::GenericEffect {
        static_abilities, ..
    } = &mut *first.effect
    else {
        return None;
    };
    let [prohibition] = &mut static_abilities[..] else {
        return None;
    };
    let qualified = StaticMode::CantBeCounteredBy { restriction };
    prohibition.mode = qualified.clone();
    prohibition.modifications = vec![ContinuousModification::AddStaticMode { mode: qualified }];
    if let Some(second) = second {
        let mut second = parse_effect_chain(second, kind);
        second.sub_link = SubAbilityLink::SequentialSibling;
        first.sub_ability = Some(Box::new(second));
    }
    Some(first)
}

// ---------------------------------------------------------------------------
// Life for the damage, up to what its recipient had
// ---------------------------------------------------------------------------

/// "… deals X damage to any target. You gain life equal to the damage dealt, but not more life
/// than the player's life total before the damage was dealt, the planeswalker's loyalty before
/// the damage was dealt, or the creature's toughness." (Drain Life) — CR 608.2h. Soul Burn adds
/// "the amount of {B} spent on X" to the limits; its own {B} was spent on the rest of the cost.
fn life_for_what_it_had(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    const GAIN: &str = ". you gain life equal to the damage dealt, but not more life than the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness";
    const GAIN_BY_MANA: &str = ". you gain life equal to the damage dealt, but not more than the amount of {b} spent on x, the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness";
    let parsed: OracleResult<'_, (&str, bool)> = all_consuming(alt((
        map(terminated(take_until(GAIN), tag(GAIN)), |deals| {
            (deals, false)
        }),
        map(
            terminated(take_until(GAIN_BY_MANA), tag(GAIN_BY_MANA)),
            |deals| (deals, true),
        ),
    )))
    .parse(lower);
    let (_, (deals, limited_by_mana)) = parsed.ok()?;
    let mut block = parse_effect_chain(&format!("{}. You gain 1 life", &text[..deals.len()]), kind);
    if !matches!(*block.effect, Effect::DealDamage { .. }) {
        return None;
    }
    let gain = block.sub_ability.as_deref_mut()?;
    let Effect::GainLife { amount, .. } = &mut *gain.effect else {
        return None;
    };
    *amount = QuantityExpr::Ref {
        qty: QuantityRef::DamageDealtThisTurn {
            source: Box::new(TargetFilter::SelfRef),
            target: Box::new(TargetFilter::Any),
            aggregate: AggregateFunction::Sum,
            group_by: None,
            damage_kind: DamageKindFilter::NoncombatOnly,
            channel: DamageChannel::Absorbed,
        },
    };
    if limited_by_mana {
        let black_on_x = QuantityExpr::ClampMin {
            inner: Box::new(QuantityExpr::Offset {
                inner: Box::new(QuantityExpr::Ref {
                    qty: QuantityRef::ManaSpentToCast {
                        scope: CastManaObjectScope::SelfObject,
                        metric: CastManaSpentMetric::OfColor {
                            color: ManaColor::Black,
                        },
                    },
                }),
                offset: -1,
            }),
            minimum: 0,
        };
        *amount = QuantityExpr::Min {
            exprs: vec![amount.clone(), black_on_x],
        };
    }
    Some(block)
}

// ---------------------------------------------------------------------------
// The next spell back to hand
// ---------------------------------------------------------------------------

/// "The next time you cast an instant or sorcery spell from your hand this turn, put that card
/// into your hand instead of into your graveyard as it resolves." (Soulfire Grand Master) —
/// CR 614.1a + CR 608.2n.
fn back_to_hand_as_it_resolves(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(delimited(
        (tag("the next time you cast a"), opt(char('n')), char(' ')),
        take_until(" spell from your hand this turn, "),
        (
            tag(" spell from your hand this turn, put that card into your hand instead of into your graveyard as it resolves"),
            opt(char('.')),
        ),
    ))
    .parse(lower);
    let (_, described) = parsed.ok()?;
    let (spell, unread) = parse_type_phrase_folding(described);
    if !unread.trim().is_empty() || matches!(spell, TargetFilter::Any) {
        return None;
    }
    Some(step(
        kind,
        Effect::GrantNextSpellAbility {
            modifier: NextSpellModifier::ReturnsToHandAsItResolves,
            player: PlayerScope::Controller,
            spell_filter: Some(TargetFilter::And {
                filters: vec![
                    spell,
                    TargetFilter::Typed(
                        TypedFilter::card()
                            .properties(vec![FilterProp::CastFromZone { zone: Zone::Hand }]),
                    ),
                ],
            }),
        },
        None,
    ))
}

// ---------------------------------------------------------------------------
// Up to N of the exiled cards
// ---------------------------------------------------------------------------

/// "Exile the top X cards of your library. You may play up to two of those cards until the end
/// of your next turn." (March of Reckless Joy) — CR 611.2a: the "one of those cards" permission
/// (Unlucky Witness) once per card allowed; each play uses one of them up for the whole pile.
fn play_several_of_those(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    fn one_play(def: &mut AbilityDefinition) -> Option<&mut AbilityDefinition> {
        if matches!(
            &*def.effect,
            Effect::GrantCastingPermission {
                permission: CastingPermission::PlayFromExile {
                    single_use: true,
                    ..
                },
                ..
            }
        ) {
            return Some(def);
        }
        one_play(def.sub_ability.as_deref_mut()?)
    }
    let parsed: OracleResult<'_, _> = (
        take_until("play up to "),
        tag("play up to "),
        nom_primitives::parse_number,
        tag(" of those cards"),
    )
        .parse(lower);
    let (after, (before, _, most, _)) = parsed.ok()?;
    let mut block = parse_effect_chain(
        &format!(
            "{}play one of those cards{}",
            &text[..before.len()],
            &text[text.len() - after.len()..]
        ),
        kind,
    );
    let grant = one_play(&mut block)?;
    for _ in 1..most {
        let mut again = grant.clone();
        again.sub_link = SubAbilityLink::SequentialSibling;
        grant.sub_ability = Some(Box::new(again));
    }
    Some(block)
}

// ---------------------------------------------------------------------------
// A milled card cast by waterbending
// ---------------------------------------------------------------------------

/// "Target opponent mills three cards. Exile up to one noncreature, nonland card from that
/// player's graveyard. For as long as you control ~, you may cast the exiled card during your
/// turn by waterbending {X} rather than paying its mana cost, where X is its mana value."
/// (Hama, the Bloodbender) — CR 118.9 + CR 701.67a.
fn milled_card_by_waterbending(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        take_until(". exile up to one "),
        tag(". exile up to one "),
        take_until(" from that player's graveyard. for as long as you control "),
        tag(" from that player's graveyard. "),
        recognize((tag("for as long as you control "), take_until(", you may cast the exiled card"), tag(", you may cast the exiled card"))),
        tag(" during your turn by waterbending {x} rather than paying its mana cost, where x is its mana value"),
        opt(char('.')),
    ))
    .parse(lower);
    let (_, (mills, _, described, _, lasting, ..)) = parsed.ok()?;
    let (card, unread) = parse_type_phrase_folding(described);
    if !unread.trim().is_empty() {
        return None;
    }
    let mut cast = parse_effect_chain(&format!("{lasting} without paying its mana cost"), kind);
    let Effect::CastFromZone {
        target,
        without_paying_mana_cost,
        alt_ability_cost,
        constraint,
        duration: Some(_),
        ..
    } = &mut *cast.effect
    else {
        return None;
    };
    *target = TargetFilter::ParentTarget;
    *without_paying_mana_cost = false;
    *alt_ability_cost = Some(AbilityCost::Waterbend {
        cost: ManaCost::SelfManaValue,
    });
    *constraint = Some(CastPermissionConstraint::DuringYourTurn);
    cast.sub_link = SubAbilityLink::SequentialSibling;
    let exile = step(
        kind,
        move_to(
            Zone::Exile,
            TargetFilter::ParentTarget,
            Some(Zone::Graveyard),
        ),
        Some(cast),
    );
    // "The exiled card" is the pick for both steps, not the other half of a partition.
    let mut exile = step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::ParentTarget,
        },
        Some(exile),
    );
    exile.target_choice_timing = TargetChoiceTiming::Resolution;
    let mut choice = step(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Graveyard,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::TargetedPlayer,
            filter: Some(card),
            chooser: Chooser::Controller.into(),
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: true,
            selection: Default::default(),
            constraint: None,
        },
        Some(exile),
    );
    choice.sub_link = SubAbilityLink::SequentialSibling;
    let mut block = parse_effect_chain(&text[..mills.len()], kind);
    if !matches!(*block.effect, Effect::Mill { .. }) || block.sub_ability.is_some() {
        return None;
    }
    block.sub_ability = Some(Box::new(choice));
    Some(block)
}

// ---------------------------------------------------------------------------
// Hands exiled for the energy paid
// ---------------------------------------------------------------------------

/// "Each player may exile their hand and draw a number of cards equal to the amount of {E} paid
/// this way. If seven or more {E} was paid this way, you may play cards you own exiled this way
/// until the end of your next turn." (Wheel of Potential) — CR 107.14: the amount the previous
/// paragraph's "you may pay any amount of {E}" settled, which that payment binds as X.
fn hands_exiled_for_energy(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("each player may exile their hand"),
        clause_joint,
        tag("draw a number of cards equal to the amount of {e} paid this way"),
        opt(preceded(
            tag(". if "),
            (
                terminated(nom_primitives::parse_number, tag(" or more {e} was paid this way, ")),
                recognize((
                    tag("you may play cards you own exiled this way until the end of your next turn"),
                    opt(char('.')),
                )),
            ),
        )),
    ))
    .parse(lower);
    let (_, (.., rider)) = parsed.ok()?;
    let paid = QuantityExpr::Ref {
        qty: QuantityRef::Variable {
            name: "X".to_string(),
        },
    };
    let mut exile = parse_effect_chain(
        "each player may exile their hand and draw seven cards",
        kind,
    );
    let draw = exile.sub_ability.as_deref_mut()?;
    let Effect::Draw { count, .. } = &mut *draw.effect else {
        return None;
    };
    *count = paid.clone();
    if let Some((least, _)) = rider {
        let mut play = parse_effect_chain(
            "you may play those cards until the end of your next turn",
            kind,
        );
        let Effect::GrantCastingPermission { target, .. } = &mut *play.effect else {
            return None;
        };
        *target = TargetFilter::TrackedSetFiltered {
            id: TrackedSetId(0),
            filter: Box::new(TargetFilter::Typed(TypedFilter::card().properties(vec![
                FilterProp::Owned {
                    controller: ControllerRef::You,
                },
            ]))),
            caused_by: Some(ThisWayCause::Exiled),
        };
        play.condition = Some(AbilityCondition::QuantityCheck {
            lhs: paid,
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed {
                value: i32::try_from(least).ok()?,
            },
        });
        play.sub_link = SubAbilityLink::SequentialSibling;
        draw.sub_ability = Some(Box::new(play));
    }
    Some(under_a_head(kind, exile))
}

// ---------------------------------------------------------------------------
// Unless you waterbend
// ---------------------------------------------------------------------------

/// "Discard a card unless you waterbend {2}." (Waterbending Lesson) — CR 118.12a +
/// CR 701.67a: the payment is mana that artifacts and creatures may help with.
fn unless_you_waterbend(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        opt(tag("then ")),
        take_until(" unless you waterbend {"),
        delimited(
            tag(" unless you waterbend {"),
            nom_primitives::parse_number,
            char('}'),
        ),
    ))
    .parse(lower);
    let (_, (then, instruction, amount)) = parsed.ok()?;
    let start = then.map_or(0, str::len);
    let mut taxed = parse_effect_chain(&text[start..start + instruction.len()], kind);
    if taxed.sub_ability.is_some() || taxed.unless_pay.is_some() {
        return None;
    }
    taxed.unless_pay = Some(UnlessPayModifier {
        cost: AbilityCost::Waterbend {
            cost: ManaCost::generic(amount),
        },
        payer: TargetFilter::Controller,
    });
    Some(under_a_head(kind, taxed))
}

// ---------------------------------------------------------------------------
// Any number of target players searching
// ---------------------------------------------------------------------------

/// "Any number of target players may each search their library for a basic land card, put it
/// onto the battlefield under their control, then shuffle." (Turtle Tracks) — CR 115.1d +
/// CR 701.23a: every chosen player's own choice and own search.
fn target_players_may_each_search(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("any number of target players may each search their library for "),
        is_not(",."),
        clause_joint,
        tag("put it onto the battlefield under their control"),
        alt((tag(", then "), tag(". then "), tag(". "))),
        tag("shuffle"),
    ))
    .parse(lower);
    let (_, (_, sought, ..)) = parsed.ok()?;
    let group = ChosenGroupId::declared_player(0);
    let mut search = parse_effect_chain(
        &format!(
            "each player may search their library for {sought}, put it onto the battlefield, then shuffle"
        ),
        kind,
    );
    if search.player_scope != Some(PlayerFilter::All) {
        return None;
    }
    search.player_scope = Some(PlayerFilter::DeclaredPlayers { group });
    search.sub_link = SubAbilityLink::SequentialSibling;
    let mut chosen = step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Player,
        },
        Some(search),
    );
    chosen.declares_chosen_group = Some(group);
    chosen.multi_target = Some(MultiTargetSpec {
        min: QuantityExpr::Fixed { value: 0 },
        max: None,
    });
    Some(under_a_head(kind, chosen))
}

// ---------------------------------------------------------------------------
// One creature spared by each player
// ---------------------------------------------------------------------------

/// "Choose a creature you control, then each opponent chooses a creature they control with
/// equal or lesser power. If you chose a creature this way, exile each creature not chosen by
/// any player this way." (Sculpted Sunburst) — CR 608.2d: nobody's creature is a target, and
/// each opponent's choice is measured against yours.
fn one_spared_by_each(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose a creature you control"),
        alt((tag(", then "), tag(". then "), tag(". "))),
        tag("each opponent chooses a creature they control with equal or lesser power. "),
        tag("if you chose a creature this way, exile each creature not chosen by any player this way"),
    ))
    .parse(lower);
    parsed.ok()?;
    let chosen = || FilterProp::InTrackedSet {
        id: TrackedSetId(0),
    };
    let yours = || TypedFilter::creature().controller(ControllerRef::You);
    let mut exile = parse_effect_chain("exile all creatures", kind);
    let Effect::ChangeZoneAll {
        target: TargetFilter::Typed(population),
        ..
    } = &mut *exile.effect
    else {
        return None;
    };
    population.properties.push(FilterProp::Not {
        prop: Box::new(chosen()),
    });
    exile.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::FilteredTrackedSetSize {
                filter: Box::new(TargetFilter::Typed(yours())),
                caused_by: None,
                destination: None,
            },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    });
    exile.sub_link = SubAbilityLink::SequentialSibling;
    // Yours is chosen first, so it is the strongest of the chosen ones from then on.
    let weaker = TypedFilter::creature().properties(vec![FilterProp::PtComparison {
        stat: PtStat::Power,
        scope: PtValueScope::Current,
        comparator: Comparator::LE,
        value: QuantityExpr::Ref {
            qty: QuantityRef::PropertyAggregate(
                PropertyAggregate::new(
                    AggregateFunction::Max,
                    ObjectProperty::Power,
                    CardTypeSetSource::Objects {
                        filter: TargetFilter::Typed(
                            TypedFilter::creature().properties(vec![chosen()]),
                        ),
                    },
                )
                .ok()?,
            ),
        },
    }]);
    let each = PerPlayerScope::AllPlayers;
    let mut spared = step(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Battlefield,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Each(each),
            filter: Some(TargetFilter::Or {
                filters: vec![TargetFilter::Typed(yours()), TargetFilter::Typed(weaker)],
            }),
            chooser: ZoneChoiceChooser::Each(DistributedZoneChoice::Scope(each)),
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: Default::default(),
            constraint: None,
        },
        Some(exile),
    );
    spared.starting_with = Some(TurnOrderAnchor::Player(ControllerRef::You));
    Some(under_a_head(kind, spared))
}

// ---------------------------------------------------------------------------
// Coins flipped for doubling life stakes
// ---------------------------------------------------------------------------

/// "Flip a coin. If you win the flip, you gain 1 life and target opponent loses 1 life, and
/// you decide whether to flip again. If you lose the flip, you lose 1 life and that opponent
/// gains 1 life, and that player decides whether to flip again. Double the life stakes with
/// each flip." (Game of Chaos) — CR 705.2 + CR 608.2c: one process, repeated while the player
/// each result names keeps asking for it. The stake is the printed amount doubled once for
/// each flip after the first.
fn doubling_coin_stakes(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let joint = || alt((tag(", and "), tag(" and "), tag(". "), tag(", ")));
    let life = || delimited(char(' '), nom_primitives::parse_number, tag(" life"));
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("flip a coin. if you win the flip, you gain"),
        life(),
        joint(),
        preceded(tag("target opponent loses"), life()),
        joint(),
        tag("you decide whether to flip again. if you lose the flip, you lose"),
        life(),
        joint(),
        preceded(tag("that opponent gains"), life()),
        joint(),
        tag("that player decides whether to flip again. double the life stakes with each flip"),
    ))
    .parse(lower);
    let (_, (_, stake, _, lost, _, _, own_loss, _, gained, ..)) = parsed.ok()?;
    if [lost, own_loss, gained] != [stake; 3] {
        return None;
    }
    let stake = || QuantityExpr::Multiply {
        factor: i32::try_from(stake).unwrap_or(i32::MAX),
        inner: Box::new(QuantityExpr::Power {
            base: 2,
            exponent: Box::new(QuantityExpr::Offset {
                inner: Box::new(QuantityExpr::Ref {
                    qty: QuantityRef::CoinFlips { result: None },
                }),
                offset: -1,
            }),
        }),
    };
    let gains = |player, next| {
        step(
            kind,
            Effect::GainLife {
                amount: stake(),
                player,
            },
            next,
        )
    };
    let loses = |player, next| {
        step(
            kind,
            Effect::LoseLife {
                amount: stake(),
                target: Some(player),
            },
            next,
        )
    };
    // CR 608.2d: the one who won the flip is the one asked.
    let again = |asked| {
        let mut again = step(
            kind,
            Effect::RuntimeHandled {
                handler: RuntimeHandler::RepeatProcess,
            },
            None,
        );
        again.optional = true;
        again.optional_player = asked;
        again.description = Some("Flip again".to_string());
        Some(again)
    };
    let (you, opponent) = (TargetFilter::Controller, TargetFilter::ParentTarget);
    let group = ChosenGroupId::declared_player(0);
    let asked = TargetFilter::DeclaredPlayer { group };
    let won = gains(you.clone(), Some(loses(opponent.clone(), again(None))));
    let lost = loses(you, Some(gains(opponent, again(Some(asked)))));
    let flip = step(
        kind,
        Effect::FlipCoins {
            flips: CoinFlipRun::Exactly {
                count: QuantityExpr::Fixed { value: 1 },
            },
            win_effect: Some(Box::new(won)),
            lose_effect: Some(Box::new(lost)),
            flipper: TargetFilter::Controller,
        },
        None,
    );
    let mut game = parse_effect_chain("choose target opponent", kind);
    if !matches!(*game.effect, Effect::TargetOnly { .. }) || game.sub_ability.is_some() {
        return None;
    }
    game.declares_chosen_group = Some(group);
    game.sub_ability = Some(Box::new(flip));
    let mut process = under_a_head(kind, game);
    process.repeat_until = Some(RepeatContinuation::WhileCondition {
        condition: Box::new(AbilityCondition::EffectOutcome {
            signal: EffectOutcomeSignal::RepeatDirectiveReached,
        }),
        max_iterations: None,
    });
    Some(process)
}

// ---------------------------------------------------------------------------
// Creature types noted for an object
// ---------------------------------------------------------------------------

/// "Note one of its creature types that hasn't been noted for ~'s Journal." (the token of
/// Volo, Itinerant Scholar) — CR 607.2d: a choice kept by the noting object itself.
fn note_a_creature_type(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(delimited(
        tag("note "),
        alt((
            value(
                CreatureTypeSource::TriggeringObject,
                tag("one of its creature types"),
            ),
            value(CreatureTypeSource::All, tag("a creature type")),
        )),
        (
            tag(" that hasn't been noted for "),
            alt((recognize((tag("~'s "), is_not(" ,."))), tag("~"))),
        ),
    ))
    .parse(lower);
    let (_, among) = parsed.ok()?;
    Some(step(
        kind,
        Effect::Choose {
            choice_type: ChoiceType::UnnotedCreatureType { among },
            persist: true,
            selection: Default::default(),
            chooser: ControllerRef::You,
        },
        None,
    ))
}

/// "Draw a card for each creature type noted for target permanent you control named Volo's
/// Journal." (Volo, Itinerant Scholar) — the notes are the target's.
fn draw_for_each_noted_type(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("draw a card for each creature type noted for "),
        recognize((tag("target "), is_not(",."))),
    ))
    .parse(lower);
    let (_, (head, noted)) = parsed.ok()?;
    let (target, rest) = parse_target(&text[head.len()..head.len() + noted.len()]);
    if !rest.trim().is_empty() {
        return None;
    }
    let draw = step(
        kind,
        Effect::Draw {
            count: QuantityExpr::Ref {
                qty: QuantityRef::NotedCreatureTypes,
            },
            target: TargetFilter::Controller,
        },
        None,
    );
    Some(step(kind, Effect::TargetOnly { target }, Some(draw)))
}

// ---------------------------------------------------------------------------
// A creature and cards of the library, cloaked together
// ---------------------------------------------------------------------------

/// "Exile target nontoken creature you own and the top two cards of your library in a
/// face-down pile, shuffle that pile, then cloak those cards. They enter tapped." (Become
/// Anonymous) — CR 701.58a + CR 701.24a: once shuffled, nobody knows which one is which.
fn creature_hidden_in_a_cloaked_pile(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((tag("exile target "), take_until(" and the top "))),
        delimited(
            tag(" and the top "),
            nom_primitives::parse_number,
            (
                alt((tag(" cards"), tag(" card"))),
                tag(" of your library in a face-down pile"),
            ),
        ),
        (clause_joint, tag("shuffle that pile")),
        alt((tag(", then "), tag(". then "), tag(". "))),
        tag("cloak those cards"),
        opt(tag(". they enter tapped")),
    ))
    .parse(lower);
    let (_, (exiled, count, .., tapped)) = parsed.ok()?;
    let pile = || TargetFilter::TrackedSet {
        id: TrackedSetId(0),
    };
    let mut cloaked = move_all(Zone::Battlefield, pile(), Some(Zone::Exile));
    if let Effect::ChangeZoneAll {
        enters_under,
        enter_tapped,
        face_down_profile,
        ..
    } = &mut cloaked
    {
        *enters_under = Some(ControllerRef::You);
        *face_down_profile = Some(FaceDownProfile::cloaked_2_2());
        if tapped.is_some() {
            *enter_tapped = EtbTapState::Tapped;
        }
    }
    let cloak = step(kind, cloaked, None);
    let shuffle = step(kind, Effect::Shuffle { target: pile() }, Some(cloak));
    let top = step(
        kind,
        Effect::ExileTop {
            actor: Default::default(),
            player: TargetFilter::Controller,
            count: QuantityExpr::Fixed {
                value: i32::try_from(count).ok()?,
            },
            position: LibraryPosition::Top,
            face_down: true,
        },
        Some(shuffle),
    );
    let mut exile = parse_effect_chain(&text[..exiled.len()], kind);
    if !matches!(*exile.effect, Effect::ChangeZone { .. }) || exile.sub_ability.is_some() {
        return None;
    }
    exile.sub_ability = Some(Box::new(top));
    Some(exile)
}

// ---------------------------------------------------------------------------
// Searched cards, one of them for an opponent
// ---------------------------------------------------------------------------

/// "Search your library for up to four basic land cards and reveal them. Put one of them onto
/// the battlefield tapped under an opponent's control if the {3}{G} cost was paid. Put two of
/// them onto the battlefield tapped under your control and the rest into your hand. Then
/// shuffle." (Verdant Mastery) — CR 118.9 + CR 608.2c: the opponent's card is taken first,
/// then yours, and what is left goes to the hand.
fn found_lands_shared_with_an_opponent(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            tag("search your library for up to "),
            is_not("."),
            opt(tag(". reveal them")),
        )),
        delimited(
            tag(". put "),
            nom_primitives::parse_number,
            tag(" of them onto the battlefield tapped under an opponent's control if the "),
        ),
        (
            many1(delimited(char('{'), is_not("{}"), char('}'))),
            tag(" cost was paid. put "),
        ),
        terminated(
            nom_primitives::parse_number,
            tag(" of them onto the battlefield tapped under your control"),
        ),
        alt((tag(" and "), tag(". "))),
        tag("the rest into your hand"),
        alt((tag(". then "), tag(", then "), tag(". "))),
        tag("shuffle"),
    ))
    .parse(lower);
    let (_, (sought, theirs, _, yours, ..)) = parsed.ok()?;
    let take = |count: u32, under: ControllerRef, next: Option<AbilityDefinition>| {
        let mut enter = move_to(
            Zone::Battlefield,
            TargetFilter::ParentTarget,
            Some(Zone::Library),
        );
        if let Effect::ChangeZone {
            enters_under,
            enter_tapped,
            ..
        } = &mut enter
        {
            *enters_under = Some(under);
            *enter_tapped = EtbTapState::Tapped;
        }
        let mut enter = step(kind, enter, next);
        enter.sub_link = SubAbilityLink::ContinuationStep;
        step(
            kind,
            Effect::ChooseFromZone {
                count,
                zone: Zone::Library,
                additional_zones: Vec::new(),
                zone_owner: ZoneOwner::Controller,
                // What the first pick took is no longer there to take.
                filter: Some(TargetFilter::Typed(TypedFilter::default().properties(
                    vec![FilterProp::InZone {
                        zone: Zone::Library,
                    }],
                ))),
                chooser: Chooser::Controller.into(),
                candidate_source: ZoneChoiceCandidateSource::Tracked,
                reciprocal_role: None,
                gather_role: None,
                up_to: false,
                selection: Default::default(),
                constraint: None,
            },
            Some(enter),
        )
    };
    let shuffle = step(
        kind,
        Effect::Shuffle {
            target: TargetFilter::Controller,
        },
        None,
    );
    // Only what neither pick took is still in the library.
    let rest = step(
        kind,
        move_all(
            Zone::Hand,
            TargetFilter::TrackedSet {
                id: TrackedSetId(0),
            },
            Some(Zone::Library),
        ),
        Some(shuffle),
    );
    let paid = || Some(AbilityCondition::AlternativeManaCostPaid);
    let mut given = take(theirs, ControllerRef::ChosenPlayer { index: 0 }, None);
    given.condition = paid();
    if let Some(enter) = given.sub_ability.as_deref_mut() {
        enter.condition = paid();
        enter.sub_ability = Some(Box::new(take(yours, ControllerRef::You, Some(rest))));
    }
    let mut opponent = step(
        kind,
        Effect::Choose {
            choice_type: ChoiceType::Opponent {
                restriction: None,
                distinctness: Default::default(),
            },
            persist: false,
            selection: Default::default(),
            chooser: ControllerRef::You,
        },
        Some(given),
    );
    opponent.condition = paid();
    let mut search = parse_effect_chain(&text[..sought.len()], kind);
    if !matches!(*search.effect, Effect::SearchLibrary { .. }) {
        return None;
    }
    search.sub_ability = Some(Box::new(opponent));
    Some(search)
}

/// "You draw a card and chaos ensues" (Missy) — CR 311.7: chaos ensuing is an instruction of its
/// own, after the one it is joined to.
fn something_and_chaos_ensues(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(terminated(
        take_until(" and chaos ensues"),
        tag(" and chaos ensues"),
    ))
    .parse(lower);
    let (_, first) = parsed.ok()?;
    let mut first = parse_effect_chain(&text[..first.len()], kind);
    // In a villainous choice the two belong to the second option, which comes back here alone.
    if first.sub_ability.is_some()
        || matches!(
            *first.effect,
            Effect::Unimplemented { .. } | Effect::ChooseOneOf { .. }
        )
    {
        return None;
    }
    first.sub_ability = Some(Box::new(step(kind, Effect::ChaosEnsues, None)));
    Some(first)
}

// ---------------------------------------------------------------------------
// Searches that reach outside the game
// ---------------------------------------------------------------------------

/// "Search your library, graveyard, and/or outside the game for an instant or sorcery card you
/// own, reveal it, and put it into your hand. If you search your library this way, shuffle."
/// (Invasion of Arcavios) — the search of library and graveyard, with outside the game as one more
/// place to choose (CR 400.11b), offered only while there is something there.
fn sought_inside_and_outside(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("search your library, graveyard, and/or outside the game for "),
        take_until(" you own, reveal it"),
        tag(" you own, reveal it"),
        alt((
            tag(", and put it into your hand. "),
            tag(". put it into your hand. "),
        )),
        tag("if you search your library this way, shuffle"),
    ))
    .parse(lower);
    let (_, (head, sought, ..)) = parsed.ok()?;
    let sought = &text[head.len()..head.len() + sought.len()];
    let mut inside = parse_effect_chain(
        &format!(
            "Search your library and/or graveyard for {sought}, reveal it, and put it into your hand. If you search your library this way, shuffle."
        ),
        kind,
    );
    let outside = parse_effect_chain(
        &format!(
            "You may reveal {sought} you own from outside the game and put it into your hand."
        ),
        kind,
    );
    if !matches!(*outside.effect, Effect::SearchOutsideGame { .. }) {
        return None;
    }
    let Effect::ChooseOneOf { branches, .. } = &mut *inside.effect else {
        return None;
    };
    branches.push(outside);
    Some(inside)
}

/// "Search your library and/or outside the game for exactly four legendary creature cards you own
/// with different names, then reveal those cards. An opponent chooses two of them. Put the chosen
/// cards into your hand and shuffle the rest into your library." (Turtles Forever) — CR 701.23a:
/// the cards an opponent leaves never left the library.
fn four_names_an_opponent_halves(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("search your library and/or outside the game for "),
        take_until(" you own with different names"),
        tag(" you own with different names"),
        alt((tag(", then reveal "), tag(". reveal "), tag(" and reveal "))),
        alt((tag("those cards"), tag("them"))),
        tag(". an opponent chooses "),
        nom_primitives::parse_number,
        tag(" of them. put the chosen cards into your hand"),
        alt((tag(" and "), tag(". "))),
        tag("shuffle the rest into your library"),
    ))
    .parse(lower);
    let (_, (head, sought, _, _, _, _, chosen, ..)) = parsed.ok()?;
    let sought = &text[head.len()..head.len() + sought.len()];
    let mut search = parse_effect_chain(
        &format!("Search your library for {sought} with different names and reveal them."),
        kind,
    );
    if !matches!(*search.effect, Effect::SearchLibrary { .. }) {
        return None;
    }
    let shuffle = step(
        kind,
        Effect::Shuffle {
            target: TargetFilter::Controller,
        },
        None,
    );
    let mut keep = step(
        kind,
        move_to(Zone::Hand, TargetFilter::ParentTarget, Some(Zone::Library)),
        Some(shuffle),
    );
    keep.sub_link = SubAbilityLink::ContinuationStep;
    search.sub_ability = Some(Box::new(step(
        kind,
        Effect::ChooseFromZone {
            count: chosen,
            zone: Zone::Library,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Controller,
            filter: None,
            chooser: Chooser::Opponent.into(),
            candidate_source: ZoneChoiceCandidateSource::Tracked,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: Default::default(),
            constraint: None,
        },
        Some(keep),
    )));
    Some(search)
}

// ---------------------------------------------------------------------------
// Playing another player's hand for them
// ---------------------------------------------------------------------------

/// "Look at target opponent's hand and choose a card from it. You control that player until ~
/// finishes resolving. The player plays that card if able. While doing so, … If the chosen card is
/// cast as a spell, you control the player while that spell is resolving." (Word of Command) —
/// CR 723.2 + CR 723.5: the player casts it, for its cost and with mana of their own lands, and every
/// choice is yours.
fn commanded_to_play(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((
            tag("look at target opponent's hand"),
            alt((tag(" and "), tag(". "))),
            tag("choose a card from it"),
        )),
        tag(". you control that player until ~ finishes resolving. "),
        tag("the player plays that card if able. "),
        tag("while doing so, the player can activate mana abilities only if they're from lands that player controls and only if mana they produce is spent to activate other mana abilities of lands the player controls and/or to play that card. "),
        tag("if the chosen card is cast as a spell, you control the player while that spell is resolving"),
    ))
    .parse(lower);
    let (_, (look, ..)) = parsed.ok()?;
    let mut block = parse_effect_chain(look, kind);
    if !matches!(*block.effect, Effect::RevealHand { .. }) || block.sub_ability.is_some() {
        return None;
    }
    let mut play = step(
        kind,
        Effect::CastFromZone {
            caster: TargetFilter::ParentTargetOwner,
            target: TargetFilter::ParentTarget,
            without_paying_mana_cost: false,
            mode: crate::types::ability::CardPlayMode::Play,
            cast_transformed: false,
            alt_ability_cost: None,
            constraint: None,
            duration: None,
            driver: CastFromZoneDriver::DuringResolution,
            mana_spend_permission: None,
            additional_cost: None,
            cast_cost_modifier: None,
        },
        None,
    );
    play.sub_link = SubAbilityLink::ContinuationStep;
    let mut command = step(kind, Effect::CommandPlayer, Some(play));
    command.sub_link = SubAbilityLink::ContinuationStep;
    block.sub_ability = Some(Box::new(command));
    Some(block)
}

/// "You may choose a creature card in your hand whose mana cost could be paid by some amount of, or
/// all of, the mana you spent on {X}. If you do, you may cast that card face down as a 2/2 creature
/// spell without paying its mana cost. If the creature that spell becomes as it resolves has not
/// been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead
/// it's turned face up and …" (Illusionary Mask) — the replacement goes with the creature the cast
/// makes (CR 614.1a).
fn cast_behind_a_mask(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("you may choose a creature card in your hand whose mana cost could be paid by some amount of, or all of, the mana you spent on {x}. "),
        tag("if you do, you may cast that card face down as a 2/2 creature spell without paying its mana cost. "),
        tag("if the creature that spell becomes as it resolves has not been turned face up and would assign or deal damage, be dealt damage, or become tapped, instead "),
        tag("it's turned face up and assigns or deals damage, is dealt damage, or becomes tapped"),
    ))
    .parse(lower);
    parsed.ok()?;
    Some(AbilityDefinition::new(
        kind,
        Effect::MaskedCast { casting: false },
    ))
}

// ---------------------------------------------------------------------------
// Sectors (Space Beleren)
// ---------------------------------------------------------------------------

/// Narrows a filter over creatures to the ones in a sector.
fn in_sector(filter: &mut TargetFilter, sector: Option<crate::types::ability::Sector>) -> bool {
    match filter {
        TargetFilter::Typed(typed) => {
            typed.properties.push(FilterProp::InSector { sector });
            true
        }
        _ => false,
    }
}

/// "Creatures in each sector can be blocked this turn only by creatures in the same sector." —
/// CR 702.158e + CR 509.1b.
fn blocked_only_in_their_sector(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("creatures in each sector can be blocked this turn "),
        tag("only by creatures in the same sector"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut evasion = parse_effect_chain(
        "Creatures can't be blocked this turn except by creatures.",
        kind,
    );
    let Effect::GenericEffect {
        static_abilities, ..
    } = &mut *evasion.effect
    else {
        return None;
    };
    let [grant] = static_abilities.as_mut_slice() else {
        return None;
    };
    let narrowed = |mode: &mut StaticMode| match mode {
        StaticMode::CantBeBlockedExceptBy {
            kind: crate::types::statics::BlockExceptionKind::Quality(allowed),
        } => in_sector(allowed, None),
        _ => false,
    };
    let mut granted = narrowed(&mut grant.mode);
    for modification in &mut grant.modifications {
        if let ContinuousModification::AddStaticMode { mode } = modification {
            granted &= narrowed(mode);
        }
    }
    granted.then_some(evasion)
}

/// "Put a +1/+1 counter on each creature in the sector of your choice" / "Destroy all creatures in
/// the sector of your choice" — CR 702.158d: the sector is chosen as the ability resolves, and the
/// instruction acts on each creature with that designation.
fn to_the_sector_of_your_choice(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(terminated(
        take_until(" in the sector of your choice"),
        tag(" in the sector of your choice"),
    ))
    .parse(lower);
    let (_, instruction) = parsed.ok()?;
    let act = parse_effect_chain(&text[..instruction.len()], kind);
    if act.sub_ability.is_some() {
        return None;
    }
    let branches = crate::types::ability::Sector::ALL
        .into_iter()
        .map(|sector| {
            let mut act = act.clone();
            let (Effect::PutCounterAll { target, .. } | Effect::DestroyAll { target, .. }) =
                &mut *act.effect
            else {
                return None;
            };
            in_sector(target, Some(sector)).then_some(())?;
            act.description = Some(sector.name().to_string());
            Some(act)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(AbilityDefinition::new(
        kind,
        Effect::ChooseOneOf {
            chooser: PlayerFilter::Controller,
            branches,
            kind: Default::default(),
        },
    ))
}

// ---------------------------------------------------------------------------
// Targets changed by whoever reveals the greatest card
// ---------------------------------------------------------------------------

/// "Each player reveals the top card of their library. The player who reveals the card with the
/// greatest mana value may change the target or targets. If two or more cards are tied for
/// greatest, the target or targets remain unchanged. Changing targets this way doesn't trigger
/// abilities of permanents named Psychic Battle." (Psychic Battle) — CR 115.7: the spell or
/// ability whose targets were just chosen. No change of targets is a new choosing of them here,
/// so the last sentence holds by itself.
fn greatest_revealed_card_changes_targets(
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("each player reveals the top card of their library. "),
        tag("the player who reveals the card with the greatest mana value may change the target or targets. "),
        tag("if two or more cards are tied for greatest, the target or targets remain unchanged"),
        opt((
            tag(". changing targets this way doesn't trigger abilities of permanents named "),
            is_not("."),
        )),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut change = step(
        kind,
        Effect::ChangeTargets {
            target: TargetFilter::TriggeringSource,
            subjects: EffectScope::Single,
            scope: RetargetScope::All,
            forced_to: None,
            new_target: None,
            pick: crate::types::ability::RetargetPick::Chosen,
        },
        None,
    );
    change.optional = true;
    Some(step(
        kind,
        Effect::ExileTopCardContest {
            winner_effect: Box::new(change),
            contest: TopCardContest::RevealedOnce,
        },
        None,
    ))
}

// ---------------------------------------------------------------------------
// A spell card played as a face-down creature that remembers its name
// ---------------------------------------------------------------------------

/// "Note the name of target instant or sorcery card in your graveyard and put it onto the
/// battlefield face down. It's a 3/3 creature with "…" and "If this creature would leave the
/// battlefield, exile it instead of putting it anywhere else."" (Magar of the Magic Strings) —
/// CR 708.2a: the effect says what the face-down permanent is. The name noted is that of the
/// card the permanent is, so nothing else has to keep it.
fn noted_spell_card_as_a_creature(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("note the name of "),
        recognize((tag("target "), take_until(" in your graveyard"))),
        (
            tag(" in your graveyard"),
            clause_joint,
            tag("put it onto the battlefield face down. it's a "),
        ),
        (
            nom_primitives::parse_number,
            char('/'),
            nom_primitives::parse_number,
        ),
        tag(" creature with "),
        recognize(delimited(char('"'), is_not("\""), char('"'))),
        alt((tag(" and "), tag(". "))),
        (
            tag("\"if "),
            alt((tag("~"), tag("this creature"))),
            tag(" would leave the battlefield, exile it instead of putting it anywhere else"),
            opt(char('.')),
            char('"'),
        ),
    ))
    .parse(lower);
    let (_, (head, card, joint, (power, _, toughness), with, ability, ..)) = parsed.ok()?;
    let _ = (joint, with);
    let card = &text[head.len()..head.len() + card.len()];
    let start = lower.find(ability)?;
    let ability = &text[start..start + ability.len()];
    let mut put = parse_effect_chain(
        &format!(
            "return {card} from your graveyard to the battlefield. It gains {ability}. If it would leave the battlefield, exile it instead of putting it anywhere else."
        ),
        kind,
    );
    let Effect::ChangeZone {
        face_down_profile, ..
    } = &mut *put.effect
    else {
        return None;
    };
    *face_down_profile = Some(FaceDownProfile {
        power: i32::try_from(power).ok(),
        toughness: i32::try_from(toughness).ok(),
        ..FaceDownProfile::vanilla_2_2()
    });
    Some(put)
}

/// "You may create a copy of the card with the noted name. You may cast the copy without paying
/// its mana cost" — CR 707.12: the ability belongs to the permanent that card became.
fn cast_a_copy_of_the_noted_card(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        opt(tag("you may ")),
        tag("create a copy of the card with the noted name. "),
        tag("you may cast the copy without paying its mana cost"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut cast = step(
        kind,
        Effect::CastCopyOfCard {
            target: TargetFilter::SelfRef,
            cost: ManaCost::zero(),
            count: None,
            constraint: None,
            obligation: Default::default(),
        },
        None,
    );
    cast.optional = true;
    Some(cast)
}

// ---------------------------------------------------------------------------
// A countdown that ends the game for the player with the most life
// ---------------------------------------------------------------------------

/// "<Remove a counter>. If there are no <kind> counters on ~, the player with the highest life
/// total wins the game. If two or more players are tied for highest life total, the game is a
/// draw." (Celestial Convergence) — CR 104.2b + CR 104.4c: which ending applies is read once
/// the counter is gone.
fn highest_life_wins(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        take_until(". if there are no "),
        delimited(
            tag(". if there are no "),
            take_until(" counters on ~, "),
            tag(" counters on ~, "),
        ),
        tag("the player with the highest life total wins the game. "),
        tag("if two or more players are tied for highest life total, the game is a draw"),
    ))
    .parse(lower);
    let (_, (first, counter, ..)) = parsed.ok()?;
    let mut block = parse_effect_chain(&text[..first.len()], kind);
    if block.sub_ability.is_some() {
        return None;
    }
    let life = |player| QuantityRef::LifeTotal { player };
    let leaders = || PlayerFilter::PlayerAttribute {
        relation: crate::types::ability::PlayerRelation::All,
        attr: Box::new(life(PlayerScope::ScopedPlayer)),
        comparator: Comparator::GE,
        value: Box::new(QuantityExpr::Ref {
            qty: life(PlayerScope::AllPlayers {
                aggregate: AggregateFunction::Max,
                exclude: None,
            }),
        }),
    };
    let check = |qty, comparator, value| AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref { qty },
        comparator,
        rhs: QuantityExpr::Fixed { value },
    };
    let ending = |comparator| {
        Some(AbilityCondition::And {
            conditions: vec![
                check(
                    QuantityRef::CountersOn {
                        scope: ObjectScope::Source,
                        counter_type: Some(crate::types::counter::parse_counter_type(counter)),
                    },
                    Comparator::EQ,
                    0,
                ),
                check(
                    QuantityRef::PlayerCount { filter: leaders() },
                    comparator,
                    1,
                ),
            ],
        })
    };
    let mut draw = step(kind, Effect::GameIsDraw, None);
    draw.condition = ending(Comparator::GT);
    let mut win = step(
        kind,
        Effect::WinTheGame {
            target: Some(TargetFilter::Controller),
        },
        Some(draw),
    );
    win.condition = ending(Comparator::EQ);
    win.player_scope = Some(leaders());
    block.sub_ability = Some(Box::new(win));
    Some(block)
}

// ---------------------------------------------------------------------------
// One sweep over the battlefield and the graveyards
// ---------------------------------------------------------------------------

/// "Exile ~, all <permanents> with <quality>, and all <cards> in graveyards with <the same
/// quality>" (Sphere of Annihilation) — CR 608.2f: one move, so the source and everything it
/// measures leave together.
fn swept_with_its_source(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        recognize((tag("exile ~"), clause_joint, tag("all "))),
        take_until(" with "),
        alt((take_until(", and all "), take_until(". all "))),
        alt((tag(", and all "), tag(". all "))),
        take_until(" cards in graveyards"),
        tag(" cards in graveyards"),
        rest,
    ))
    .parse(lower);
    let (_, (head, permanents, quality, _, cards, _, same_quality)) = parsed.ok()?;
    if quality != same_quality {
        return None;
    }
    let types = |phrase: &str| parse_type_phrase_folding(phrase).0;
    if types(permanents) != types(cards) {
        return None;
    }
    let end = head.len() + permanents.len() + quality.len();
    let (mut swept, tail) = parse_type_phrase_folding(&text[head.len()..end]);
    if !tail.trim().is_empty() {
        return None;
    }
    let TargetFilter::Or { filters } = &mut swept else {
        return None;
    };
    for filter in filters.iter_mut() {
        let TargetFilter::Typed(filter) = filter else {
            return None;
        };
        filter.properties.push(FilterProp::InAnyZone {
            zones: vec![Zone::Battlefield, Zone::Graveyard],
        });
    }
    filters.push(TargetFilter::SelfRef);
    Some(step(kind, move_all(Zone::Exile, swept, None), None))
}

// ---------------------------------------------------------------------------
// Lands of one type made another
// ---------------------------------------------------------------------------

/// "Choose a land type and a basic land type. Each land of the first chosen type becomes the
/// second chosen type until end of turn." (Vision Charm) — CR 305.7. One player makes both
/// choices, so the basic type is asked first and kept by the spell, and the land type is the
/// last answer as the lands are found.
fn lands_of_one_type_become_another(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose a land type and a basic land type"),
        clause_joint,
        tag("each land of the first chosen type becomes the second chosen type until end of turn"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut change = parse_effect_chain("lands you control gain flying until end of turn", kind);
    let Effect::GenericEffect {
        static_abilities, ..
    } = &mut *change.effect
    else {
        return None;
    };
    let [lands] = static_abilities.as_mut_slice() else {
        return None;
    };
    lands.affected = Some(TargetFilter::Typed(
        TypedFilter::new(TypeFilter::Land).properties(vec![FilterProp::IsChosenLandType]),
    ));
    lands.modifications = vec![ContinuousModification::SetChosenBasicLandType];
    lands.description = None;
    let choose = |choice_type, persist, next| {
        step(
            kind,
            Effect::Choose {
                choice_type,
                persist,
                selection: Default::default(),
                chooser: ControllerRef::You,
            },
            Some(next),
        )
    };
    let land_type = choose(ChoiceType::LandType, false, change);
    Some(choose(ChoiceType::BasicLandType, true, land_type))
}

// ---------------------------------------------------------------------------
// One creature type written in place of another
// ---------------------------------------------------------------------------

/// "Change the text of <target> by replacing all instances of one creature type with another.
/// The new creature type can't be Wall." (Artificial Evolution) — CR 612.2 + CR 608.2d: the
/// type replaced is named first and kept by the spell; the new one is any other but Wall.
fn one_creature_type_for_another(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("change the text of "),
        take_until(" by replacing all instances of one creature type with another"),
        tag(" by replacing all instances of one creature type with another"),
        clause_joint,
        tag("the new creature type can't be wall"),
    ))
    .parse(lower);
    let (_, (head, changed, ..)) = parsed.ok()?;
    let (target, unread) = parse_target(&text[head.len()..head.len() + changed.len()]);
    if !unread.trim().is_empty() {
        return None;
    }
    let apply = Effect::GenericEffect {
        static_abilities: vec![crate::types::ability::StaticDefinition::continuous()
            .affected(TargetFilter::ParentTarget)
            .modifications(vec![ContinuousModification::SubstituteTextWord {
                substitution: crate::types::ability::TextSubstitutionSpec::ChosenCreatureTypes,
            }])
            .description(text.to_string())],
        duration: Some(crate::types::ability::Duration::Permanent),
        target: Some(target),
        end_cost: None,
    };
    let mut apply = step(kind, apply, None);
    apply.duration = Some(crate::types::ability::Duration::Permanent);
    let choose = |choice_type, persist, next| {
        step(
            kind,
            Effect::Choose {
                choice_type,
                persist,
                selection: Default::default(),
                chooser: ControllerRef::You,
            },
            Some(next),
        )
    };
    let with = ChoiceType::UnnotedCreatureType {
        among: CreatureTypeSource::NonWall,
    };
    let replaced = ChoiceType::CreatureType { options: vec![] };
    Some(choose(replaced, true, choose(with, false, apply)))
}

/// "You choose how each player votes this turn. <rest>" (Illusion of Choice) — CR 701.38.
fn votes_chosen_for_everyone(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("you choose how each player votes this turn"),
        opt(preceded(tag(". "), rest)),
    ))
    .parse(lower);
    let (_, (_, after)) = parsed.ok()?;
    let after =
        after.map(|after: &str| parse_effect_chain(&text[text.len() - after.len()..], kind));
    Some(step(
        kind,
        Effect::AddRestriction {
            restriction: crate::types::ability::GameRestriction::VotesChosenBy {
                // Filled in as the effect resolves.
                source: crate::types::identifiers::ObjectId(0),
                expiry: crate::types::ability::RestrictionExpiry::EndOfTurn,
                chooser: None,
            },
        },
        after,
    ))
}

/// "Have the value of X become 5." (Glava, Five-Advents Mage) — CR 107.3: the X of the spell
/// or ability that triggered this one.
fn announced_x_becomes(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, u32> = all_consuming(preceded(
        (opt(tag("you may ")), tag("have the value of x become ")),
        nom_primitives::parse_number,
    ))
    .parse(lower);
    let modification = crate::types::ability::XModification::SetTo {
        value: parsed.ok()?.1,
    };
    let mut block = step(kind, Effect::ModifyAnnouncedX { modification }, None);
    block.optional = nom_primitives::scan_contains(lower, "you may");
    Some(block)
}

/// "Gain control of that permanent for as long as that Aura is attached to it." (Eriette, the
/// Beguiler) — CR 611.2b: the two objects of the attachment event, fixed as the effect begins.
fn control_while_attached(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("gain control of that "),
        alt((tag("permanent"), tag("creature"))),
        tag(" for as long as that "),
        alt((tag("aura"), tag("equipment"))),
        tag(" is attached to it"),
    ))
    .parse(lower);
    parsed.ok()?;
    let attached = TargetFilter::And {
        filters: vec![
            TargetFilter::TriggeringSource,
            TargetFilter::Typed(TypedFilter::permanent().properties(vec![
                FilterProp::AttachedTo {
                    to: crate::types::ability::AttachmentReferent::Host {
                        filter: Box::new(TargetFilter::EventTarget),
                    },
                },
            ])),
        ],
    };
    let mut control = step(
        kind,
        Effect::GainControl {
            target: TargetFilter::EventTarget,
        },
        None,
    );
    control.duration = Some(crate::types::ability::Duration::ForAsLongAs {
        condition: crate::types::ability::StaticCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::ObjectCount { filter: attached },
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 1 },
        },
    });
    Some(control)
}

// ---------------------------------------------------------------------------
// Every tapped permanent untapped and every untapped one tapped, at once
// ---------------------------------------------------------------------------

/// "Simultaneously untap all tapped creatures and tap all untapped creatures." (Breaking
/// Wave); "that player simultaneously untaps each tapped artifact, creature, and land they
/// control and taps each untapped artifact, creature, and land they control" (Sands of
/// Time) — CR 608.2c: one instruction, so no permanent is moved twice. The splitter may have
/// cut the joint between the two halves.
fn tapped_states_swapped(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    fn halves(input: &str) -> OracleResult<'_, (Option<&str>, &str, &str, &str)> {
        let (input, subject) = opt(tag("that player ")).parse(input)?;
        let (input, _) = tag("simultaneously ").parse(input)?;
        let (input, quantifier) = alt((
            value("untap all ", tag("untap all tapped ")),
            value("untaps each ", tag("untaps each tapped ")),
        ))
        .parse(input)?;
        let (input, up) = alt((
            terminated(
                take_until(" and tap all untapped "),
                tag(" and tap all untapped "),
            ),
            terminated(
                take_until(". tap all untapped "),
                tag(". tap all untapped "),
            ),
            terminated(
                take_until(" and taps each untapped "),
                tag(" and taps each untapped "),
            ),
            terminated(
                take_until(". taps each untapped "),
                tag(". taps each untapped "),
            ),
        ))
        .parse(input)?;
        let (input, down) = rest(input)?;
        Ok((input, (subject, quantifier, up, down)))
    }
    let (_, (subject, quantifier, up, down)) = halves(lower).ok()?;
    if up != down {
        return None;
    }
    let mut swap = parse_effect_chain(
        &format!("{}{quantifier}{up}", subject.unwrap_or_default()),
        kind,
    );
    let Effect::SetTapState {
        scope,
        state,
        target,
    } = swap.effect.as_mut()
    else {
        return None;
    };
    // CR 608.2c: "they control" is the player the trigger names.
    if subject.is_some() {
        let TargetFilter::Or { filters } = target else {
            return None;
        };
        for filter in filters {
            let TargetFilter::Typed(permanents) = filter else {
                return None;
            };
            permanents.controller = Some(ControllerRef::ScopedPlayer);
        }
    }
    *scope = EffectScope::All;
    *state = TapStateChange::Swap;
    swap.sub_ability.is_none().then_some(swap)
}

// ---------------------------------------------------------------------------
// A spell's one target changed
// ---------------------------------------------------------------------------

/// "If target spell has only one target and that target is a creature, change that spell's
/// target to another creature." (Meddle, Quicksilver Dragon) — CR 608.2c: any spell may be
/// targeted; what it targets is read as the ability resolves. "Change the target of target
/// spell with a single target if that target is you. The new target must be a player. X is
/// twice the mana value of that spell." (Reflecting Mirror) — CR 601.2b: X is announced
/// before the target, so only a spell the announced X pays for may be chosen. "You may change
/// the targets of target instant or sorcery spell" (Goblin Flectomancer) — CR 115.7a: each
/// target goes to another legal one.
fn its_only_target_changes(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    fn change(target: TargetFilter, scope: RetargetScope, new: Option<TargetFilter>) -> Effect {
        Effect::ChangeTargets {
            target,
            subjects: EffectScope::Single,
            scope,
            forced_to: None,
            new_target: new,
            pick: Default::default(),
        }
    }
    fn on_the_stack(properties: Vec<FilterProp>) -> TargetFilter {
        TargetFilter::And {
            filters: vec![
                TargetFilter::StackSpell,
                TargetFilter::Typed(TypedFilter::default().properties(properties)),
            ],
        }
    }
    let creature = || TargetFilter::Typed(TypedFilter::creature());
    let single = || FilterProp::ChosenTargetCount {
        comparator: Comparator::EQ,
        count: 1,
    };
    let only_target: OracleResult<'_, TargetFilter> = all_consuming(delimited(
        tag("if target spell has only one target and that target is "),
        alt((
            value(creature(), tag("a creature")),
            value(TargetFilter::SelfRef, alt((tag("~"), tag("this creature")))),
        )),
        tag(", change that spell's target to another creature"),
    ))
    .parse(lower);
    if let Ok((_, old)) = only_target {
        let mut def = step(
            kind,
            change(
                TargetFilter::StackSpell,
                RetargetScope::Single,
                Some(creature()),
            ),
            None,
        );
        def.condition = Some(AbilityCondition::TargetMatchesFilter {
            filter: TargetFilter::Typed(TypedFilter::default().properties(vec![
                FilterProp::TargetsOnly {
                    filter: Box::new(old),
                },
                single(),
            ])),
            use_lki: false,
            subject_slot: None,
            subject: ObjectScope::Target,
        });
        return Some(def);
    }
    let mirrored: OracleResult<'_, _> = all_consuming((
        tag("change the target of target spell with a single target if that target is you"),
        clause_joint,
        tag("the new target must be a player"),
        clause_joint,
        tag("x is twice the mana value of that spell"),
    ))
    .parse(lower);
    if mirrored.is_ok() {
        return Some(step(
            kind,
            change(
                on_the_stack(vec![
                    single(),
                    FilterProp::TargetsOnly {
                        filter: Box::new(TargetFilter::Controller),
                    },
                    FilterProp::Cmc {
                        comparator: Comparator::EQ,
                        value: QuantityExpr::DivideRounded {
                            inner: Box::new(QuantityExpr::Ref {
                                qty: QuantityRef::Variable {
                                    name: "X".to_string(),
                                },
                            }),
                            divisor: 2,
                            rounding: RoundingMode::Up,
                        },
                    },
                    // An odd X is twice no mana value: both roundings agree only on an even one.
                    FilterProp::Cmc {
                        comparator: Comparator::EQ,
                        value: QuantityExpr::DivideRounded {
                            inner: Box::new(QuantityExpr::Ref {
                                qty: QuantityRef::Variable {
                                    name: "X".to_string(),
                                },
                            }),
                            divisor: 2,
                            rounding: RoundingMode::Down,
                        },
                    },
                ]),
                RetargetScope::Single,
                Some(TargetFilter::Player),
            ),
            None,
        ));
    }
    let (_, (may, _)) = all_consuming((
        opt(tag("you may ")),
        tag::<_, _, OracleError<'_>>("change the targets of target instant or sorcery spell"),
    ))
    .parse(lower)
    .ok()?;
    let (target, _) = parse_target("target instant or sorcery spell");
    let mut def = step(kind, change(target, RetargetScope::All, None), None);
    def.optional = may.is_some();
    Some(def)
}

// ---------------------------------------------------------------------------
// An enchanted creature that deals its damage outside combat
// ---------------------------------------------------------------------------

/// "You may have it deal damage equal to its power to target creature. If you do, the first
/// creature assigns no combat damage this turn." (Laccolith Rig); "its controller may have it
/// deal damage equal to its power plus 2 to another target creature. If that player does, the
/// attacking creature assigns no combat damage this turn." (Farrel's Mantle) — the
/// creature whose blocking or attack triggered the Aura is the source of the damage, and it
/// is the one that assigns no combat damage (CR 510.1a).
fn enchanted_creature_strikes_outside_combat(
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (_, (its_controller, bonus, another)) = all_consuming((
        alt((
            value(false, tag("you may have it deal damage equal to its power")),
            value(
                true,
                tag("its controller may have it deal damage equal to its power"),
            ),
        )),
        opt(preceded(
            tag::<_, _, OracleError<'_>>(" plus "),
            nom_primitives::parse_number,
        )),
        delimited(
            tag(" to "),
            alt((
                value(false, tag("target creature")),
                value(true, tag("another target creature")),
            )),
            (
                clause_joint,
                alt((tag("if you do, "), tag("if that player does, "))),
                alt((tag("the first creature"), tag("the attacking creature"))),
                tag(" assigns no combat damage this turn"),
            ),
        ),
    ))
    .parse(lower)
    .ok()?;
    // CR 509.3c: a "becomes blocked" firing names the blocker as its source and the blocked
    // creature as its object; an "isn't blocked" firing names the attacker alone.
    let (scope, creature, source) = if its_controller {
        (
            ObjectScope::EventSource,
            TargetFilter::TriggeringSource,
            DamageSource::TriggeringSource,
        )
    } else {
        (
            ObjectScope::EventTarget,
            TargetFilter::EventTarget,
            DamageSource::BlockedAttacker,
        )
    };
    let power = QuantityExpr::Ref {
        qty: QuantityRef::Power {
            scope,
            target_slot: Default::default(),
        },
    };
    let amount = match bonus {
        Some(more) => QuantityExpr::Offset {
            inner: Box::new(power),
            offset: i32::try_from(more).ok()?,
        },
        None => power,
    };
    let mut recipient = TypedFilter::creature();
    if another {
        recipient.properties.push(FilterProp::DistinctFrom {
            reference: Box::new(TargetFilter::AttachedTo),
        });
    }
    let mut idle = step(
        kind,
        Effect::GenericEffect {
            static_abilities: vec![StaticDefinition::new(StaticMode::AssignNoCombatDamage)
                .affected(creature.clone())
                .modifications(vec![ContinuousModification::AssignNoCombatDamage])],
            duration: Some(Duration::UntilEndOfTurn),
            // CR 608.2k: the attacker of the event, not the creature the damage targets.
            target: its_controller.then_some(creature),
            end_cost: None,
        },
        None,
    );
    idle.duration = Some(Duration::UntilEndOfTurn);
    idle.condition = Some(AbilityCondition::EffectOutcome {
        signal: EffectOutcomeSignal::OptionalEffectPerformed,
    });
    let mut strike = step(
        kind,
        Effect::DealDamage {
            amount,
            target: TargetFilter::Typed(recipient),
            damage_source: Some(source),
            excess: None,
        },
        Some(idle),
    );
    strike.optional = true;
    if its_controller {
        strike.optional_player = Some(TargetFilter::TriggeringSourceController);
    }
    Some(strike)
}

// ---------------------------------------------------------------------------
// A penalty at a later step, unless it is paid off before that step
// ---------------------------------------------------------------------------

/// "That player loses 2 life at the beginning of their next draw step unless they pay {2}
/// before that step." (Glass Asp, Nafs Asp); "The player gets another poison counter at the
/// beginning of their next upkeep unless they pay {2} before that step." (Sabertooth Cobra);
/// "It deals an additional 3 damage to that player or planeswalker at the beginning of your
/// next upkeep step unless that player or that planeswalker's controller pays {U} before that
/// step." (Quenchable Fire) — CR 116.2c: the payment is a special action open from now until
/// the step begins, and it stops the delayed trigger from triggering.
fn later_unless_paid_before(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    enum Penalty {
        Life(u32),
        Poison,
        Damage(u32),
    }
    fn parts(input: &str) -> OracleResult<'_, (Penalty, Phase, ManaCost)> {
        let (input, penalty) = alt((
            map(
                delimited(
                    tag("that player loses "),
                    nom_primitives::parse_number,
                    tag(" life"),
                ),
                Penalty::Life,
            ),
            map(
                (
                    alt((tag("the player"), tag("that player"))),
                    tag(" gets another poison counter"),
                ),
                |_| Penalty::Poison,
            ),
            map(
                delimited(
                    (alt((tag("it"), tag("~"))), tag(" deals an additional ")),
                    nom_primitives::parse_number,
                    tag(" damage to that player or planeswalker"),
                ),
                Penalty::Damage,
            ),
        ))
        .parse(input)?;
        let (input, _) = (
            tag(" at the beginning of "),
            alt((tag("their"), tag("your"))),
            tag(" next "),
        )
            .parse(input)?;
        let (input, phase) = alt((
            value(Phase::Draw, tag("draw step")),
            value(Phase::Upkeep, alt((tag("upkeep step"), tag("upkeep")))),
        ))
        .parse(input)?;
        let (input, _) = tag(" unless ").parse(input)?;
        let (input, _) = alt((
            tag("they pay "),
            tag("that player or that planeswalker's controller pays "),
        ))
        .parse(input)?;
        // The block is read in lowercase, and mana symbols are printed in capitals.
        let (input, symbols) =
            recognize(many1(delimited(char('{'), is_not("{}"), char('}')))).parse(input)?;
        let printed = symbols.to_uppercase();
        let (_, cost) = all_consuming(nom_primitives::parse_mana_cost)
            .parse(printed.as_str())
            .map_err(|_| oracle_err(input))?;
        let (input, _) = (tag(" before that "), opt(tag("draw ")), tag("step")).parse(input)?;
        Ok((input, (penalty, phase, cost)))
    }
    let (_, (penalty, phase, cost)) = all_consuming(parts).parse(lower).ok()?;
    let fixed = |amount: u32| QuantityExpr::Fixed {
        value: amount as i32,
    };
    let (effect, player, payer) = match penalty {
        Penalty::Life(amount) => (
            Effect::LoseLife {
                amount: fixed(amount),
                target: Some(TargetFilter::TriggeringPlayer),
            },
            TargetFilter::TriggeringPlayer,
            TargetFilter::TriggeringPlayer,
        ),
        Penalty::Poison => (
            Effect::GivePlayerCounter {
                counter_kind: PlayerCounterKind::Poison,
                count: fixed(1),
                target: TargetFilter::TriggeringPlayer,
            },
            TargetFilter::TriggeringPlayer,
            TargetFilter::TriggeringPlayer,
        ),
        Penalty::Damage(amount) => (
            Effect::DealDamage {
                amount: fixed(amount),
                target: TargetFilter::ParentTarget,
                damage_source: None,
                excess: None,
            },
            TargetFilter::Controller,
            TargetFilter::ParentTargetController,
        ),
    };
    Some(step(
        kind,
        Effect::create_delayed_trigger(
            DelayedTriggerCondition::AtNextPhaseOf {
                phase,
                player,
                unless_paid_before: Some(BeforehandPayment { cost, payer }),
            },
            AbilityDefinition::new(kind, effect),
            None,
        ),
        None,
    ))
}

// ---------------------------------------------------------------------------
// One spell paid with any mana
// ---------------------------------------------------------------------------

/// "For one spell this turn, you may spend mana as though it were mana of any type to pay that
/// spell's mana cost." (North Star) — CR 609.4b.
fn one_spell_paid_with_any_mana(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    says_in_turn(
        lower,
        &[
            "for one spell this turn",
            "you may spend mana as though it were mana of any type to pay that spell's mana cost",
        ],
    )
    .then(|| {
        step(
            kind,
            Effect::GrantNextSpellAbility {
                modifier: crate::types::game_state_kinds::NextSpellModifier::SpendManaAsAnyType,
                player: PlayerScope::Controller,
                spell_filter: None,
            },
            None,
        )
    })
}

/// "Target player discards a card unless they put a card from their hand on top of their library.
/// If that player discards a card this way, ~ deals 1 damage to each creature and each player."
/// (Tainted Specter) — CR 118.12a. An empty hand discards nothing, so the damage asks for the
/// discarded card rather than whether the discard was carried out.
fn a_card_back_or_everyone_hurt(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(nom::sequence::separated_pair(
        recognize((
            tag("target player discards a card unless they put a card from their hand "),
            tag("on top of their library"),
        )),
        (
            clause_joint,
            tag("if that player discards a card this way, "),
        ),
        recognize((
            itself,
            tag(" deals 1 damage to each creature and each player"),
        )),
    ))
    .parse(lower);
    let (_, (discard, damage)) = parsed.ok()?;
    let mut damage = parse_effect_chain(damage, kind);
    damage.condition = Some(AbilityCondition::DiscardedCardMatchesFilter {
        filter: TargetFilter::Typed(TypedFilter::card()),
    });
    let mut definition = parse_effect_chain(discard, kind);
    definition.sub_ability = Some(Box::new(damage));
    Some(definition)
}

/// "Choose a permanent you control. Prevent all combat damage target creature would deal this turn
/// if it shares a color with that permanent." (Guard Dogs) — the permanent is chosen only to be
/// compared (CR 608.2d), so the shield comes when you control one that shares a color.
fn shielded_by_a_shared_color(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(nom::sequence::delimited(
        (tag("choose a permanent you control"), clause_joint),
        tag("prevent all combat damage target creature would deal this turn"),
        tag(" if it shares a color with that permanent"),
    ))
    .parse(lower);
    let (_, shield) = parsed.ok()?;
    let mut definition = parse_effect_chain(shield, kind);
    definition.condition = Some(AbilityCondition::TargetMatchesFilter {
        filter: TargetFilter::Typed(TypedFilter::default().properties(vec![
            FilterProp::SharesQuality {
                quality: SharedQuality::Color,
                reference: Some(Box::new(TargetFilter::Typed(
                    TypedFilter::permanent().controller(ControllerRef::You),
                ))),
                relation: Default::default(),
            },
        ])),
        use_lki: false,
        subject_slot: None,
        subject: ObjectScope::Target,
    });
    Some(definition)
}

/// "Prevent all combat damage target creature would deal this turn. If this spell was kicked,
/// prevent all combat damage another target creature would deal this turn." (Falling Timber) — CR
/// 702.33g: the second target exists only if the spell was kicked.
fn one_or_two_creatures_held_back(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    says_in_turn(
        lower,
        &[
            "prevent all combat damage target creature would deal this turn",
            "if this spell was kicked",
            "prevent all combat damage another target creature would deal this turn",
        ],
    )
    .then(|| {
        let harmless = ReplacementDefinition::new(ReplacementEvent::DamageDone)
            .damage_source_filter(TargetFilter::SelfRef)
            .combat_scope(CombatDamageScope::CombatOnly)
            .prevention_shield(PreventionAmount::All);
        let creatures = step(
            kind,
            Effect::TargetOnly {
                target: TargetFilter::Typed(TypedFilter::creature()),
            },
            Some(step(
                kind,
                Effect::GenericEffect {
                    static_abilities: vec![StaticDefinition::continuous()
                        .affected(TargetFilter::ParentTarget)
                        .modifications(vec![ContinuousModification::GrantReplacement {
                            replacement: Box::new(harmless),
                        }])],
                    duration: Some(Duration::UntilEndOfTurn),
                    target: None,
                    end_cost: None,
                },
                None,
            )),
        )
        .multi_target(MultiTargetSpec::exact(QuantityExpr::Sum {
            exprs: vec![
                QuantityExpr::Fixed { value: 1 },
                QuantityExpr::Ref {
                    qty: QuantityRef::KickerCount,
                },
            ],
        }));
        step(kind, Effect::NoOp, Some(creatures))
    })
}

/// "Until that player's next turn, that player plays with that card revealed in their hand and
/// can't play it." (Firestorm Phoenix)
fn held_revealed_in_hand(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        opt(tag("until that player's next turn, ")),
        tag("that player plays with that card revealed in their hand"),
        clause_joint,
        tag("can't play it"),
    ))
    .parse(lower);
    parsed.ok()?;
    Some(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::HeldRevealedUntilOwnersNextTurn,
        },
        None,
    ))
}

/// "Target attacking creature gets +2/+0 until end of turn. When that creature leaves the
/// battlefield this turn, sacrifice ~. If the creature deals damage to a creature this turn, the
/// creature dealt damage can't be regenerated this turn. If a creature dealt damage by the
/// targeted creature would die this turn, exile that creature instead." (Runesword) — CR 701.15,
/// CR 614.1a.
fn a_sword_whose_victims_are_exiled(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming(terminated(
        recognize((
            tag("target attacking creature gets +2/+0 until end of turn"),
            clause_joint,
            tag("when that creature leaves the battlefield this turn, sacrifice "),
            itself,
        )),
        (
            clause_joint,
            tag("if the creature deals damage to a creature this turn, "),
            tag("the creature dealt damage can't be regenerated this turn"),
            clause_joint,
            tag("if a creature dealt damage by the targeted creature would die this turn, "),
            tag("exile that creature instead"),
        ),
    ))
    .parse(lower);
    let (_, pump) = parsed.ok()?;
    let mut definition = parse_effect_chain(pump, kind);
    let no_regeneration = Effect::GenericEffect {
        static_abilities: vec![StaticDefinition::continuous()
            .affected(TargetFilter::ParentTarget)
            .modifications(vec![ContinuousModification::GrantStaticAbility {
                definition: Box::new(
                    StaticDefinition::new(StaticMode::ItsVictimsCantRegenerate)
                        .affected(TargetFilter::SelfRef),
                ),
            }])],
        duration: Some(Duration::UntilEndOfTurn),
        target: None,
        end_cost: None,
    };
    let exile = Effect::AddTargetReplacement {
        replacement: Box::new(
            ReplacementDefinition::new(ReplacementEvent::Moved)
                .valid_card(TargetFilter::Typed(TypedFilter::creature().properties(
                    vec![FilterProp::InZone {
                        zone: Zone::Battlefield,
                    }],
                )))
                .destination_zone(Zone::Graveyard)
                .condition(ReplacementCondition::DealtDamageThisTurnBySource {
                    source: TargetFilter::ParentTarget,
                })
                .expiry(RestrictionExpiry::EndOfTurn)
                .execute(AbilityDefinition::new(
                    AbilityKind::Spell,
                    move_to(Zone::Exile, TargetFilter::SelfRef, None),
                )),
        ),
        target: TargetFilter::None,
    };
    let mut tail = &mut definition;
    while tail.sub_ability.is_some() {
        tail = tail.sub_ability.as_deref_mut()?;
    }
    tail.sub_ability = Some(Box::new(step(
        kind,
        no_regeneration,
        Some(step(kind, exile, None)),
    )));
    Some(definition)
}

/// "Destroy two target nonblack creatures unless either one is a color the other isn't. They
/// can't be regenerated." (Dead Ringers)
fn destroy_a_matching_pair(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    says_in_turn(
        lower,
        &[
            "destroy two target nonblack creatures unless either one is a color the other isn't",
            "they can't be regenerated",
        ],
    )
    .then(|| {
        step(
            kind,
            Effect::TargetOnly {
                target: TargetFilter::Typed(TypedFilter::creature().properties(vec![
                    FilterProp::NotColor {
                        color: crate::types::mana::ManaColor::Black,
                    },
                ])),
            },
            Some(step(
                kind,
                Effect::RuntimeHandled {
                    handler: RuntimeHandler::DestroyPairOfSameColors,
                },
                None,
            )),
        )
        .multi_target(MultiTargetSpec::exact(QuantityExpr::Fixed { value: 2 }))
    })
}

// ---------------------------------------------------------------------------
// What the players' tapped creatures spare
// ---------------------------------------------------------------------------

/// "Each player may tap any number of untapped white creatures they control. For each creature
/// tapped this way, that player chooses up to two Plains. Then destroy all Plains that weren't
/// chosen this way by any player." (Raiding Party) — CR 101.4.
fn spared_by_tapping(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    says_in_turn(
        lower,
        &[
            "each player may tap any number of untapped white creatures they control",
            "for each creature tapped this way",
            "that player chooses up to two plains",
            "destroy all plains that weren't chosen this way by any player",
        ],
    )
    .then(|| {
        step(
            kind,
            Effect::RuntimeHandled {
                handler: RuntimeHandler::SpareByTapping {
                    tap: TargetFilter::Typed(
                        TypedFilter::creature()
                            .controller(ControllerRef::You)
                            .properties(vec![
                                FilterProp::Untapped,
                                FilterProp::HasColor {
                                    color: crate::types::mana::ManaColor::White,
                                },
                            ]),
                    ),
                    spare: TargetFilter::Typed(TypedFilter {
                        type_filters: vec![TypeFilter::Subtype("Plains".to_string())],
                        ..TypedFilter::default()
                    }),
                    each: 2,
                    asked: Vec::new(),
                    to_tap: Vec::new(),
                    tapped: None,
                    spared: Vec::new(),
                },
            },
            None,
        )
    })
}

// ---------------------------------------------------------------------------
// A life for each creature a Wall had held back
// ---------------------------------------------------------------------------

/// "Destroy all creatures that were blocked by target Wall this turn. They can't be regenerated.
/// For each creature that died this way, put a creature card from the graveyard of the player who
/// controlled that creature the last time it became blocked by that Wall onto the battlefield
/// under its owner's control." (Glyph of Reincarnation) — CR 508.1a + CR 506.4: an attacking
/// creature is controlled by the active player for as long as it attacks, so that player is the
/// active player of the turn, and every card comes out of the one graveyard.
fn reborn_for_the_blocked(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    if !says_in_turn(
        lower,
        &[
            "destroy all creatures that were blocked by target wall this turn",
            "they can't be regenerated",
            "for each creature that died this way",
            "put a creature card from the graveyard of the player who controlled that creature the last time it became blocked by that wall onto the battlefield under its owner's control",
        ],
    ) {
        return None;
    }
    let (wall, rest) = parse_target("target wall");
    if !rest.trim().is_empty() {
        return None;
    }
    let mut reborn = parse_effect_chain(
        "return target creature card from a graveyard to the battlefield under its owner's control",
        kind,
    );
    if reborn.sub_ability.is_some() {
        return None;
    }
    let Effect::ChangeZone { target, .. } = reborn.effect.as_mut() else {
        return None;
    };
    *target = TargetFilter::Typed(TypedFilter::creature().properties(vec![
        FilterProp::InZone {
            zone: Zone::Graveyard,
        },
        FilterProp::Owned {
            controller: ControllerRef::ActivePlayer,
        },
    ]));
    reborn.multi_target = Some(MultiTargetSpec::exact(QuantityExpr::Ref {
        qty: QuantityRef::FilteredTrackedSetSize {
            filter: Box::new(TargetFilter::Typed(TypedFilter::creature())),
            caused_by: Some(ThisWayCause::Destroyed),
            destination: Some(Zone::Graveyard),
        },
    }));
    reborn.target_choice_timing = TargetChoiceTiming::Resolution;
    reborn.sub_link = SubAbilityLink::SequentialSibling;
    let destroy = Effect::DestroyAll {
        target: TargetFilter::Typed(TypedFilter::creature().properties(vec![
            FilterProp::CombatRelation {
                relation: CombatRelation::BlockPairing {
                    direction: BlockPairDirection::SubjectIsBlocker,
                    scope: Some(crate::types::ability::CombatHistoryScope::ThisTurn),
                },
                subject: CombatRelationSubject::ParentTarget,
            },
        ])),
        cant_regenerate: true,
    };
    Some(step(
        kind,
        Effect::TargetOnly { target: wall },
        Some(step(kind, destroy, Some(reborn))),
    ))
}

// ---------------------------------------------------------------------------
// The mana of a hybrid symbol
// ---------------------------------------------------------------------------

/// "Choose a hybrid symbol on a permanent you control. Add one mana of each of its colors."
/// (Southport Keep) — CR 107.4e + CR 605.1a: a mana ability whose choice is which pair it adds.
fn mana_of_a_hybrid_symbol(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, whose) = all_consuming(delimited(
        tag::<_, _, OracleError<'_>>("choose a hybrid symbol on a "),
        take_until(". add one mana"),
        tag(". add one mana of each of its colors"),
    ))
    .parse(lower)
    .ok()?;
    let (filter, rest) = parse_type_phrase_folding(whose);
    if !rest.trim().is_empty() || matches!(filter, TargetFilter::Any) {
        return None;
    }
    Some(step(
        kind,
        Effect::Mana {
            produced: ManaProduction::ChoiceAmongHybridSymbols { filter },
            restrictions: vec![],
            grants: vec![],
            expiry: None,
            target: None,
        },
        None,
    ))
}

// ---------------------------------------------------------------------------
// Two players who arrange the top of each other's library
// ---------------------------------------------------------------------------

/// "Look at the top three cards of target opponent's library, then put them back in any
/// order. That player looks at the top three cards of your library, then puts them back in
/// any order." (Tahngarth's Glare)
fn each_arranges_the_others_library(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, (mine, theirs)) = all_consuming((
        delimited(
            tag::<_, _, OracleError<'_>>("look at the top "),
            nom_primitives::parse_number,
            (
                tag(" cards of target opponent's library"),
                alt((tag(", then "), tag(". then "), tag(". "))),
                tag("put them back in any order"),
                clause_joint,
            ),
        ),
        delimited(
            tag("that player looks at the top "),
            nom_primitives::parse_number,
            (
                tag(" cards of your library"),
                alt((tag(", then "), tag(". then "), tag(". "))),
                alt((tag("puts them"), tag("put them"))),
                tag(" back in any order"),
            ),
        ),
    ))
    .parse(lower)
    .ok()?;
    let arranged = |count: u32, whose: &str| {
        parse_effect_chain(
            &format!(
                "look at the top {count} cards of {whose} library, then put them back in any order"
            ),
            kind,
        )
    };
    let mut first = arranged(mine, "target opponent's");
    let mut second = arranged(theirs, "your");
    if first.sub_ability.is_some() || second.sub_ability.is_some() {
        return None;
    }
    let Effect::Dig { player, .. } = second.effect.as_mut() else {
        return None;
    };
    *player = TargetFilter::OriginalController;
    second.player_scope = Some(PlayerFilter::TargetPlayer);
    second.sub_link = SubAbilityLink::SequentialSibling;
    first.sub_ability = Some(Box::new(second));
    Some(first)
}

// ---------------------------------------------------------------------------
// A creature struck for the Equipment it just lost
// ---------------------------------------------------------------------------

/// "Destroy target Equipment. If that Equipment was attached to a creature, ~ deals 2 damage
/// to that creature." (Unforge) — CR 608.2h: the host is read from the Equipment as it last
/// existed on the battlefield, or from where it still is if it wasn't destroyed.
fn struck_through_its_equipment(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (damage, _) = terminated(
        tag::<_, _, OracleError<'_>>("destroy target equipment"),
        (
            clause_joint,
            tag("if that equipment was attached to a creature, "),
        ),
    )
    .parse(lower)
    .ok()?;
    let (_, amount) = all_consuming(delimited(
        (
            alt((tag::<_, _, OracleError<'_>>("~"), tag("this spell"))),
            tag(" deals "),
        ),
        nom_primitives::parse_number,
        tag(" damage to that creature"),
    ))
    .parse(damage)
    .ok()?;
    let mut destroy = parse_effect_chain(&text[.."destroy target equipment".len()], kind);
    if !matches!(*destroy.effect, Effect::Destroy { .. }) || destroy.sub_ability.is_some() {
        return None;
    }
    let host = TypedFilter::creature().properties(vec![FilterProp::AttachmentMatches {
        filter: Box::new(TargetFilter::ParentTarget),
        reading: AttachmentReading::LastKnown,
    }]);
    destroy.sub_ability = Some(Box::new(step(
        kind,
        Effect::DamageAll {
            amount: QuantityExpr::Fixed {
                value: i32::try_from(amount).ok()?,
            },
            target: TargetFilter::Typed(host),
            player_filter: None,
            damage_source: None,
        },
        None,
    )));
    Some(destroy)
}

// ---------------------------------------------------------------------------
// The attackers' power turns their leader
// ---------------------------------------------------------------------------

/// "Attacking creatures you control gain indestructible until end of turn. If those creatures
/// have total power 8 or greater, convert ~." (Ultra Magnus, Armored Carrier) — CR 608.2c:
/// "those creatures" are the ones the first instruction just affected.
fn converts_with_a_strong_attack(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (then, (gain, least)) = (
        recognize((
            tag::<_, _, OracleError<'_>>("attacking creatures you control gain "),
            take_until(" until end of turn"),
            tag(" until end of turn"),
        )),
        delimited(
            (clause_joint, tag("if those creatures have total power ")),
            nom_primitives::parse_number,
            tag(" or greater, "),
        ),
    )
        .parse(lower)
        .ok()?;
    let mut first = parse_effect_chain(&text[..gain.len()], kind);
    let mut turn = parse_effect_chain(then, kind);
    if first.sub_ability.is_some() || !matches!(*turn.effect, Effect::Transform { .. }) {
        return None;
    }
    turn.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::PropertyAggregate(
                PropertyAggregate::new(
                    AggregateFunction::Sum,
                    ObjectProperty::Power,
                    CardTypeSetSource::Objects {
                        filter: TargetFilter::Typed(
                            TypedFilter::creature()
                                .controller(ControllerRef::You)
                                .properties(vec![FilterProp::Attacking {
                                    defender: None,
                                    scope: Default::default(),
                                }]),
                        ),
                    },
                )
                .ok()?,
            ),
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed {
            value: i32::try_from(least).ok()?,
        },
    });
    turn.sub_link = SubAbilityLink::SequentialSibling;
    first.sub_ability = Some(Box::new(turn));
    Some(first)
}

// ---------------------------------------------------------------------------
// A spell countered for sharing a name
// ---------------------------------------------------------------------------

/// "Counter it if a card with the same name is in a graveyard or a nontoken permanent with
/// the same name is on the battlefield." (Bazaar of Wonders)
fn countered_for_its_name(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("counter it if a card with the same name is in a graveyard"),
        tag(" or a nontoken permanent with the same name is on the battlefield"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut counter = parse_effect_chain("counter it", kind);
    if !matches!(*counter.effect, Effect::Counter { .. }) || counter.sub_ability.is_some() {
        return None;
    }
    let namesake = || FilterProp::SharesQuality {
        quality: SharedQuality::Name,
        reference: Some(Box::new(TargetFilter::TriggeringSource)),
        relation: Default::default(),
    };
    counter.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: TargetFilter::Or {
                    filters: vec![
                        TargetFilter::Typed(TypedFilter::card().properties(vec![
                            FilterProp::InZone {
                                zone: Zone::Graveyard,
                            },
                            namesake(),
                        ])),
                        TargetFilter::Typed(
                            TypedFilter::permanent()
                                .properties(vec![FilterProp::NonToken, namesake()]),
                        ),
                    ],
                },
            },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    });
    Some(counter)
}

// ---------------------------------------------------------------------------
// Something that happens if any player pays for it
// ---------------------------------------------------------------------------

/// "Draw three cards. Then if any player pays {2}, discard three cards." (Rhystic Scrying) —
/// CR 118.12: the "any player may pay …. If a player does, …" instruction in other words.
fn discarded_if_anyone_pays(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (then, (first, cost)) = (
        recognize((
            tag::<_, _, OracleError<'_>>("draw "),
            nom_primitives::parse_number,
            tag(" cards"),
        )),
        delimited(
            (
                alt((tag(". then "), tag(", then "), tag(". "))),
                tag("if any player pays "),
            ),
            recognize(nom_primitives::parse_mana_cost),
            tag(", "),
        ),
    )
        .parse(lower)
        .ok()?;
    let mut draw = parse_effect_chain(first, kind);
    let paid = parse_effect_chain(
        &format!("any player may pay {cost}. if a player does, {then}"),
        kind,
    );
    let Effect::Discard { .. } = *paid.sub_ability.as_ref()?.effect else {
        return None;
    };
    if draw.sub_ability.is_some() || !matches!(*paid.effect, Effect::PayCost { .. }) {
        return None;
    }
    let mut paid = paid;
    paid.sub_link = SubAbilityLink::SequentialSibling;
    draw.sub_ability = Some(Box::new(paid));
    Some(draw)
}

// ---------------------------------------------------------------------------
// Any player may end it, one way or the other
// ---------------------------------------------------------------------------

/// "Any player may sacrifice two lands of their choice or have ~ deal 5 damage to that player.
/// If a player does either, destroy ~." (Worms of the Earth) — CR 101.4: asked in turn order;
/// the player who accepts chooses which, and the sacrifice is open only to one who can make it
/// whole (CR 118.3).
fn sacrifice_or_damage_ends_it(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (end, (count, damage)) = (
        delimited(
            tag::<_, _, OracleError<'_>>("any player may sacrifice "),
            nom_primitives::parse_number,
            (
                tag(" lands of their choice or have "),
                alt((tag("~"), tag("this enchantment"))),
                tag(" deal "),
            ),
        ),
        terminated(
            nom_primitives::parse_number,
            (
                tag(" damage to that player"),
                clause_joint,
                tag("if a player does either, "),
            ),
        ),
    )
        .parse(lower)
        .ok()?;
    let mut finish = parse_effect_chain(&text[lower.len() - end.len()..], kind);
    if !matches!(*finish.effect, Effect::Destroy { .. }) {
        return None;
    }
    finish.condition = Some(AbilityCondition::EffectOutcome {
        signal: EffectOutcomeSignal::OptionalEffectPerformed,
    });
    finish.sub_link = SubAbilityLink::SequentialSibling;
    let mut sacrifice = parse_effect_chain(&format!("sacrifice {count} lands"), kind);
    // CR 701.21a: the player who takes the offer sacrifices lands they control.
    let Effect::Sacrifice {
        target: TargetFilter::Typed(lands),
        ..
    } = sacrifice.effect.as_mut()
    else {
        return None;
    };
    lands.controller = Some(ControllerRef::ScopedPlayer);
    sacrifice.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: TargetFilter::Typed(
                    TypedFilter::new(TypeFilter::Land).controller(ControllerRef::ScopedPlayer),
                ),
            },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed {
            value: i32::try_from(count).ok()?,
        },
    });
    let strike = AbilityDefinition::new(
        kind,
        Effect::DealDamage {
            amount: QuantityExpr::Fixed {
                value: i32::try_from(damage).ok()?,
            },
            target: TargetFilter::ScopedPlayer,
            damage_source: None,
            excess: None,
        },
    );
    let mut offer = step(
        kind,
        Effect::ChooseOneOf {
            chooser: PlayerFilter::ScopedPlayer,
            branches: vec![sacrifice, strike],
            kind: Default::default(),
        },
        Some(finish),
    );
    offer.optional = true;
    offer.optional_for = Some(OpponentMayScope::AnyPlayer);
    Some(offer)
}

// ---------------------------------------------------------------------------
// A creature that grows by the card it exiled
// ---------------------------------------------------------------------------

/// "Exile the top card of your library. If it's a creature card, this creature gets +X/+Y
/// until end of turn, where X is the exiled creature card's power and Y is its toughness."
/// (Bioplasm)
fn grows_by_the_exiled_creature(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, exile) = terminated(
        recognize(tag::<_, _, OracleError<'_>>(
            "exile the top card of your library",
        )),
        (
            clause_joint,
            tag("if it's a creature card, "),
            alt((tag("~"), tag("this creature"))),
            tag(" gets +x/+y until end of turn, where x is the exiled creature card's power and y is its toughness"),
        ),
    )
    .parse(lower)
    .ok()?;
    let mut exile = parse_effect_chain(exile, kind);
    if !matches!(*exile.effect, Effect::ExileTop { .. }) || exile.sub_ability.is_some() {
        return None;
    }
    // The condition as it reads before an instruction of fixed size, whose size is then the
    // card's own (CR 608.2k).
    let mut pump = *parse_effect_chain(
        "exile the top card of your library. if it's a creature card, ~ gets +1/+1 until end of turn",
        kind,
    )
    .sub_ability?;
    pump.condition.as_ref()?;
    let Effect::Pump {
        power, toughness, ..
    } = pump.effect.as_mut()
    else {
        return None;
    };
    let scope = ObjectScope::Demonstrative;
    *power = PtValue::Quantity(QuantityExpr::Ref {
        qty: QuantityRef::Power {
            scope,
            target_slot: Default::default(),
        },
    });
    *toughness = PtValue::Quantity(QuantityExpr::Ref {
        qty: QuantityRef::Toughness { scope },
    });
    pump.duration = Some(Duration::UntilEndOfTurn);
    exile.sub_ability = Some(Box::new(pump));
    Some(exile)
}

// ---------------------------------------------------------------------------
// The next untap step of the player just named
// ---------------------------------------------------------------------------

/// "… target opponent controls …. During that player's next untap step, creatures they
/// control don't untap." (Imaginary Threats) — the sentence Misstep prints as "creatures
/// target player controls don't untap during that player's next untap step" (CR 502.3).
fn their_next_untap_step(text: &str, lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, first) = terminated(
        take_until::<_, _, OracleError<'_>>("during that player's next untap step, "),
        all_consuming(tag(
            "during that player's next untap step, creatures they control don't untap",
        )),
    )
    .parse(lower)
    .ok()?;
    let first = text[..first.len()].trim_end_matches([' ', '.', ',']);
    let reworded = format!(
        "{first}. creatures that player controls don't untap during that player's next untap step"
    );
    let mut def = parse_effect_chain(&reworded, kind);
    // CR 608.2c: both sentences are about the one player the first one targets.
    let group = ChosenGroupId::declared_player(0);
    let held = def.sub_ability.as_mut()?;
    let Effect::GenericEffect {
        static_abilities, ..
    } = held.effect.as_mut()
    else {
        return None;
    };
    for restriction in static_abilities {
        let Some(TargetFilter::Typed(creatures)) = restriction.affected.as_mut() else {
            return None;
        };
        creatures.controller = Some(ControllerRef::DeclaredPlayer { group });
    }
    def.declares_chosen_group = Some(group);
    Some(def)
}

// ---------------------------------------------------------------------------
// Blocks changed after they were declared
// ---------------------------------------------------------------------------

/// "Creatures it was blocking that had become blocked by only that creature this combat
/// become unblocked." (False Orders, Ydwen Efreet); "… that hadn't become blocked by another
/// creature this combat …" (Balduvian Warlord); "[you may have] it block an attacking
/// creature of your choice"; "If each of those creatures could be blocked by all creatures
/// that the other is blocked by, each creature that's blocking exactly one of those attacking
/// creatures stops blocking it and is blocking the other attacking creature." (General
/// Jarkeld) — CR 506.4 + CR 509.1h.
fn blocks_rearranged(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    enum Change {
        Release(TargetFilter),
        Block { optional: bool },
        Trade,
    }
    let handled = |instruction| Effect::RuntimeHandled {
        handler: RuntimeHandler::Reblock(instruction),
    };
    let parsed: OracleResult<'_, Change> = all_consuming(alt((
        map(
            delimited(
                tag("creatures it was blocking that "),
                alt((
                    value(
                        TargetFilter::SelfRef,
                        alt((
                            tag("had become blocked by only ~"),
                            tag("had become blocked by only this creature"),
                        )),
                    ),
                    value(
                        TargetFilter::ParentTarget,
                        alt((
                            tag("had become blocked by only that creature"),
                            tag("hadn't become blocked by another creature"),
                        )),
                    ),
                )),
                tag(" this combat become unblocked"),
            ),
            Change::Release,
        ),
        map(
            terminated(
                alt((
                    value(true, tag("you may have it block")),
                    value(false, tag("it blocks")),
                )),
                tag(" an attacking creature of your choice"),
            ),
            |optional| Change::Block { optional },
        ),
        map(
            (
                tag("if each of those creatures could be blocked by all creatures that the other is blocked by"),
                clause_joint,
                tag("each creature that's blocking exactly one of those attacking creatures stops blocking it and is blocking the other attacking creature"),
            ),
            |_| Change::Trade,
        ),
    )))
    .parse(lower);
    let (_, change) = parsed.ok()?;
    Some(match change {
        Change::Release(blocker) => step(
            kind,
            handled(BlockInstruction::ReleaseBlocked { blocker }),
            None,
        ),
        Change::Trade => step(kind, handled(BlockInstruction::TradeBlockers), None),
        Change::Block { optional } => {
            let block = step(
                kind,
                handled(BlockInstruction::Block {
                    blocker: TargetFilter::ParentTarget,
                    attacker: TargetFilter::TrackedSet {
                        id: TrackedSetId(0),
                    },
                }),
                None,
            );
            let mut choose = step(
                kind,
                Effect::ChooseObjectsIntoTrackedSet {
                    chooser: TargetFilter::Controller,
                    filter: TargetFilter::Typed(TypedFilter::creature().properties(vec![
                        FilterProp::Attacking {
                            defender: None,
                            scope: Default::default(),
                        },
                    ])),
                    min: 1,
                    max: Some(1),
                    cardinality: None,
                    eligibility: Some(ObjectSelectionEligibility::BlockableByTarget),
                    constraint: None,
                },
                Some(block),
            );
            choose.optional = optional;
            choose
        }
    })
}

// ---------------------------------------------------------------------------
// Handed to an opponent at their upkeep
// ---------------------------------------------------------------------------

/// "Choose target opponent. Return this creature to the battlefield under that player's
/// control at the beginning of their next upkeep." (Plague Reaver) — CR 603.7a + CR 110.2a.
fn back_under_the_targets_control(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose target opponent"),
        clause_joint,
        tag("return "),
        alt((tag("~"), tag("this creature"))),
        tag(
            " to the battlefield under that player's control at the beginning of their next upkeep",
        ),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut back = move_to(
        Zone::Battlefield,
        TargetFilter::SelfRef,
        Some(Zone::Graveyard),
    );
    if let Effect::ChangeZone { enters_under, .. } = &mut back {
        // The delayed trigger fires in that player's upkeep: they are its event's player.
        *enters_under = Some(ControllerRef::TriggeringPlayer);
    }
    let mut choose = parse_effect_chain("choose target opponent", kind);
    if choose.sub_ability.is_some() {
        return None;
    }
    choose.sub_ability = Some(Box::new(step(
        kind,
        Effect::create_delayed_trigger(
            DelayedTriggerCondition::AtNextPhaseOf {
                phase: Phase::Upkeep,
                player: TargetFilter::Player,
                unless_paid_before: None,
            },
            AbilityDefinition::new(kind, back),
            None,
        ),
        None,
    )));
    Some(choose)
}

// ---------------------------------------------------------------------------
// A discard that keeps the source and strikes something
// ---------------------------------------------------------------------------

/// "Sacrifice this creature unless you discard a card. When you discard a card this way,
/// destroy target nonland permanent an opponent controls with mana value less than or equal
/// to the mana value of the discarded card." (Argentum Masticore) — CR 118.12a: "[A] unless
/// [B]" is "you may [B]. If you don't, [A]"; CR 603.12: the destruction is its own ability.
fn kept_by_a_discard_that_destroys(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (_, head) = recognize((
        tag::<_, _, OracleError<'_>>("sacrifice "),
        alt((tag("~"), tag("this creature"))),
        tag(" unless you discard a card"),
        clause_joint,
        tag("when you discard a card this way, "),
    ))
    .parse(lower)
    .ok()?;
    let mut offer = parse_effect_chain("you may discard a card. if you don't, sacrifice ~", kind);
    let mut destroy = parse_effect_chain(
        &format!(
            "discard a card. when you discard a card this way, {}",
            &text[head.len()..]
        ),
        kind,
    )
    .sub_ability?;
    // The reflexive ability hangs from the discard itself, before the other outcome.
    let sacrifice = offer.sub_ability.take()?;
    if sacrifice.sub_ability.is_some()
        || destroy.sub_ability.is_some()
        || !matches!(*destroy.effect, Effect::Destroy { .. })
    {
        return None;
    }
    destroy.sub_link = SubAbilityLink::SequentialSibling;
    destroy.sub_ability = Some(sacrifice);
    offer.sub_ability = Some(destroy);
    Some(offer)
}

// ---------------------------------------------------------------------------
// Phasing both ways at once
// ---------------------------------------------------------------------------

/// "Simultaneously, all phased-out creatures phase in and all creatures with phasing phase
/// out." (Time and Tide) — CR 702.26a: a creature that phases in doesn't phase out again.
fn phased_both_ways(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("simultaneously"),
        clause_joint,
        tag("all phased-out creatures phase in"),
        clause_joint,
        tag("all creatures with phasing phase out"),
    ))
    .parse(lower);
    parsed.ok()?;
    Some(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::PhaseBothWays {
                filter: TargetFilter::Typed(TypedFilter::creature()),
            },
        },
        None,
    ))
}

// ---------------------------------------------------------------------------
// An Aura its last host's controller moves on
// ---------------------------------------------------------------------------

/// "That player attaches this Aura to a land of their choice." (Steam Vines); "That land's
/// controller may attach this Aura to a land of their choice." (Kudzu) — CR 303.4j: only a
/// land the Aura could enchant; the player is the one who controlled the land that became
/// tapped.
fn aura_passed_to_another_land(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, optional) = all_consuming(terminated(
        alt((
            value(false, tag::<_, _, OracleError<'_>>("that player attaches ")),
            value(true, tag("that land's controller may attach ")),
        )),
        (
            alt((tag("~"), tag("this aura"))),
            tag(" to a land of their choice"),
        ),
    ))
    .parse(lower)
    .ok()?;
    let attach = step(
        kind,
        Effect::Attach {
            attachment: TargetFilter::SelfRef,
            target: TargetFilter::TrackedSet {
                id: TrackedSetId(0),
            },
            selection: AttachSelection::AtResolution {
                count: Default::default(),
            },
        },
        None,
    );
    let mut choose = step(
        kind,
        Effect::ChooseObjectsIntoTrackedSet {
            chooser: TargetFilter::TriggeringSourceController,
            filter: TargetFilter::Typed(TypedFilter::new(TypeFilter::Land)),
            min: 1,
            max: Some(1),
            cardinality: None,
            eligibility: Some(ObjectSelectionEligibility::CouldHostSource),
            constraint: None,
        },
        Some(attach),
    );
    if optional {
        choose.optional = true;
        choose.optional_player = Some(TargetFilter::TriggeringSourceController);
    }
    Some(choose)
}

// ---------------------------------------------------------------------------
// A creature sized by what it fights
// ---------------------------------------------------------------------------

/// "This creature's power becomes the toughness of target creature blocking or being blocked
/// by this creature minus 1 until end of turn, and its toughness becomes 1 plus the power of
/// that creature until end of turn." (Sworn Defender) — CR 608.2h: both values are read as
/// the ability resolves.
fn sized_by_its_opponent_in_combat(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        alt((tag("~"), tag("this creature"))),
        tag("'s power becomes the toughness of target creature blocking or being blocked by "),
        alt((tag("~"), tag("this creature"))),
        tag(" minus 1"),
        opt(tag(" until end of turn")),
        clause_joint,
        opt(tag("and ")),
        tag("its toughness becomes 1 plus the power of that creature"),
        opt(tag(" until end of turn")),
    ))
    .parse(lower);
    parsed.ok()?;
    let (opponent, rest) = parse_target("target creature blocking or blocked by ~");
    if !rest.trim().is_empty() {
        return None;
    }
    let stat = |qty, offset| QuantityExpr::Offset {
        inner: Box::new(QuantityExpr::Ref { qty }),
        offset,
    };
    // CR 601.2c: one target, announced by the value the toughness reads and read again by
    // the power.
    let mut def = step(
        kind,
        Effect::GenericEffect {
            static_abilities: vec![StaticDefinition::continuous()
                .affected(TargetFilter::SelfRef)
                .modifications(vec![
                    ContinuousModification::SetToughnessDynamic {
                        value: stat(
                            QuantityRef::Power {
                                scope: ObjectScope::Target,
                                target_slot: PowerTargetSlot::Announces(Box::new(opponent)),
                            },
                            1,
                        ),
                    },
                    ContinuousModification::SetPowerDynamic {
                        value: stat(
                            QuantityRef::Toughness {
                                scope: ObjectScope::Target,
                            },
                            -1,
                        ),
                    },
                ])],
            duration: Some(Duration::UntilEndOfTurn),
            target: None,
            end_cost: None,
        },
        None,
    );
    def.duration = Some(Duration::UntilEndOfTurn);
    Some(def)
}

// ---------------------------------------------------------------------------
// A token and its maker that leave together
// ---------------------------------------------------------------------------

/// "Exile that token when Stangg leaves the battlefield. Sacrifice Stangg when that token
/// leaves the battlefield." — CR 603.7a: two delayed triggers, created with the token.
fn twins_leave_together(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("exile that token when ~ leaves the battlefield"),
        clause_joint,
        tag("sacrifice ~ when that token leaves the battlefield"),
    ))
    .parse(lower);
    parsed.ok()?;
    Some(token_and_source_leave_together(kind))
}

/// The two delayed triggers that tie the token just created to the ability's source.
pub(crate) fn token_and_source_leave_together(kind: AbilityKind) -> AbilityDefinition {
    let when_leaves = |who: TargetFilter, then: Effect| {
        Effect::create_delayed_trigger(
            DelayedTriggerCondition::WhenLeavesPlayFiltered {
                filter: who,
                // CR 603.7b: no stated duration.
                lifetime: DelayedTriggerLifetime::Persistent,
            },
            AbilityDefinition::new(kind, then),
            None,
        )
    };
    let exile = move_to(
        Zone::Exile,
        TargetFilter::LastCreated,
        Some(Zone::Battlefield),
    );
    let sacrifice = Effect::Sacrifice {
        target: TargetFilter::SelfRef,
        count: SacrificeSelection::Count(QuantityExpr::Fixed { value: 1 }),
        min_count: 0,
    };
    step(
        kind,
        when_leaves(TargetFilter::SelfRef, exile),
        Some(step(
            kind,
            when_leaves(TargetFilter::LastCreated, sacrifice),
            None,
        )),
    )
}

// ---------------------------------------------------------------------------
// A name searched for and held against its casters
// ---------------------------------------------------------------------------

/// "Search your library for a nonland card and reveal it. Each opponent who cast a spell this
/// turn with the same name as that card loses 6 life. Then shuffle." (Grim Reminder)
fn punished_for_the_revealed_name(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, (_, amount)) = all_consuming((
        (
            tag::<_, _, OracleError<'_>>("search your library for a nonland card"),
            clause_joint,
            tag("reveal it"),
        ),
        delimited(
            (
                clause_joint,
                tag("each opponent who cast a spell this turn with the same name as that card loses "),
            ),
            nom_primitives::parse_number,
            (
                tag(" life"),
                alt((tag(". then "), clause_joint)),
                opt(tag("then ")),
                tag("shuffle"),
            ),
        ),
    ))
    .parse(lower)
    .ok()?;
    let mut search =
        parse_effect_chain("search your library for a nonland card and reveal it", kind);
    if search.sub_ability.is_some() {
        return None;
    }
    let namesakes =
        TargetFilter::Typed(
            TypedFilter::card().properties(vec![FilterProp::SharesQuality {
                quality: SharedQuality::Name,
                reference: Some(Box::new(TargetFilter::LastRevealed)),
                relation: Default::default(),
            }]),
        );
    let mut loss = step(
        kind,
        Effect::LoseLife {
            amount: QuantityExpr::Fixed {
                value: i32::try_from(amount).ok()?,
            },
            target: None,
        },
        None,
    );
    loss.player_scope = Some(PlayerFilter::Opponent);
    loss.condition = Some(AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::SpellsCast {
                scope: CountScope::ScopedPlayer,
                filter: Some(namesakes),
                window: Default::default(),
            },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    });
    // The shuffle is the next instruction, whether or not anyone lost life.
    let mut shuffle = parse_effect_chain("shuffle", kind);
    shuffle.sub_link = SubAbilityLink::SequentialSibling;
    loss.sub_ability = Some(Box::new(shuffle));
    search.sub_ability = Some(Box::new(loss));
    Some(search)
}

// ---------------------------------------------------------------------------
// A number that costs life or permanents
// ---------------------------------------------------------------------------

/// "Target opponent chooses a number. You may have that player lose that much life. If you
/// don't, that player sacrifices all but that many permanents of their choice." (Choice of
/// Damnations)
fn life_or_all_but_that_many(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("target opponent chooses a number"),
        clause_joint,
        tag("you may have that player lose that much life"),
        clause_joint,
        tag("if you don't, that player sacrifices all but that many permanents of their choice"),
    ))
    .parse(lower);
    parsed.ok()?;
    let chosen = || QuantityExpr::Ref {
        qty: QuantityRef::PlayerChosenNumber {
            player: PlayerScope::Target,
        },
    };
    let mut choose = parse_effect_chain("target opponent chooses a number", kind);
    let Effect::Choose { persist, .. } = choose.effect.as_mut() else {
        return None;
    };
    *persist = true;
    let theirs = TypedFilter::permanent().controller(ControllerRef::TargetPlayer);
    let mut sacrifice = step(
        kind,
        Effect::Sacrifice {
            target: TargetFilter::Typed(theirs.clone()),
            count: SacrificeSelection::Count(QuantityExpr::ClampMin {
                inner: Box::new(QuantityExpr::Sum {
                    exprs: vec![
                        QuantityExpr::Ref {
                            qty: QuantityRef::ObjectCount {
                                filter: TargetFilter::Typed(theirs),
                            },
                        },
                        QuantityExpr::Multiply {
                            factor: -1,
                            inner: Box::new(chosen()),
                        },
                    ],
                }),
                minimum: 0,
            }),
            min_count: 0,
        },
        None,
    );
    sacrifice.condition = Some(AbilityCondition::Not {
        condition: Box::new(AbilityCondition::EffectOutcome {
            signal: EffectOutcomeSignal::OptionalEffectPerformed,
        }),
    });
    let mut lose = step(
        kind,
        Effect::LoseLife {
            amount: chosen(),
            target: Some(TargetFilter::ParentTarget),
        },
        Some(sacrifice),
    );
    lose.optional = true;
    choose.sub_ability = Some(Box::new(lose));
    Some(choose)
}

// ---------------------------------------------------------------------------
// A boost for any creature but the one that paid for it
// ---------------------------------------------------------------------------

/// "Target creature other than the creature tapped this way gets +2/+1 until end of turn."
/// (Veteran's Voice) — CR 608.2k: the creature tapped as the cost is the enchanted one.
fn boost_past_the_tapped_creature(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (gets, _) = tag::<_, _, OracleError<'_>>(
        "target creature other than the creature tapped this way gets ",
    )
    .parse(lower)
    .ok()?;
    let boost = &text[lower.len() - gets.len()..];
    let mut def = parse_effect_chain(&format!("target creature gets {boost}"), kind);
    let Effect::Pump {
        target: TargetFilter::Typed(creature),
        ..
    } = def.effect.as_mut()
    else {
        return None;
    };
    creature.properties.push(FilterProp::Not {
        prop: Box::new(FilterProp::EnchantedBy),
    });
    Some(def)
}

// ---------------------------------------------------------------------------
// Two players set on each other
// ---------------------------------------------------------------------------

/// "Choose two target players. Until your next turn, each creature they control attacks the
/// other chosen player each combat if able." (The Brothers' War)
fn players_set_on_each_other(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("choose two target players"),
        clause_joint,
        tag("until your next turn, each creature they control attacks the other chosen player each combat if able"),
    ))
    .parse(lower);
    parsed.ok()?;
    let mut choose = parse_effect_chain("choose two target players", kind);
    if choose.sub_ability.is_some() {
        return None;
    }
    choose.declares_chosen_group = Some(ChosenGroupId::declared_player(0));
    choose.sub_ability = Some(Box::new(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::FeudUntilYourNextTurn,
        },
        None,
    )));
    Some(choose)
}

// ---------------------------------------------------------------------------
// The dead a creature made, back on its side
// ---------------------------------------------------------------------------

/// Whether the whole of `text` is an instruction whose leading "if" describes what it moves.
pub(super) fn reads_its_own_if(text: &str) -> bool {
    let lower = text.trim().trim_end_matches('.').to_lowercase();
    its_victims_return(&lower, AbilityKind::Spell).is_some()
}

/// "If a creature dealt damage by this creature this turn died, put that card onto the
/// battlefield under your control. Sacrifice it when you lose control of this creature."
/// (Krovikan Vampire) — every such card, each tied to the control of the source
/// (CR 603.7a).
fn its_victims_return(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = all_consuming((
        tag("if a creature dealt damage by "),
        itself,
        tag(" this turn died"),
        clause_joint,
        tag("put that card onto the battlefield under your control"),
        clause_joint,
        tag("sacrifice it when you lose control of "),
        itself,
    ))
    .parse(lower);
    parsed.ok()?;
    let victims = TypedFilter::creature().properties(vec![
        FilterProp::InZone {
            zone: Zone::Graveyard,
        },
        FilterProp::History {
            claim: ObjectHistoryClaim::DiedDamagedBySource,
        },
    ]);
    let mut back = move_all(
        Zone::Battlefield,
        TargetFilter::Typed(victims),
        Some(Zone::Graveyard),
    );
    if let Effect::ChangeZoneAll { enters_under, .. } = &mut back {
        *enters_under = Some(ControllerRef::You);
    }
    let sacrifice = Effect::Sacrifice {
        target: TargetFilter::TrackedSet {
            id: TrackedSetId(0),
        },
        count: SacrificeSelection::EntireReferent,
        min_count: 0,
    };
    let mut lost = TriggerDefinition::new(TriggerMode::ChangesController {
        side: ControlChangeSide::Loses,
    });
    lost.valid_card = Some(TargetFilter::SelfRef);
    // CR 109.4: no one controls it once it has left the battlefield.
    let mut left = TriggerDefinition::new(TriggerMode::LeavesBattlefield);
    left.valid_card = Some(TargetFilter::SelfRef);
    Some(step(
        kind,
        back,
        Some(step(
            kind,
            // CR 603.7c: the sacrifice names the creatures the return just put onto the
            // battlefield, the creating instruction's set.
            Effect::create_delayed_trigger(
                DelayedTriggerCondition::WhenNextEvent {
                    trigger: Box::new(lost),
                    or_trigger: Some(Box::new(left)),
                    lifetime: DelayedTriggerLifetime::Persistent,
                },
                AbilityDefinition::new(kind, sacrifice),
                Some(TrackedSetId(0)),
            ),
            None,
        )),
    ))
}

// ---------------------------------------------------------------------------
// Bands
// ---------------------------------------------------------------------------

/// "Attacking creatures banded with this creature gain trample until end of turn." (Urza's
/// Engine) — CR 611.2c: the creatures in its band as the ability resolves.
fn band_gains_trample(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, gains) = preceded(
        (
            tag::<_, _, OracleError<'_>>("attacking creatures banded with "),
            alt((tag("~"), tag("this creature"))),
        ),
        rest,
    )
    .parse(lower)
    .ok()?;
    let mut def = parse_effect_chain(&format!("attacking creatures{gains}"), kind);
    let Effect::GenericEffect {
        static_abilities, ..
    } = def.effect.as_mut()
    else {
        return None;
    };
    for grant in static_abilities {
        let Some(TargetFilter::Typed(band)) = grant.affected.as_mut() else {
            return None;
        };
        band.properties.push(FilterProp::History {
            claim: ObjectHistoryClaim::BandedWithSource,
        });
    }
    Some(def)
}

/// "If at least one other Wall creature is blocking that creature and no non-Wall creatures
/// are blocking that creature, this creature gains banding until end of turn." (Wall of
/// Caltrops)
fn only_walls_beside_it(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (gains, _) = (
        tag::<_, _, OracleError<'_>>(
            "if at least one other wall creature is blocking that creature",
        ),
        tag(" and no non-wall creatures are blocking that creature"),
        clause_joint,
    )
        .parse(lower)
        .ok()?;
    let mut def = parse_effect_chain(gains, kind);
    if !matches!(*def.effect, Effect::GenericEffect { .. }) {
        return None;
    }
    let blocking_it = || FilterProp::CombatRelation {
        relation: CombatRelation::BlockPairing {
            direction: BlockPairDirection::CandidateIsBlocker,
            scope: None,
        },
        subject: CombatRelationSubject::EventParentTarget,
    };
    let count = |filter: TypedFilter, comparator, value| AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: TargetFilter::Typed(filter),
            },
        },
        comparator,
        rhs: QuantityExpr::Fixed { value },
    };
    let wall = || TypeFilter::Subtype("Wall".to_string());
    def.condition = Some(AbilityCondition::And {
        conditions: vec![
            count(
                TypedFilter::creature()
                    .with_type(wall())
                    .properties(vec![FilterProp::Another, blocking_it()]),
                Comparator::GE,
                1,
            ),
            count(
                TypedFilter::creature()
                    .with_type(TypeFilter::Non(Box::new(wall())))
                    .properties(vec![blocking_it()]),
                Comparator::EQ,
                0,
            ),
        ],
    });
    Some(def)
}

// ---------------------------------------------------------------------------
// A payment for each attacking creature
// ---------------------------------------------------------------------------

/// "For each attacking creature without flying, its controller may pay {1}. If that player
/// doesn't, creatures you control blocking that creature gain first strike until end of
/// turn." (Tidal Flats) — CR 118.12a: "may pay; if they don't" is "unless they pay", asked
/// once for each of those creatures.
fn first_strike_unless_paid(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, cost) = all_consuming(delimited(
        tag::<_, _, OracleError<'_>>(
            "for each attacking creature without flying, its controller may pay ",
        ),
        recognize(nom_primitives::parse_mana_cost),
        (
            clause_joint,
            tag("if that player doesn't, creatures you control blocking that creature gain first strike until end of turn"),
        ),
    ))
    .parse(lower)
    .ok()?;
    let mut each = parse_effect_chain(
        &format!("for each attacking creature without flying, destroy that creature unless its controller pays {cost}"),
        kind,
    );
    if !matches!(*each.effect, Effect::Destroy { .. })
        || each.repeat_for.is_none()
        || each.unless_pay.is_none()
    {
        return None;
    }
    let blockers = TypedFilter::creature()
        .controller(ControllerRef::You)
        .properties(vec![FilterProp::CombatRelation {
            relation: CombatRelation::BlockPairing {
                direction: BlockPairDirection::CandidateIsBlocker,
                scope: None,
            },
            subject: CombatRelationSubject::AnaphoricTarget,
        }]);
    *each.effect = Effect::GenericEffect {
        static_abilities: vec![StaticDefinition::continuous()
            .affected(TargetFilter::Typed(blockers))
            .modifications(vec![ContinuousModification::AddKeyword {
                keyword: Keyword::FirstStrike,
            }])],
        duration: Some(Duration::UntilEndOfTurn),
        target: None,
        end_cost: None,
    };
    each.duration = Some(Duration::UntilEndOfTurn);
    Some(each)
}

/// "… if another player spent mana to cast it, you and that other player each draw a card."
/// (Yume, Chronicler of Valor) — the condition names the only other player there is.
fn drawn_with_the_helper(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> =
        all_consuming(tag("you and that other player each draw a card")).parse(lower);
    parsed.ok()?;
    Some(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::DrawWithSpellHelper,
        },
        None,
    ))
}

// ---------------------------------------------------------------------------
// Enchantments sorted by who owns them
// ---------------------------------------------------------------------------

/// "Return to your hand all enchantments you both own and control, all Auras you own attached
/// to permanents you control, and all Auras you own attached to attacking creatures your
/// opponents control. Then destroy all other enchantments you control, all other Auras …"
/// (Remove Enchantments) — CR 608.2c: what you own is gone once returned, so "all other" is
/// whatever still answers the same three descriptions.
fn auras_swept_by_owner(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    if !says_in_turn(
        lower,
        &[
            "return to your hand all enchantments you both own and control",
            "all auras you own attached to permanents you control",
            "all auras you own attached to attacking creatures your opponents control",
            "destroy all other enchantments you control",
            "all other auras attached to permanents you control",
            "all other auras attached to attacking creatures your opponents control",
        ],
    ) {
        return None;
    }
    let described = |owned: Option<FilterProp>| {
        let owned = || owned.clone().into_iter().collect::<Vec<_>>();
        let aura_on = |host: TypedFilter| {
            let mut properties = owned();
            properties.push(FilterProp::AttachedTo {
                to: AttachmentReferent::Host {
                    filter: Box::new(TargetFilter::Typed(host)),
                },
            });
            TargetFilter::Typed(
                TypedFilter::new(TypeFilter::Enchantment)
                    .with_type(TypeFilter::Subtype("Aura".to_string()))
                    .properties(properties),
            )
        };
        TargetFilter::Or {
            filters: vec![
                TargetFilter::Typed(
                    TypedFilter::new(TypeFilter::Enchantment)
                        .controller(ControllerRef::You)
                        .properties(owned()),
                ),
                aura_on(TypedFilter::permanent().controller(ControllerRef::You)),
                aura_on(
                    TypedFilter::creature()
                        .controller(ControllerRef::Opponent)
                        .properties(vec![FilterProp::Attacking {
                            defender: None,
                            scope: Default::default(),
                        }]),
                ),
            ],
        }
    };
    Some(step(
        kind,
        Effect::BounceAll {
            target: described(Some(FilterProp::Owned {
                controller: ControllerRef::You,
            })),
            destination: None,
            count: None,
        },
        Some(step(
            kind,
            Effect::DestroyAll {
                target: described(None),
                cant_regenerate: false,
            },
            None,
        )),
    ))
}

// ---------------------------------------------------------------------------
// One card manifested, the other put back
// ---------------------------------------------------------------------------

/// "Look at the top two cards of your library. Manifest one of those cards, then put the other
/// on the top or bottom of your library." (Write into Being) — CR 701.40a + CR 701.20e: the
/// chosen card is brought to the top and manifested from there, which leaves the other one on
/// top, known to the player who decides where it stays.
fn one_manifested_of_two(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    if !says_in_turn(
        lower,
        &[
            "look at the top two cards of your library",
            "manifest one of those cards",
            "put the other on the top or bottom of your library",
        ],
    ) {
        return None;
    }
    let look = |count, up_to, rest_destination, rest_remainder| Effect::Dig {
        player: TargetFilter::Controller,
        count: QuantityExpr::Fixed { value: count },
        destination: Some(Zone::Library),
        keep_count: Some(1),
        keep_count_expr: None,
        up_to,
        filter: TargetFilter::Any,
        rest_destination,
        rest_remainder,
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
    };
    let manifest = Effect::Manifest {
        target: TargetFilter::Controller,
        count: QuantityExpr::Fixed { value: 1 },
        object_source: None,
        profile: None,
        enters_under: None,
    };
    Some(step(
        kind,
        look(2, false, None, DigRestRemainder::StayInLibrary),
        Some(step(
            kind,
            manifest,
            Some(step(
                kind,
                look(1, true, Some(Zone::Library), DigRestRemainder::Route),
                None,
            )),
        )),
    ))
}

/// "Until end of turn, ~ becomes a copy of the exiled card, except it's a Vehicle artifact in
/// addition to its other types." (Dermotaxi) — CR 607.2a: nothing in this ability exiles a
/// card, so the exiled card is the one the permanent's linked ability exiled.
fn copy_of_the_imprinted_card(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let named: OracleResult<'_, _> = (
        tag("until end of turn, "),
        alt((tag("~"), tag("this vehicle"), tag("this creature"))),
        tag(" becomes a copy of the exiled card"),
    )
        .parse(lower);
    named.ok()?;
    // The same instruction about a card named otherwise, then pointed at the linked exile.
    let mut def = parse_effect_chain(&text.replacen("the exiled card", "that card", 1), kind);
    let Effect::BecomeCopy { target, .. } = &mut *def.effect else {
        return None;
    };
    *target = TargetFilter::ExiledBySource;
    Some(def)
}

/// "~'s base toughness becomes equal to 1 plus the power of target creature blocking or
/// blocked by ~. (This effect lasts indefinitely.)" (Sentinel)
fn toughness_from_its_opponent(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, (bonus, target)) = all_consuming((
        delimited(
            (
                alt((tag::<_, _, OracleError<'_>>("~"), tag("this creature"))),
                tag("'s base toughness becomes equal to "),
            ),
            nom_primitives::parse_number,
            tag(" plus the power of "),
        ),
        rest,
    ))
    .parse(lower)
    .ok()?;
    let (opponent, after) = parse_target(target);
    if !after.trim().is_empty() {
        return None;
    }
    let mut def = step(
        kind,
        Effect::GenericEffect {
            static_abilities: vec![StaticDefinition::continuous()
                .affected(TargetFilter::SelfRef)
                .modifications(vec![ContinuousModification::SetToughnessDynamic {
                    value: QuantityExpr::Offset {
                        inner: Box::new(QuantityExpr::Ref {
                            qty: QuantityRef::Power {
                                scope: ObjectScope::Target,
                                target_slot: PowerTargetSlot::Announces(Box::new(opponent)),
                            },
                        }),
                        offset: i32::try_from(bonus).ok()?,
                    },
                }])],
            duration: Some(Duration::Permanent),
            target: None,
            end_cost: None,
        },
        None,
    );
    def.duration = Some(Duration::Permanent);
    Some(def)
}

// ---------------------------------------------------------------------------
// The card a cost put somewhere
// ---------------------------------------------------------------------------

/// "Counter target spell if it has the same name as that card." (Jester's Scepter) — CR
/// 608.2k: that card is the one the ability's cost put into the graveyard.
fn countered_for_the_paid_name(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (_, counter) = all_consuming(terminated(
        recognize(tag::<_, _, OracleError<'_>>("counter target spell")),
        tag(" if it has the same name as that card"),
    ))
    .parse(lower)
    .ok()?;
    let mut counter = parse_effect_chain(counter, kind);
    counter.condition = Some(AbilityCondition::ObjectsShareQuality {
        subject: TargetFilter::ParentTarget,
        reference: TargetFilter::CostPaidObject,
        quality: SharedQuality::Name,
    });
    Some(counter)
}

/// "~ deals X damage to any target, where X is the total power of the creatures sacrificed this
/// way, then exile ~ and those creature cards." (Sword of the Ages) — CR 608.2h: the power each
/// creature had as it was sacrificed to pay for the ability.
fn thrown_with_its_creatures(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let named = ["~", "this artifact"].into_iter().any(|name| {
        let deals = format!("{name} deals x damage to any target");
        let after: OracleResult<'_, &str> = tag(deals.as_str()).parse(lower);
        after.is_ok_and(|(after, _)| {
            let end: OracleResult<'_, _> = all_consuming((
                clause_joint,
                tag("where x is the total power of the creatures sacrificed this way"),
                clause_joint,
                opt(tag("then ")),
                tag("exile "),
                tag(name),
                clause_joint,
                tag("those creature cards"),
            ))
            .parse(after);
            end.is_ok()
        })
    });
    if !named {
        return None;
    }
    let power = PropertyAggregate::new(
        AggregateFunction::Sum,
        ObjectProperty::Power,
        CardTypeSetSource::CostPaidObjects,
    )
    .ok()?;
    let cards = TargetFilter::Typed(TypedFilter::creature().properties(vec![
        FilterProp::InZone {
            zone: Zone::Graveyard,
        },
        FilterProp::History {
            claim: ObjectHistoryClaim::PaidForThisAbility,
        },
    ]));
    Some(step(
        kind,
        Effect::DealDamage {
            amount: QuantityExpr::Ref {
                qty: QuantityRef::PropertyAggregate(power),
            },
            target: TargetFilter::Any,
            damage_source: None,
            excess: None,
        },
        Some(step(
            kind,
            move_all(Zone::Exile, cards, Some(Zone::Graveyard)),
            Some(step(
                kind,
                move_to(Zone::Exile, TargetFilter::SelfRef, Some(Zone::Graveyard)),
                None,
            )),
        )),
    ))
}

// ---------------------------------------------------------------------------
// A fighter from each library
// ---------------------------------------------------------------------------

/// "Target opponent reveals the top three cards of their library, may put a creature card from
/// among them onto the battlefield, then puts the rest into their graveyard. You do the same
/// with the top three cards of your library. If two creatures are put onto the battlefield
/// this way, those creatures fight each other." (Guild Feud)
fn both_libraries_send_a_fighter(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    if !says_in_turn(
        lower,
        &[
            "target opponent reveals the top three cards of their library",
            "may put a creature card from among them onto the battlefield",
            "puts the rest into their graveyard",
            "you do the same with the top three cards of your library",
            "if two creatures are put onto the battlefield this way",
            "those creatures fight each other",
        ],
    ) {
        return None;
    }
    let reveal = || Effect::Dig {
        player: TargetFilter::Controller,
        count: QuantityExpr::Fixed { value: 3 },
        destination: Some(Zone::Battlefield),
        keep_count: Some(1),
        keep_count_expr: None,
        up_to: true,
        filter: TargetFilter::Typed(TypedFilter::creature()),
        rest_destination: Some(Zone::Graveyard),
        rest_remainder: DigRestRemainder::Route,
        rest_split_top_count: None,
        rest_order: DigRestOrder::Preserve,
        reveal: true,
        enter_tapped: false,
        enters_attacking: false,
        source: DigSource::Library,
        enter_with_counters: Vec::new(),
        conditional_enter_with_counters: Vec::new(),
        second_keep: None,
        constraint: None,
        selection: Default::default(),
    };
    let fight = step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::ThoseTwoFight,
        },
        None,
    );
    let group = ChosenGroupId::declared_player(0);
    let mut theirs = step(kind, reveal(), Some(step(kind, reveal(), Some(fight))));
    // CR 109.5: the opponent reveals, chooses and controls what comes from their library.
    theirs.player_scope = Some(PlayerFilter::DeclaredPlayers { group });
    let mut opponent = step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Typed(TypedFilter::default().controller(ControllerRef::Opponent)),
        },
        Some(theirs),
    );
    opponent.declares_chosen_group = Some(group);
    Some(opponent)
}

// ---------------------------------------------------------------------------
// Counters as strong as what a Wall held back
// ---------------------------------------------------------------------------

/// "Put X glyph counters on target creature that target Wall blocked this turn, where X is the
/// power of that blocked creature. The creature gains …" (Glyph of Delusion) — CR 601.2c: the
/// Wall is announced first, so that the creature can be one it blocked.
fn counters_for_the_blocked_creature(
    text: &str,
    lower: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = (
        tag("put x glyph counters on target creature that target wall blocked this turn"),
        clause_joint,
        tag("where x is the power of that blocked creature"),
        clause_joint,
        tag("the creature gains "),
    )
        .parse(lower);
    let (granted, _) = parsed.ok()?;
    let granted = &text[text.len() - granted.len()..];
    let mut grant = parse_effect_chain(&format!("that creature gains {granted}"), kind);
    let Effect::GenericEffect { duration, .. } = grant.effect.as_mut() else {
        return None;
    };
    if grant.sub_ability.is_some() {
        return None;
    }
    // CR 611.2a: no duration is stated.
    *duration = Some(Duration::Permanent);
    grant.duration = Some(Duration::Permanent);
    grant.sub_link = SubAbilityLink::SequentialSibling;
    let (wall, rest) = parse_target("target wall");
    if !rest.trim().is_empty() {
        return None;
    }
    let blocked =
        TargetFilter::Typed(
            TypedFilter::creature().properties(vec![FilterProp::CombatRelation {
                relation: CombatRelation::BlockPairing {
                    direction: BlockPairDirection::SubjectIsBlocker,
                    scope: Some(crate::types::ability::CombatHistoryScope::ThisTurn),
                },
                subject: CombatRelationSubject::ParentTarget,
            }]),
        );
    let counters = Effect::PutCounter {
        counter_type: crate::types::counter::CounterType::Generic("glyph".to_string()),
        count: QuantityExpr::Ref {
            qty: QuantityRef::Power {
                scope: ObjectScope::Recipient,
                target_slot: Default::default(),
            },
        },
        target: blocked,
    };
    Some(step(
        kind,
        Effect::TargetOnly { target: wall },
        Some(step(kind, counters, Some(grant))),
    ))
}

// ---------------------------------------------------------------------------
// A card that may be played while it stays on top
// ---------------------------------------------------------------------------

/// "Shuffle your library, then reveal the top card. Until end of turn, for as long as that card
/// remains on top of your library, play with the top card of your library revealed and you may
/// play that card without paying its mana cost." (Temporal Aperture)
fn played_while_it_stays_on_top(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    if !says_in_turn(
        lower,
        &[
            "shuffle your library",
            "reveal the top card",
            "until end of turn",
            "for as long as that card remains on top of your library",
            "play with the top card of your library revealed",
            "you may play that card without paying its mana cost",
        ],
    ) {
        return None;
    }
    let mut shuffle = parse_effect_chain("shuffle your library", kind);
    let mut reveal = parse_effect_chain("reveal the top card of your library", kind);
    if shuffle.sub_ability.is_some() || reveal.sub_ability.is_some() {
        return None;
    }
    reveal.sub_link = SubAbilityLink::SequentialSibling;
    reveal.sub_ability = Some(Box::new(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::PlayRevealedTopCard,
        },
        None,
    )));
    shuffle.sub_ability = Some(Box::new(reveal));
    Some(shuffle)
}

// ---------------------------------------------------------------------------
// A hand two players take apart in turns
// ---------------------------------------------------------------------------

/// "Target opponent reveals their hand. That player exiles a card from it, then you exile a card
/// from it. Repeat this process until all cards in that hand have been exiled. That player
/// returns the cards they exiled this way to their hand and puts the rest into their graveyard."
/// (Struggle for Sanity) — CR 608.2c.
fn hand_exiled_by_turns(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let revealed = [
        "target opponent reveals their hand",
        "target player reveals their hand",
    ]
    .into_iter()
    .find(|revealed| {
        says_in_turn(
            lower,
            &[
                revealed,
                "that player exiles a card from it",
                "you exile a card from it",
                "repeat this process until all cards in that hand have been exiled",
                "that player returns the cards they exiled this way to their hand",
                "puts the rest into their graveyard",
            ],
        )
    })?;
    let mut reveal = parse_effect_chain(revealed, kind);
    if reveal.sub_ability.is_some() {
        return None;
    }
    // The whole hand is shown and nobody picks from it yet.
    let Effect::RevealHand { card_filter, .. } = reveal.effect.as_mut() else {
        return None;
    };
    *card_filter = TargetFilter::None;
    reveal.sub_ability = Some(Box::new(step(
        kind,
        Effect::RuntimeHandled {
            handler: RuntimeHandler::ExileHandByTurns {
                hand_before: Vec::new(),
                theirs: Vec::new(),
                yours: Vec::new(),
                you_pick: false,
            },
        },
        None,
    )));
    Some(reveal)
}

// ---------------------------------------------------------------------------
// Prevention shields on described creatures
// ---------------------------------------------------------------------------

fn shield_after_choosing_a_creature(
    kind: AbilityKind,
    amount: PreventionAmount,
    shielded: TargetFilter,
    condition: Option<ReplacementCondition>,
) -> AbilityDefinition {
    step(
        kind,
        Effect::TargetOnly {
            target: TargetFilter::Typed(TypedFilter::creature()),
        },
        Some(step(
            kind,
            Effect::RuntimeHandled {
                handler: RuntimeHandler::ShieldObjects {
                    amount,
                    shielded,
                    condition,
                },
            },
            None,
        )),
    )
}

/// "Choose target creature. If a spell or ability that targets that creature would cause a
/// source to deal damage to that creature this turn, prevent that damage." (Silhouette) —
/// CR 615.1.
fn shielded_from_what_targets_it(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    says_in_turn(
        lower,
        &[
            "choose target creature",
            "if a spell or ability that targets that creature would cause a source to deal damage to that creature this turn",
            "prevent that damage",
        ],
    )
    .then(|| {
        shield_after_choosing_a_creature(
            kind,
            PreventionAmount::All,
            TargetFilter::ParentTarget,
            Some(ReplacementCondition::CausedByTargetingRecipient),
        )
    })
}

/// "Prevent the next 1 damage that would be dealt to target creature and each other creature
/// that shares a color with it this turn." (Wojek Apothecary) — CR 615.7: each of them gets its
/// own shield.
fn shielded_with_its_color(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let parsed: OracleResult<'_, _> = (
        tag("prevent the next "),
        nom_primitives::parse_number,
        tag(" damage that would be dealt to target creature"),
    )
        .parse(lower);
    let (rest, (_, amount, _)) = parsed.ok()?;
    let others: OracleResult<'_, _> = all_consuming((
        clause_joint,
        tag("each other creature that shares a color with it this turn"),
    ))
    .parse(rest);
    others.ok()?;
    let reference = || Some(Box::new(TargetFilter::ParentTarget));
    let of_its_color = TypedFilter::creature().properties(vec![
        FilterProp::SharesQuality {
            quality: SharedQuality::Color,
            reference: reference(),
            relation: Default::default(),
        },
        FilterProp::DistinctFrom {
            reference: Box::new(TargetFilter::ParentTarget),
        },
    ]);
    Some(shield_after_choosing_a_creature(
        kind,
        PreventionAmount::Next(amount),
        TargetFilter::Or {
            filters: vec![
                TargetFilter::ParentTarget,
                TargetFilter::Typed(of_its_color),
            ],
        },
        None,
    ))
}

/// "If target Plains is tapped for mana, it produces colorless mana instead of white mana. (This
/// effect lasts indefinitely.)" (Quarum Trench Gnomes) — CR 106.12b + CR 614.1a: the land keeps
/// the replacement for as long as it is that permanent.
fn tapped_for_colorless_instead(lower: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let one_type = |input| {
        alt((
            value(ManaType::White, tag("white")),
            value(ManaType::Blue, tag("blue")),
            value(ManaType::Black, tag("black")),
            value(ManaType::Red, tag("red")),
            value(ManaType::Green, tag("green")),
            value(ManaType::Colorless, tag("colorless")),
        ))
        .parse(input)
    };
    let parsed: OracleResult<'_, _> = (
        preceded(
            tag("if target "),
            terminated(
                take_until(" is tapped for mana"),
                tag(" is tapped for mana"),
            ),
        ),
        preceded((clause_joint, tag("it produces ")), one_type),
        delimited(tag(" mana instead of "), one_type, tag(" mana")),
    )
        .parse(lower);
    let (rest, (land, mana_type, one)) = parsed.ok()?;
    let (target, unread) = parse_type_phrase_folding(land);
    if !rest.is_empty() || !unread.is_empty() || matches!(target, TargetFilter::Any) {
        return None;
    }
    let replacement = ReplacementDefinition::new(ReplacementEvent::ProduceMana)
        .mana_modification(ManaModification::ReplaceWith {
            mana_type,
            replaces: ReplacedMana::OneType { mana_type: one },
        })
        .mana_replacement_scope(ManaReplacementScope::TappedForMana)
        .valid_card(TargetFilter::SelfRef)
        .expiry(RestrictionExpiry::UntilHostLeavesPlay)
        .description(lower.to_string());
    Some(step(
        kind,
        Effect::TargetOnly { target },
        Some(step(
            kind,
            Effect::AddTargetReplacement {
                replacement: Box::new(replacement),
                target: TargetFilter::ParentTarget,
            },
            None,
        )),
    ))
}
