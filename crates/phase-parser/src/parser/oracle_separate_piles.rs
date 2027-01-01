//! CR 700.3 + CR 608: Pile-separation parser.
//!
//! Recognises the three-sentence Make-an-Example shape:
//!
//! ```text
//! Each opponent separates the creatures they control into two piles.
//! For each opponent, you choose one of their piles.
//! Each opponent sacrifices the creatures in their chosen pile.
//! ```
//!
//! Output: a single `Effect::SeparateIntoPiles` whose `chosen_pile_effect`
//! is the trailing-sentence sub-effect (a `Sacrifice` for Make an Example).
//! Replaces the prior `Unimplemented{name:"separate"} → Unimplemented{name:"choose"}
//! → Sacrifice` chain plus the spurious `repeat_for` sub-ability.
//!
//! Architectural rules:
//! * Nom combinators for ALL dispatch — never `find` / `contains` /
//!   `split_once` / `starts_with` for parsing.
//! * Builds for the *class* of cards (any "each opponent separates ... into
//!   two piles. For each opponent, you choose ... Each opponent <effect> ...
//!   their chosen pile" card), not just Make an Example. The trailing
//!   sub-effect is parsed by the existing imperative chain parser so future
//!   variants (mill, exile, return-to-hand) come for free.

use nom::branch::alt;
use nom::bytes::complete::{tag, tag_no_case};
use nom::combinator::{opt, value};
use nom::Parser;

use crate::parser::oracle_nom::error::OracleError;
use crate::parser::oracle_nom::primitives::parse_number;
use crate::parser::oracle_nom::target::{controller_phrase_among_mixed_case, ControllerPhrase};
use crate::types::ability::{
    AbilityDefinition, AbilityKind, AggregateFunction, CardPlayMode, CardSelectionMode,
    CastFromZoneDriver, ContinuousModification, ControllerRef, Duration, Effect, EffectScope,
    FilterProp, LibraryPosition, PileLayout, PilePartitioner, PilePick, PileSource, PlayerScope,
    QuantityExpr, ResolutionCastWindow, StaticDefinition, SubAbilityLink, TargetFilter, TypeFilter,
    TypedFilter, VoterScope, ZoneChoiceCandidateSource, ZoneChoiceChooser, ZoneOwner,
};
use crate::types::identifiers::TrackedSetId;
use crate::types::statics::StaticMode;
use crate::types::zones::{EtbTapState, Zone};

use super::oracle_effect::parse_effect_chain_with_context_and_provenance;
use super::oracle_ir::context::ParseContext;
use super::oracle_ir::history_provenance::{InstructionStep, PendingHistory, PileDisposition};
use super::oracle_ir::trigger::PileIr;
use super::oracle_target::parse_type_phrase_folding;

/// CR 700.3: Detect and parse the full pile-separation block into typed trigger
/// IR, or return `None` if the input doesn't match.
///
/// The input is the joined effect-body text (multi-sentence). The dispatcher
/// in `parser/oracle.rs` calls this BEFORE generic chain parsing so the
/// three-sentence chain is consumed as a single unit rather than parsed into
/// three Unimplemented chunks.
///
/// Supports two shape families:
/// 1. **Battlefield partition** (Make an Example): "Each opponent separates the
///    creatures they control into two piles. For each opponent, you choose one
///    of their piles. Each opponent sacrifices the creatures in their chosen pile."
/// 2. **Reveal-from-library** (Fact or Fiction): "Reveal the top N cards of your
///    library. An opponent separates those cards into two piles. Put one pile
///    into your hand and the other into your graveyard." The disposition seam
///    also accepts the sibling wording "the rest".
pub(crate) fn parse_separate_into_piles_ir(
    text: &str,
    kind: AbilityKind,
    ctx: &ParseContext,
) -> Option<PileIr> {
    if let Some((effect, then)) = try_parse_pile_choice_restricts_combat(text, kind) {
        return Some(
            PileIr::new(effect)
                .with_then(Some(then))
                .with_source(text)
                .with_context(ctx),
        );
    }
    // Try the reveal-from-library shape first (Fact or Fiction family).
    let mut history = Vec::new();
    let effect = try_parse_reveal_separate(text, kind)
        .or_else(|| try_parse_target_player_separate(text, kind))
        .or_else(|| try_parse_each_player_separate(text, kind))
        .or_else(|| try_parse_each_player_separate_pick_at_random(text, kind))
        .or_else(|| try_parse_controller_separates_graveyard(text, kind))
        .or_else(|| {
            // Fall through to the battlefield partition shape (Make an Example family).
            let (rest, partition_subject) = parse_separates_line(text)?;
            let (rest, chooser) = parse_choose_line(rest)?;
            let trailing = rest.trim_start();
            if trailing.is_empty() {
                return None;
            }
            // Parse the trailing sentence (the per-pile sub-effect) through the
            // standard imperative chain parser. For Make an Example this yields a
            // `Sacrifice { target: ParentTarget }` chain — the runtime resolver
            // re-binds `controller` to each subject before applying it.
            //
            // CR 700.3b: the pile is not an object — the sub-effect's target is
            // wired by the resolver per-object, not via the parsed `target_filter`.
            // CR 608.2c: this continues the partition/choice instruction; it is
            // applied per selected object, not placed on the stack as a new ability.
            let parsed = parse_effect_chain_with_context_and_provenance(
                trailing,
                kind,
                &mut ParseContext::default(),
            );
            // Reject if the trailing sentence didn't yield a real effect (the parser
            // returns an Unimplemented stub on failure).
            if matches!(*parsed.value.effect, Effect::Unimplemented { .. }) {
                return None;
            }
            // CR 700.3 + CR 608.2c: Build a sub-effect with a generic ParentTarget
            // filter so the runtime's per-object loop in `apply_pile_effect` sets
            // the target via `TargetRef::Object`. Force-rewrite the sub-effect's
            // target filter to `ParentTarget` so the per-object pipeline routes
            // through the standard sacrifice handler unambiguously.
            history = parsed
                .history
                .into_iter()
                .map(|record| {
                    PendingHistory::nested(record, InstructionStep::Pile(PileDisposition::Chosen))
                })
                .collect();
            let mut sub_def = parsed.value;
            rewrite_sub_effect_target_to_parent(&mut sub_def.effect);

            Some(Effect::SeparateIntoPiles {
                partition_subject,
                // CR 700.3: Make an Example partitions creatures specifically;
                // the Liliana −6 follow-up will pass a wider filter. Defaulting
                // to the parsed subject filter is a future extension — for now
                // we hardcode Creature, which is the only printed shape.
                object_filter: TargetFilter::Typed(TypedFilter::new(TypeFilter::Creature)),
                chooser,
                chosen_pile_effect: Box::new(sub_def),
                pile_source: crate::types::ability::PileSource::Battlefield,
                unchosen_pile_effect: None,
                layout: PileLayout::default(),
                partitioner: PilePartitioner::Subject,
            })
        })?;

    Some(
        PileIr::new(effect)
            .with_history(history)
            .with_source(text)
            .with_context(ctx),
    )
}

/// CR 700.3 + CR 115.1: "Separate all permanents target player controls into
/// two piles. That player sacrifices all permanents in the pile of their
/// choice." (Liliana of the Veil −6). The controller partitions the target
/// player's permanents; the target player chooses the pile that is sacrificed.
fn try_parse_target_player_separate(text: &str, kind: AbilityKind) -> Option<Effect> {
    let res: nom::IResult<&str, TargetFilter, OracleError<'_>> = nom::sequence::delimited(
        tag_no_case("separate all "),
        alt((
            value(
                TargetFilter::Typed(TypedFilter::permanent()),
                tag_no_case("permanents"),
            ),
            value(
                TargetFilter::Typed(TypedFilter::creature()),
                tag_no_case("creatures"),
            ),
        )),
        tag_no_case(" target player controls into two piles"),
    )
    .parse(text);
    let (rest, object_filter) = res.ok()?;
    let rest = rest.trim_start_matches('.').trim_start();
    // CR 700.3 + CR 608.2c: "Destroy all creatures in the pile of that player's
    // choice. They can't be regenerated." (Do or Die) — the target player picks
    // the pile and the instruction itself acts on that pile's members.
    if let Some(chosen_pile_effect) = parse_target_player_chosen_pile_instruction(rest, kind) {
        return Some(Effect::SeparateIntoPiles {
            partition_subject: VoterScope::TargetPlayerByController,
            object_filter,
            chooser: PlayerScope::Target,
            chosen_pile_effect: Box::new(chosen_pile_effect),
            pile_source: PileSource::Battlefield,
            unchosen_pile_effect: None,
            layout: PileLayout::default(),
            partitioner: PilePartitioner::Subject,
        });
    }
    // "That player <verb> all <noun> in the pile of their choice." — the verb
    // clause is parsed by the chain parser once the pile tail is removed.
    let res: nom::IResult<&str, &str, OracleError<'_>> = nom::sequence::terminated(
        nom::bytes::complete::take_until(" in the pile of their choice"),
        tag(" in the pile of their choice"),
    )
    .parse(rest);
    let (after, verb_clause) = res.ok()?;
    if !after.trim_start_matches('.').trim().is_empty() {
        return None;
    }
    let subject: nom::IResult<&str, &str, OracleError<'_>> =
        tag_no_case("that player ").parse(verb_clause);
    subject.ok()?;
    let parsed = parse_effect_chain_with_context_and_provenance(
        &format!("{verb_clause}."),
        kind,
        &mut ParseContext::default(),
    )
    .value;
    if !matches!(*parsed.effect, Effect::Sacrifice { .. }) || parsed.sub_ability.is_some() {
        return None;
    }
    let mut sub_def = parsed;
    rewrite_sub_effect_target_to_parent(&mut sub_def.effect);
    Some(Effect::SeparateIntoPiles {
        partition_subject: VoterScope::TargetPlayerByController,
        object_filter,
        chooser: PlayerScope::Target,
        chosen_pile_effect: Box::new(sub_def),
        pile_source: PileSource::Battlefield,
        unchosen_pile_effect: None,
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Subject,
    })
}

/// CR 700.3 + CR 608.2c: "<Mass instruction> in the pile of that player's
/// choice[. They can't be regenerated.]" — the imperative form of the target
/// player's pile choice. The mass instruction is lowered to its per-member form
/// by [`parse_mass_pile_disposition`]; a trailing rider sentence folds into it.
fn parse_target_player_chosen_pile_instruction(
    text: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let res: nom::IResult<&str, &str, OracleError<'_>> = nom::sequence::terminated(
        nom::bytes::complete::take_until(" in the pile of that player's choice"),
        (tag(" in the pile of that player's choice"), opt(tag("."))),
    )
    .parse(text);
    let (rider, instruction) = res.ok()?;
    let rider = rider.trim().trim_end_matches('.');
    let clause = if rider.is_empty() {
        instruction.to_string()
    } else {
        format!("{instruction}. {rider}")
    };
    parse_mass_pile_disposition(&clause, kind)
}

/// CR 700.3 + CR 102.2 + CR 608.2c: "Each player separates all [permanents] they
/// control into two piles. For each player, one of their piles is chosen by one
/// of their opponents of their choice. [Verb] all [permanents] in the chosen
/// piles. [Verb] all [permanents] in the other piles." (Bend or Break).
///
/// `PlayerScope::Opponent` in the chooser position names an opponent of the
/// partitioning subject, picked by that subject.
fn try_parse_each_player_separate(text: &str, kind: AbilityKind) -> Option<Effect> {
    let res: nom::IResult<&str, (&str, &str), OracleError<'_>> = (
        nom::sequence::delimited(
            tag_no_case("each player separates all "),
            nom::bytes::complete::take_until(" they control into two piles"),
            tag(" they control into two piles. "),
        ),
        nom::sequence::preceded(
            tag_no_case(
                "for each player, one of their piles is chosen by one of their opponents of their choice. ",
            ),
            nom::combinator::rest,
        ),
    )
        .parse(text);
    let (_, (population, dispositions)) = res.ok()?;
    let (object_filter, tail) = parse_type_phrase_folding(population);
    if !tail.trim().is_empty() || !matches!(object_filter, TargetFilter::Typed(_)) {
        return None;
    }
    let res: nom::IResult<&str, (&str, &str), OracleError<'_>> = (
        nom::sequence::terminated(
            nom::bytes::complete::take_until(" in the chosen piles. "),
            tag(" in the chosen piles. "),
        ),
        nom::sequence::terminated(
            nom::bytes::complete::take_until(" in the other piles"),
            (tag(" in the other piles"), opt(tag("."))),
        ),
    )
        .parse(dispositions);
    let (after, (chosen, other)) = res.ok()?;
    if !after.trim().is_empty() {
        return None;
    }
    Some(Effect::SeparateIntoPiles {
        partition_subject: VoterScope::AllPlayers,
        object_filter,
        chooser: PlayerScope::Opponent {
            aggregate: AggregateFunction::Max,
        },
        chosen_pile_effect: Box::new(parse_mass_pile_disposition(chosen, kind)?),
        pile_source: PileSource::Battlefield,
        unchosen_pile_effect: Some(Box::new(parse_mass_pile_disposition(other, kind)?)),
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Subject,
    })
}

/// CR 700.3 + CR 700.3a + CR 101.4: "Starting with you, each player separates
/// all permanents they control into three piles. Then each player chooses one
/// of their piles at random and sacrifices those permanents." (Whims of the
/// Fates). Every player separates their own objects, in turn order starting
/// with the controller, into the printed number of piles; then one pile of
/// each player is picked at random and the disposition acts on it.
fn try_parse_each_player_separate_pick_at_random(text: &str, kind: AbilityKind) -> Option<Effect> {
    let res: nom::IResult<&str, (&str, u32, &str), OracleError<'_>> = (
        nom::sequence::preceded(
            (
                opt(tag_no_case("starting with you, ")),
                tag_no_case("each player separates all "),
            ),
            nom::bytes::complete::take_until(" they control into "),
        ),
        nom::sequence::delimited(tag(" they control into "), parse_number, tag(" piles. ")),
        nom::sequence::preceded(
            (
                tag_no_case("then each player chooses one of their piles at random and "),
                opt(tag("then ")),
            ),
            nom::combinator::rest,
        ),
    )
        .parse(text);
    let (_, (population, count, disposition)) = res.ok()?;
    // CR 700.3a: a separation makes at least two piles.
    let count = u8::try_from(count).ok().filter(|count| *count >= 2)?;
    let (object_filter, tail) = parse_type_phrase_folding(population);
    if !tail.trim().is_empty() || !matches!(object_filter, TargetFilter::Typed(_)) {
        return None;
    }
    // CR 608.2c: the disposition acts on each member of the picked pile.
    let mut parsed = parse_effect_chain_with_context_and_provenance(
        disposition,
        kind,
        &mut ParseContext::default(),
    )
    .value;
    if parsed.sub_ability.is_some() || !matches!(*parsed.effect, Effect::Sacrifice { .. }) {
        return None;
    }
    rewrite_sub_effect_target_to_parent(&mut parsed.effect);
    Some(Effect::SeparateIntoPiles {
        partition_subject: VoterScope::AllPlayers,
        object_filter,
        chooser: PlayerScope::Controller,
        chosen_pile_effect: Box::new(parsed),
        pile_source: PileSource::Battlefield,
        unchosen_pile_effect: None,
        layout: PileLayout {
            count,
            pick: PilePick::AtRandom,
        },
        partitioner: PilePartitioner::Subject,
    })
}

/// CR 700.3 + CR 608.2c + CR 508.1c / CR 509.1b: "[For each defending player,]
/// separate all <creatures> that player controls into two piles [and that
/// player chooses one]. Only <creatures> in <the chosen pile(s) | the pile of
/// their choice> can <attack|block> this turn." (Fight or Flight, Stand or
/// Fall). The controller separates the objects of "that player" — the player
/// the trigger names, or each defending player (CR 802.2: every opponent of
/// the attacking player) — and that player picks one of their piles; every
/// object not in a chosen pile, including one that becomes a creature later
/// (CR 611.2c), can't attack or block this turn.
fn try_parse_pile_choice_restricts_combat(
    text: &str,
    kind: AbilityKind,
) -> Option<(Effect, AbilityDefinition)> {
    // "that player chooses one" after the separation, or "the pile of their
    // choice" in the restriction: exactly one of them names the chooser.
    #[derive(Clone, Copy, PartialEq)]
    enum ChosenPileRef {
        Chosen,
        OfTheirChoice,
    }
    let res: nom::IResult<&str, (Option<&str>, &str, Option<&str>), OracleError<'_>> = (
        opt(tag_no_case("for each defending player, ")),
        nom::sequence::delimited(
            tag_no_case("separate all "),
            nom::bytes::complete::take_until(" that player controls into two piles"),
            tag(" that player controls into two piles"),
        ),
        opt(tag(" and that player chooses one")),
    )
        .parse(text);
    let (rest, (each_defending, population, chooses_one)) = res.ok()?;
    let res: nom::IResult<&str, (&str, ChosenPileRef, StaticMode), OracleError<'_>> = (
        nom::sequence::delimited(
            (
                tag("."),
                nom::character::complete::multispace0,
                tag_no_case("only "),
            ),
            nom::bytes::complete::take_until(" in the "),
            tag(" in "),
        ),
        alt((
            value(
                ChosenPileRef::OfTheirChoice,
                tag("the pile of their choice"),
            ),
            value(
                ChosenPileRef::Chosen,
                alt((tag("the chosen piles"), tag("the chosen pile"))),
            ),
        )),
        nom::sequence::delimited(
            tag(" can "),
            alt((
                value(StaticMode::CantAttack, tag("attack")),
                value(StaticMode::CantBlock, tag("block")),
            )),
            (tag(" this turn"), opt(tag("."))),
        ),
    )
        .parse(rest);
    let (after, (restricted, pile_ref, mode)) = res.ok()?;
    if !after.trim().is_empty() {
        return None;
    }
    // The chooser is named once: by "and that player chooses one" before "the
    // chosen pile(s)", or by "the pile of their choice" alone.
    let names_chooser = match pile_ref {
        ChosenPileRef::Chosen => chooses_one.is_some(),
        ChosenPileRef::OfTheirChoice => chooses_one.is_none(),
    };
    if !names_chooser {
        return None;
    }
    let (object_filter, tail) = parse_type_phrase_folding(population);
    if !tail.trim().is_empty() || !matches!(object_filter, TargetFilter::Typed(_)) {
        return None;
    }
    let (restricted_filter, tail) = parse_type_phrase_folding(restricted);
    let TargetFilter::Typed(mut restricted_typed) = restricted_filter else {
        return None;
    };
    if !tail.trim().is_empty() {
        return None;
    }
    // CR 608.2c: the chosen piles are the set the pile choice publishes.
    restricted_typed.properties.push(FilterProp::Not {
        prop: Box::new(FilterProp::InTrackedSet {
            id: TrackedSetId(0),
        }),
    });
    let restriction = StaticDefinition::new(mode.clone())
        .affected(TargetFilter::Typed(restricted_typed))
        .modifications(vec![ContinuousModification::AddStaticMode {
            mode: mode.clone(),
        }])
        .description(match mode {
            StaticMode::CantAttack => "can't attack".to_string(),
            _ => "can't block".to_string(),
        });
    let mut then = AbilityDefinition::new(
        kind,
        Effect::GenericEffect {
            static_abilities: vec![restriction],
            duration: Some(Duration::UntilEndOfTurn),
            target: None,
            end_cost: None,
        },
    );
    then.duration = Some(Duration::UntilEndOfTurn);
    let effect = Effect::SeparateIntoPiles {
        partition_subject: if each_defending.is_some() {
            VoterScope::EachOpponent
        } else {
            VoterScope::ScopedPlayer
        },
        object_filter,
        chooser: PlayerScope::ScopedPlayer,
        // The choice itself does nothing to the chosen pile; the restriction
        // that follows reads it.
        chosen_pile_effect: Box::new(AbilityDefinition::new(kind, Effect::NoOp)),
        pile_source: PileSource::Battlefield,
        unchosen_pile_effect: None,
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Controller,
    };
    Some((effect, then))
}

/// CR 404.1 + CR 700.3 + CR 608.2d: "Separate all <cards> in your graveyard into
/// two piles. <Move> the pile of <chooser>'s choice and <move> the other
/// <destination>." (Death or Glory). The controller separates the cards in
/// their own graveyard; the named player picks the pile the first instruction
/// moves, and the second instruction moves the other pile.
fn try_parse_controller_separates_graveyard(text: &str, kind: AbilityKind) -> Option<Effect> {
    let res: nom::IResult<&str, &str, OracleError<'_>> = nom::sequence::delimited(
        tag_no_case("separate all "),
        nom::bytes::complete::take_until(" in your graveyard into two piles"),
        (
            tag(" in your graveyard into two piles"),
            opt(tag(".")),
            nom::character::complete::multispace0,
        ),
    )
    .parse(text);
    let (rest, population) = res.ok()?;
    let (object_filter, tail) = parse_type_phrase_folding(population);
    if !tail.trim().is_empty() || !matches!(object_filter, TargetFilter::Typed(_)) {
        return None;
    }
    let res: nom::IResult<&str, ((Zone, PlayerScope), (Zone, ())), OracleError<'_>> = (
        |i| parse_pile_move(i, parse_pile_of_choice),
        nom::sequence::preceded(tag_no_case(" and "), |i| {
            parse_pile_move(i, parse_the_other_pile)
        }),
    )
        .parse(rest);
    let (after, ((chosen_zone, chooser), (other_zone, ()))) = res.ok()?;
    if !after.trim_start_matches('.').trim().is_empty() {
        return None;
    }
    Some(Effect::SeparateIntoPiles {
        partition_subject: VoterScope::Controller,
        object_filter,
        chooser,
        chosen_pile_effect: Box::new(AbilityDefinition::new(
            kind,
            make_change_zone_effect(chosen_zone),
        )),
        pile_source: PileSource::Graveyard,
        unchosen_pile_effect: Some(Box::new(AbilityDefinition::new(
            kind,
            make_change_zone_effect(other_zone),
        ))),
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Subject,
    })
}

/// CR 608.2d + CR 700.3: "the pile of an opponent's choice" / "the pile of your
/// choice" — the pile the named player picks. An opponent's pick is made by an
/// opponent the controller chooses.
fn parse_pile_of_choice(input: &str) -> nom::IResult<&str, PlayerScope, OracleError<'_>> {
    nom::sequence::preceded(
        tag_no_case("the pile of "),
        alt((
            value(
                PlayerScope::Opponent {
                    aggregate: AggregateFunction::Max,
                },
                tag_no_case("an opponent's choice"),
            ),
            value(PlayerScope::Controller, tag_no_case("your choice")),
        )),
    )
    .parse(input)
}

/// "the other" / "the rest": the pile not picked.
fn parse_the_other_pile(input: &str) -> nom::IResult<&str, (), OracleError<'_>> {
    value((), alt((tag_no_case("the other"), tag_no_case("the rest")))).parse(input)
}

/// CR 700.3b: a zone move said of a pile, which moves each card of it: "exile
/// <pile>", "return <pile> to the battlefield" or "to your hand", "put <pile>
/// into your hand" or "into your graveyard".
fn parse_pile_move<'a, O>(
    input: &'a str,
    pile: fn(&'a str) -> nom::IResult<&'a str, O, OracleError<'a>>,
) -> nom::IResult<&'a str, (Zone, O), OracleError<'a>> {
    alt((
        nom::sequence::preceded(tag_no_case("exile "), pile).map(|o| (Zone::Exile, o)),
        nom::sequence::preceded(
            tag_no_case("return "),
            (
                pile,
                alt((
                    value(Zone::Battlefield, tag_no_case(" to the battlefield")),
                    value(Zone::Hand, tag_no_case(" to your hand")),
                    value(Zone::Hand, tag_no_case(" to their owner's hand")),
                )),
            ),
        )
        .map(|(o, zone)| (zone, o)),
        nom::sequence::preceded(
            tag_no_case("put "),
            (
                pile,
                alt((
                    value(Zone::Hand, tag_no_case(" into your hand")),
                    value(Zone::Graveyard, tag_no_case(" into your graveyard")),
                )),
            ),
        )
        .map(|(o, zone)| (zone, o)),
    ))
    .parse(input)
}

/// CR 700.3 + CR 608.2c: "Destroy all lands" / "Tap all lands", said of a pile,
/// acts on the pile's members. The resolver applies the instruction to each
/// member, so the mass form is lowered to its single-object form.
fn parse_mass_pile_disposition(clause: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let mut parsed = parse_effect_chain_with_context_and_provenance(
        &format!("{clause}."),
        kind,
        &mut ParseContext::default(),
    )
    .value;
    if parsed.sub_ability.is_some() {
        return None;
    }
    let single = match parsed.effect.as_ref() {
        Effect::DestroyAll {
            cant_regenerate, ..
        } => Effect::Destroy {
            target: TargetFilter::ParentTarget,
            cant_regenerate: *cant_regenerate,
        },
        Effect::SetTapState {
            scope: EffectScope::All,
            state,
            ..
        } => Effect::SetTapState {
            target: TargetFilter::ParentTarget,
            scope: EffectScope::Single,
            state: *state,
        },
        _ => return None,
    };
    parsed.effect = Box::new(single);
    Some(parsed)
}

/// CR 700.3 + CR 700.3a: Consume the "Each opponent separates the creatures
/// they control into two piles." opener. Returns the remainder and the
/// `VoterScope` for the partitioning subject. Currently supports the
/// "each opponent" shape; "target player separates ..." (Liliana −6) is a
/// leaf extension on `VoterScope` and slots in here as another `alt()`
/// branch.
fn parse_separates_line(input: &str) -> Option<(&str, VoterScope)> {
    let res: nom::IResult<&str, VoterScope, OracleError<'_>> = value(
        VoterScope::EachOpponent,
        tag_no_case("each opponent separates "),
    )
    .parse(input);
    let (rest, scope) = res.ok()?;
    // Consume "the creatures they control " — the subject filter is fixed
    // for the current shape (see comment in caller about Creature default).
    let rest = consume_creatures_they_control(rest)?;
    let res: nom::IResult<&str, (), OracleError<'_>> =
        value((), tag_no_case("into two piles")).parse(rest);
    let (rest, ()) = res.ok()?;
    // Optional trailing period and whitespace.
    let rest = rest.trim_start_matches('.').trim_start();
    Some((rest, scope))
}

fn consume_creatures_they_control(input: &str) -> Option<&str> {
    // Two variants: "the creatures they control " and the rarer "creatures
    // they control " (no article), so the article is optional.
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            opt(tag_no_case("the ")),
            tag_no_case("creatures "),
            controller_phrase_among_mixed_case(&[ControllerPhrase::THEY_CONTROL]),
            tag(" "),
        ),
    )
    .parse(input);
    res.ok().map(|(rest, ())| rest)
}

/// CR 700.3 + CR 608.2c: Consume "For each opponent, you choose one of their
/// piles." (or the bare "You choose one of their piles."). Returns the
/// remainder and the chooser scope.
fn parse_choose_line(input: &str) -> Option<(&str, PlayerScope)> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case("for each opponent, you choose "),
            tag_no_case("you choose "),
        )),
    )
    .parse(input);
    let (rest, ()) = res.ok()?;
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((tag_no_case("one of their piles"), tag_no_case("one pile"))),
    )
    .parse(rest);
    let (rest, ()) = res.ok()?;
    let rest = rest.trim_start_matches('.').trim_start();
    Some((rest, PlayerScope::Controller))
}

/// Rewrite the sub-effect's primary target filter to `TargetFilter::ParentTarget`
/// so the runtime per-object loop in `effects/separate_piles::apply_pile_effect`
/// can pass each pile object through `targets[0]` and have the standard
/// sacrifice/exile/bounce handler pick it up. Currently only `Effect::Sacrifice`
/// is exercised; extend with new effect arms as new pile-effect shapes ship.
fn rewrite_sub_effect_target_to_parent(effect: &mut Effect) {
    if let Effect::Sacrifice { target, count, .. } = effect {
        // `SeparateIntoPiles` applies this sub-effect once per object in the
        // chosen pile. Keep the sub-effect canonical as "sacrifice this one
        // parent target"; the parsed "all" cardinality belongs to the pile loop.
        *target = TargetFilter::ParentTarget;
        *count = QuantityExpr::Fixed { value: 1 }.into();
    }
}

/// CR 700.3 + CR 701.20a: Parse the "Reveal the top N cards ... An opponent
/// separates ... Put one pile into [zone] and the other into [zone]" shape.
/// Builds for the class: any reveal-top-N → opponent-separates → zone-routing
/// card with a FIXED reveal count (Fact or Fiction, Steam Augury, etc.).
/// `PileSource::RevealedFromLibraryTop { count: u32 }` holds a fixed count, so
/// variable-count members like Epiphany at the Drownyard ("top X cards") are
/// not representable here yet.
fn try_parse_reveal_separate(text: &str, kind: AbilityKind) -> Option<Effect> {
    // Sentence 1: "Reveal the top N cards of your library."
    let (rest, count) = parse_reveal_top_sentence(text)?;
    // Sentence 2: "An opponent separates those cards into two piles." — or the
    // controller separates them and an opponent picks the pile ("… and separate
    // them into two piles. An opponent chooses one of those piles." — Steam
    // Augury; CR 608.2d: the controller picks which opponent chooses).
    let (rest, partition_subject, chooser) = match parse_opponent_separates_sentence(rest) {
        Some((rest, subject)) => (rest, subject, PlayerScope::Controller),
        None => {
            let rest =
                parse_opponent_chooses_pile_sentence(parse_controller_separates_sentence(rest)?)?;
            (
                rest,
                VoterScope::Controller,
                PlayerScope::Opponent {
                    aggregate: AggregateFunction::Max,
                },
            )
        }
    };
    // Sentence 3: "Put one pile into your hand and the other into your graveyard."
    let rest = rest.trim_start();
    let (chosen_zone, unchosen_zone) = parse_pile_disposition_sentence(rest)?;

    // CR 700.3b: Build sub-effects for chosen and unchosen piles.
    // The resolver applies these per-object via `TargetFilter::ParentTarget`.
    let chosen_pile_effect = Box::new(AbilityDefinition::new(
        kind,
        make_change_zone_effect(chosen_zone),
    ));
    let unchosen_pile_effect = Some(Box::new(AbilityDefinition::new(
        kind,
        make_unchosen_pile_effect(unchosen_zone),
    )));

    Some(Effect::SeparateIntoPiles {
        partition_subject,
        // CR 700.3: revealed cards are the objects being separated —
        // no battlefield filter applies.
        object_filter: TargetFilter::Any,
        chooser,
        chosen_pile_effect,
        pile_source: PileSource::RevealedFromLibraryTop { count },
        unchosen_pile_effect,
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Subject,
    })
}

/// Parse "Reveal the top N cards of your library." — returns remainder and count.
fn parse_reveal_top_sentence(input: &str) -> Option<(&str, u32)> {
    // CR 701.20a: "Reveal" is a keyword action.
    let res: nom::IResult<&str, &str, OracleError<'_>> =
        tag_no_case("reveal the top ").parse(input);
    let (rest, _) = res.ok()?;
    // Parse the count ("five", "7", etc.) using the shared number combinator.
    let (rest, count) = parse_number(rest).ok()?;
    // Consume " cards of your library" (with optional plural).
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case(" cards of your library"),
            tag_no_case(" card of your library"),
        )),
    )
    .parse(rest);
    let (rest, ()) = res.ok()?;
    // "… of your library and separate them into two piles" joins the partition
    // to the reveal in one sentence (Steam Augury).
    let res: nom::IResult<&str, Option<&str>, OracleError<'_>> =
        opt(tag_no_case(" and")).parse(rest);
    let (rest, _) = res.ok()?;
    let rest = rest.trim_start_matches('.').trim_start();
    Some((rest, count))
}

/// Parse "An opponent separates those cards into two piles." — returns remainder
/// and the `VoterScope` for the partitioner.
fn parse_opponent_separates_sentence(input: &str) -> Option<(&str, VoterScope)> {
    // CR 700.3a: "An opponent" or "target opponent" separates.
    let res: nom::IResult<&str, VoterScope, OracleError<'_>> = alt((
        value(
            VoterScope::AnOpponent,
            tag_no_case("an opponent separates "),
        ),
        value(
            VoterScope::AnOpponent,
            tag_no_case("target opponent separates "),
        ),
    ))
    .parse(input);
    let (rest, scope) = res.ok()?;
    // Consume "those cards into two piles" or "them into two piles".
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case("those cards into two piles"),
            tag_no_case("them into two piles"),
        )),
    )
    .parse(rest);
    let (rest, ()) = res.ok()?;
    let rest = rest.trim_start_matches('.').trim_start();
    Some((rest, scope))
}

/// Parse "Put one pile into your hand and the other into your graveyard." —
/// returns (chosen_zone, unchosen_zone). Also accepts "the rest" and handles
/// both zone orderings. `None` for the unchosen zone is "on the bottom of your
/// library in any order" (Fork, MagicFinder: Jace, Architect of Thought −2).
fn parse_pile_disposition_sentence(input: &str) -> Option<(Zone, Option<Zone>)> {
    // CR 700.3 + card text: the pile the controller selects is put into their
    // chosen zone (hand), the unchosen pile into the other named zone.
    // "Put that pile …" names the pile just chosen ("An opponent chooses one of
    // those piles. Put that pile into your hand …" — Split the Spoils).
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case("put one pile into your "),
            tag_no_case("put that pile into your "),
        )),
    )
    .parse(input);
    let (rest, ()) = res.ok()?;
    let (rest, chosen_zone) = parse_zone_name(rest)?;
    // Consume the independently varying unchosen-pile reference and prefix.
    let res: nom::IResult<&str, (), OracleError<'_>> = value((), tag_no_case(" and ")).parse(rest);
    let (rest, ()) = res.ok()?;
    let res: nom::IResult<&str, (), OracleError<'_>> =
        value((), alt((tag_no_case("the other"), tag_no_case("the rest")))).parse(rest);
    let (rest, ()) = res.ok()?;
    let res: nom::IResult<&str, Option<Zone>, OracleError<'_>> = alt((
        value(
            None,
            tag_no_case(" on the bottom of your library in any order"),
        ),
        value(Some(Zone::Hand), tag_no_case(" into your hand")),
        value(Some(Zone::Graveyard), tag_no_case(" into your graveyard")),
        value(Some(Zone::Library), tag_no_case(" into your library")),
        value(Some(Zone::Exile), tag_no_case(" into your exile")),
    ))
    .parse(rest);
    let (rest, unchosen_zone) = res.ok()?;
    // Only allow optional trailing period/whitespace then EOF; reject any
    // remaining rules text so cards with riders are not marked supported.
    let rest = rest.trim_start_matches('.');
    let rest = rest.trim();
    if !rest.is_empty() {
        return None;
    }
    Some((chosen_zone, unchosen_zone))
}

/// Parse a zone name from Oracle text ("hand", "graveyard", "library").
fn parse_zone_name(input: &str) -> Option<(&str, Zone)> {
    let res: nom::IResult<&str, Zone, OracleError<'_>> = alt((
        value(Zone::Hand, tag_no_case("hand")),
        value(Zone::Graveyard, tag_no_case("graveyard")),
        value(Zone::Library, tag_no_case("library")),
        value(Zone::Exile, tag_no_case("exile")),
    ))
    .parse(input);
    res.ok()
}

/// The unchosen pile's per-card effect: a move to `zone`, or (`None`) "on the
/// bottom of your library in any order". Fork (MagicFinder) — CR 401.4: Jace,
/// Architect of Thought −2. Limit: the sub-effect runs once per card, so the
/// cards go to the bottom one at a time in pile order; the controller does not
/// choose that order.
fn make_unchosen_pile_effect(zone: Option<Zone>) -> Effect {
    match zone {
        Some(zone) => make_change_zone_effect(zone),
        None => Effect::PutAtLibraryPosition {
            target: TargetFilter::ParentTarget,
            count: QuantityExpr::Fixed { value: 1 },
            position: LibraryPosition::Bottom,
            arranger: None,
        },
    }
}

/// Build a minimal `Effect::ChangeZone` for pile sub-effects. The target is
/// `ParentTarget` because the runtime resolver applies this per-object.
fn make_change_zone_effect(destination: Zone) -> Effect {
    Effect::ChangeZone {
        actor: crate::types::ability::LibraryInstructionActor::Controller,
        library_shuffle: Default::default(),
        origin: None,
        destination,
        target: TargetFilter::ParentTarget,
        owner_library: false,
        enter_transformed: false,
        enters_under: None,
        enter_tapped: EtbTapState::Unspecified,
        enters_attacking: false,
        up_to: false,
        enter_with_counters: vec![],
        conditional_enter_with_counters: vec![],
        face_down_profile: None,
        enters_modified_if: None,
    }
}

/// CR 700.3 + CR 608.2c: Mid-chain pile-separation recognizer for the
/// "An opponent separates those cards into two piles. Put all cards from
/// the pile of your choice onto the battlefield under your control and
/// the rest into their owners' graveyards." shape (Boneyard Parley).
///
/// Called from the chunk loop in `parse_effect_chain_ir` when a chunk
/// starts with "an opponent separates". Takes the joined text from that
/// chunk onward and returns a synthesized `AbilityDefinition` wrapping
/// `Effect::SeparateIntoPiles { pile_source: ExiledThisWay, .. }`.
pub(crate) fn try_parse_mid_chain_opponent_separates(
    text: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    if let Some(def) = try_parse_controller_separates_exiled(text, kind) {
        return Some(def);
    }
    // Sentence 1: "An opponent separates those cards into two piles."
    let (rest, partition_subject) = parse_opponent_separates_sentence(text)?;
    // Sentence 2: pile disposition — must parse the Boneyard Parley shape
    // ("Put all cards from the pile of your choice onto the battlefield
    // under your control and the rest into their owners' graveyards.")
    // as well as the simpler Fact-or-Fiction-like shapes.
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    // Try the extended disposition (Boneyard Parley shape) first.
    if let Some((chosen_effect, unchosen_effect)) = parse_exiled_pile_disposition(rest, kind) {
        return Some(AbilityDefinition::new(
            kind,
            Effect::SeparateIntoPiles {
                partition_subject,
                object_filter: TargetFilter::Any,
                chooser: PlayerScope::Controller,
                chosen_pile_effect: Box::new(chosen_effect),
                pile_source: PileSource::ExiledThisWay,
                unchosen_pile_effect: Some(Box::new(unchosen_effect)),
                layout: PileLayout::default(),
                partitioner: PilePartitioner::Subject,
            },
        ));
    }
    if let Some(play) = parse_play_from_one_pile(rest, kind) {
        let mut separate = AbilityDefinition::new(
            kind,
            Effect::SeparateIntoPiles {
                partition_subject,
                object_filter: TargetFilter::Any,
                chooser: PlayerScope::Controller,
                chosen_pile_effect: Box::new(AbilityDefinition::new(kind, Effect::NoOp)),
                pile_source: PileSource::ExiledThisWay,
                unchosen_pile_effect: None,
                layout: PileLayout::default(),
                partitioner: PilePartitioner::Subject,
            },
        );
        separate.sub_ability = Some(Box::new(play));
        return Some(separate);
    }
    // Fall back to the standard "Put one pile into your [zone] and the
    // other into your [zone]." disposition (shared with Fact or Fiction).
    if let Some((chosen_zone, unchosen_zone)) = parse_pile_disposition_sentence(rest) {
        let chosen_pile_effect = Box::new(AbilityDefinition::new(
            kind,
            make_change_zone_effect(chosen_zone),
        ));
        let unchosen_pile_effect = Some(Box::new(AbilityDefinition::new(
            kind,
            make_unchosen_pile_effect(unchosen_zone),
        )));
        return Some(AbilityDefinition::new(
            kind,
            Effect::SeparateIntoPiles {
                partition_subject,
                object_filter: TargetFilter::Any,
                chooser: PlayerScope::Controller,
                chosen_pile_effect,
                pile_source: PileSource::ExiledThisWay,
                unchosen_pile_effect,
                layout: PileLayout::default(),
                partitioner: PilePartitioner::Subject,
            },
        ));
    }
    None
}

/// CR 608.2g + CR 305.1: "You may play lands and cast spells from one of those
/// piles. If you cast a spell this way, you cast it without paying its mana cost."
/// (Brilliant Ultimatum) — the pile you choose is played from while the ability
/// resolves, one card at a time; nothing lingers afterwards.
fn parse_play_from_one_pile(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            // The chunks arrive without their connectives.
            tag_no_case("you may play lands "),
            opt(tag_no_case("and ")),
            tag_no_case("cast spells from one of those piles"),
            opt(tag(".")),
            tag(" "),
            tag_no_case("if you cast a spell this way, you cast it without paying its mana cost"),
            opt(tag(".")),
            nom::combinator::eof,
        ),
    )
    .parse(text.trim());
    res.ok()?;
    Some(AbilityDefinition::new(
        kind,
        Effect::CastFromZone {
            target: TargetFilter::ExiledBySource,
            caster: TargetFilter::Controller,
            without_paying_mana_cost: true,
            mode: CardPlayMode::Play,
            cast_transformed: false,
            alt_ability_cost: None,
            constraint: None,
            duration: None,
            driver: CastFromZoneDriver::ResolutionWindow {
                bounds: ResolutionCastWindow::default(),
            },
            mana_spend_permission: None,
            additional_cost: None,
            cast_cost_modifier: None,
        },
    ))
}

/// CR 700.3 + CR 608.2c: does this chain chunk open the controller-partition
/// pile block ("separate them into two piles")? Used by the chunk dispatcher to
/// hand the block to [`try_parse_mid_chain_opponent_separates`].
pub(crate) fn is_controller_separates_head(lower: &str) -> bool {
    parse_controller_separates_sentence(lower).is_some()
}

/// CR 700.3: "separate them into two piles." / "separate those cards into two
/// piles." — the controller is the partitioner. Returns the remainder.
fn parse_controller_separates_sentence(input: &str) -> Option<&str> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case("separate "),
            alt((tag_no_case("them"), tag_no_case("those cards"))),
            tag_no_case(" into two piles"),
        ),
    )
    .parse(input);
    let (rest, ()) = res.ok()?;
    Some(rest.trim_start_matches('.').trim_start())
}

/// CR 700.3 + CR 608.2d: "An opponent chooses one of those piles." after the
/// controller's partition. Chain chunks may arrive with or without their
/// sentence period.
fn parse_opponent_chooses_pile_sentence(input: &str) -> Option<&str> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case("an opponent chooses one of "),
            alt((tag_no_case("those"), tag_no_case("the"))),
            tag_no_case(" piles"),
            opt(tag(".")),
            nom::character::complete::multispace0,
        ),
    )
    .parse(input);
    res.ok().map(|(rest, ())| rest)
}

/// CR 700.3 + CR 608.2c + CR 608.2d: the controller separates the cards this
/// chain exiled and an opponent chooses a pile — "separate them into two piles.
/// An opponent chooses one of those piles. Put that pile into your hand and the
/// other into your graveyard." (Split the Spoils). The chooser is an opponent of
/// the partitioning controller, picked by the controller in multiplayer
/// (`PlayerScope::Opponent` in the chooser position).
fn try_parse_controller_separates_exiled(
    text: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    opponent_chooses_disposed_pile(parse_controller_separates_sentence(text)?, kind)
}

/// "An opponent chooses one of those piles. Put that pile into your <zone> and
/// the other into your <zone>." — the choice and disposition that follow the
/// controller's separation.
fn opponent_chooses_disposed_pile(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let rest = parse_opponent_chooses_pile_sentence(text)?;
    let (chosen_zone, unchosen_zone) = parse_pile_disposition_sentence(rest.trim_start())?;
    Some(AbilityDefinition::new(
        kind,
        Effect::SeparateIntoPiles {
            partition_subject: VoterScope::Controller,
            object_filter: TargetFilter::Any,
            chooser: PlayerScope::Opponent {
                aggregate: AggregateFunction::Max,
            },
            chosen_pile_effect: Box::new(AbilityDefinition::new(
                kind,
                make_change_zone_effect(chosen_zone),
            )),
            pile_source: PileSource::ExiledThisWay,
            unchosen_pile_effect: Some(Box::new(AbilityDefinition::new(
                kind,
                make_unchosen_pile_effect(unchosen_zone),
            ))),
            layout: PileLayout::default(),
            partitioner: PilePartitioner::Subject,
        },
    ))
}

/// CR 700.3 + CR 701.20a + CR 608.2d: "Reveal the top <N> cards of your library and separate
/// them into two piles. An opponent chooses one of those piles. Put that pile into your <zone>
/// and the other into your <zone>." (Intrude on the Mind), or the same after looking at them and separating them into a face-down
/// and a face-up pile (Riddles in the Dark) — the controller partitions the
/// revealed cards and an opponent chooses. The four clauses must be whole; instructions after
/// them are the caller's.
pub(crate) fn try_parse_controller_separates_revealed(
    text: &str,
    kind: AbilityKind,
) -> Option<Effect> {
    let (def, pile_source) = if let Some((rest, count)) = parse_reveal_top_sentence(text) {
        (
            try_parse_controller_separates_exiled(rest, kind)?,
            PileSource::RevealedFromLibraryTop { count },
        )
    } else {
        let (rest, count) = parse_look_and_face_piles_sentence(text)?;
        (
            opponent_chooses_disposed_pile(rest, kind)?,
            PileSource::LookedAtLibraryTop { count },
        )
    };
    match *def.effect {
        Effect::SeparateIntoPiles {
            partition_subject,
            object_filter,
            chooser,
            chosen_pile_effect,
            unchosen_pile_effect,
            layout,
            partitioner,
            ..
        } => Some(Effect::SeparateIntoPiles {
            partition_subject,
            object_filter,
            chooser,
            chosen_pile_effect,
            pile_source,
            unchosen_pile_effect,
            layout,
            partitioner,
        }),
        _ => None,
    }
}

/// CR 700.3 + CR 608.2d + CR 406.3: the pile choice after instructions that
/// exiled cards "in a face-down pile" and "in a face-up pile" (Abstract
/// Performance): "An opponent chooses one of those piles." + "Put that pile
/// into your <zone>." The piles already exist, so there is no partition; the
/// other pile stays in exile for the instructions that follow. The controller
/// picks which opponent chooses (`PlayerScope::Opponent` in the chooser
/// position). Both sentences must be whole.
pub(crate) fn try_parse_faced_piles_choice(
    choice: &str,
    disposition: &str,
    kind: AbilityKind,
) -> Option<Effect> {
    if !parse_opponent_chooses_pile_sentence(choice.trim())?.is_empty() {
        return None;
    }
    // "Put that pile into your hand and the other into your graveyard." (Hostile
    // Negotiations) disposes of both piles.
    if let Some(mut def) = opponent_chooses_disposed_pile(
        &format!(
            "{}. {}",
            choice.trim().trim_end_matches('.'),
            disposition.trim()
        ),
        kind,
    ) {
        if let Effect::SeparateIntoPiles { pile_source, .. } = &mut *def.effect {
            *pile_source = PileSource::ExiledThisWayByFacing;
        }
        return Some(*def.effect);
    }
    let res: nom::IResult<&str, (), OracleError<'_>> =
        value((), tag_no_case("put that pile into your ")).parse(disposition.trim());
    let (rest, ()) = res.ok()?;
    let (rest, zone) = parse_zone_name(rest)?;
    if !rest.trim_start_matches('.').trim().is_empty() {
        return None;
    }
    Some(Effect::SeparateIntoPiles {
        partition_subject: VoterScope::Controller,
        object_filter: TargetFilter::Any,
        chooser: PlayerScope::Opponent {
            aggregate: AggregateFunction::Max,
        },
        chosen_pile_effect: Box::new(AbilityDefinition::new(kind, make_change_zone_effect(zone))),
        pile_source: PileSource::ExiledThisWayByFacing,
        unchosen_pile_effect: None,
        layout: PileLayout::default(),
        partitioner: PilePartitioner::Subject,
    })
}

/// CR 701.20e + CR 700.3: "Look at the top <N> cards of your library and separate
/// them into a face-down pile and a face-up pile." (Riddles in the Dark) —
/// returns the remainder and the count. The two halves may arrive as
/// separate chain chunks joined by a period.
fn parse_look_and_face_piles_sentence(input: &str) -> Option<(&str, u32)> {
    let res: nom::IResult<&str, &str, OracleError<'_>> =
        tag_no_case("look at the top ").parse(input);
    let (rest, _) = res.ok()?;
    let (rest, count) = parse_number(rest).ok()?;
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case(" cards of your library"),
            alt((tag_no_case(" and "), tag(". "))),
            tag_no_case("separate them into a face-down pile and a face-up pile"),
            opt(tag(".")),
            nom::character::complete::multispace0,
        ),
    )
    .parse(rest);
    let (rest, ()) = res.ok()?;
    Some((rest, count))
}

/// CR 700.3 + CR 608.2c + CR 608.2d: "Reveal the top <N> cards of your library and
/// separate them into two piles. An opponent chooses one of those piles. Put a
/// card from the chosen pile into your hand, then put all other cards revealed
/// this way on the bottom of your library in any order." (Truth or Tale). The
/// separation has no disposition of its own: the chosen pile is the population
/// the controller then picks one card from.
pub(crate) fn try_parse_pick_from_chosen_pile(
    text: &str,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let (rest, count) = parse_reveal_top_sentence(text)?;
    let rest = parse_controller_separates_sentence(rest)?;
    let rest = parse_opponent_chooses_pile_sentence(rest)?;
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case("put a card from the chosen pile into your hand"),
            alt((tag_no_case(", then "), tag(". "))),
            tag_no_case(
                "put all other cards revealed this way on the bottom of your library in any order",
            ),
            opt(tag(".")),
            nom::combinator::eof,
        ),
    )
    .parse(rest.trim());
    res.ok()?;

    let mut separate = AbilityDefinition::new(
        kind,
        Effect::SeparateIntoPiles {
            layout: PileLayout::default(),
            partitioner: PilePartitioner::Subject,
            partition_subject: VoterScope::Controller,
            object_filter: TargetFilter::Any,
            chooser: PlayerScope::Opponent {
                aggregate: AggregateFunction::Max,
            },
            chosen_pile_effect: Box::new(AbilityDefinition::new(kind, Effect::NoOp)),
            pile_source: PileSource::RevealedFromLibraryTop { count },
            unchosen_pile_effect: None,
        },
    );
    let mut pick = AbilityDefinition::new(
        kind,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Library,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Controller,
            filter: None,
            chooser: ZoneChoiceChooser::Controller,
            candidate_source: ZoneChoiceCandidateSource::Tracked,
            reciprocal_role: None,
            gather_role: None,
            up_to: false,
            selection: CardSelectionMode::Chosen,
            constraint: None,
        },
    );
    let mut take = AbilityDefinition::new(kind, make_change_zone_effect(Zone::Hand));
    // CR 401.4: the other revealed cards are the ones still in the library.
    let mut rest_to_bottom = AbilityDefinition::new(
        kind,
        Effect::ChangeZoneAll {
            actor: crate::types::ability::LibraryInstructionActor::Controller,
            origin: Some(Zone::Library),
            destination: Zone::Library,
            target: TargetFilter::LastRevealed,
            enters_under: None,
            enter_tapped: EtbTapState::Unspecified,
            enters_attacking: false,
            enter_with_counters: vec![],
            conditional_enter_with_counters: vec![],
            face_down_profile: None,
            library_position: Some(LibraryPosition::Bottom),
            library_shuffle: Default::default(),
            random_order: false,
            host_restriction: None,
        },
    );
    rest_to_bottom.sub_link = SubAbilityLink::SequentialSibling;
    take.sub_ability = Some(Box::new(rest_to_bottom));
    pick.sub_ability = Some(Box::new(take));
    separate.sub_ability = Some(Box::new(pick));
    Some(separate)
}

/// CR 700.3 + CR 701.20e + CR 406.3: "Look at the cards in each pile, then turn a
/// pile of your choice face up." (Hostile Negotiations) — the controller looks at
/// both piles this ability exiled face down, one after the other, and picks the
/// one to turn face up. `first_pile` is the number of cards the first exile
/// instruction put into its pile.
pub(crate) fn try_parse_turn_a_pile_face_up(
    text: &str,
    first_pile: u32,
    kind: AbilityKind,
) -> Option<AbilityDefinition> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case("look at the cards in each pile, then turn a pile of your choice face up"),
            opt(tag(".")),
            nom::combinator::eof,
        ),
    )
    .parse(text.trim());
    res.ok()?;
    Some(AbilityDefinition::new(
        kind,
        Effect::SeparateIntoPiles {
            layout: PileLayout::default(),
            partitioner: PilePartitioner::Subject,
            partition_subject: VoterScope::Controller,
            object_filter: TargetFilter::Any,
            chooser: PlayerScope::Controller,
            chosen_pile_effect: Box::new(AbilityDefinition::new(
                kind,
                Effect::TurnFaceUp {
                    target: TargetFilter::ParentTarget,
                },
            )),
            pile_source: PileSource::ExiledThisWayInOrder { first_pile },
            unchosen_pile_effect: None,
        },
    ))
}

/// CR 701.20e + CR 406.3 + CR 608.2c: "Look at the cards in the other pile."
/// after a faced pile choice — the controller looks at the cards still exiled
/// by this source (the other pile; the chosen one has left exile), which also
/// lets them cast a face-down one (CR 406.3b).
pub(crate) fn try_parse_look_at_other_pile(text: &str) -> Option<Effect> {
    use crate::types::ability::CardDisclosure;
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        (
            tag_no_case("look at the cards in the other pile"),
            opt(tag(".")),
        ),
    )
    .parse(text.trim());
    let (rest, ()) = res.ok()?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some(Effect::Reveal {
        target: TargetFilter::ExiledBySource,
        disclosure: CardDisclosure::Look,
    })
}

/// CR 700.3 + CR 608.2c: Parse the Boneyard Parley disposition:
/// "Put all cards from the pile of your choice onto the battlefield under
/// your control and the rest into their owners' graveyards."
///
/// Returns (chosen_pile_effect, unchosen_pile_effect) as `AbilityDefinition`s.
fn parse_exiled_pile_disposition(
    input: &str,
    kind: AbilityKind,
) -> Option<(AbilityDefinition, AbilityDefinition)> {
    // "Put all cards from the pile of your choice onto the battlefield
    //  under your control and the rest into their owners' graveyards."
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case("put all cards from the pile of your choice "),
            tag_no_case("put the cards in the pile of your choice "),
            tag_no_case("put the pile of your choice "),
        )),
    )
    .parse(input);
    let (rest, ()) = res.ok()?;

    // Parse chosen destination directly to (Zone, Option<ControllerRef>).
    let res: nom::IResult<&str, (Zone, Option<ControllerRef>), OracleError<'_>> = alt((
        value(
            (Zone::Battlefield, Some(ControllerRef::You)),
            tag_no_case("onto the battlefield under your control"),
        ),
        value((Zone::Hand, None), tag_no_case("into your hand")),
        value((Zone::Graveyard, None), tag_no_case("into your graveyard")),
    ))
    .parse(rest);
    let (rest, (chosen_zone, chosen_enters_under)) = res.ok()?;

    // Consume " and the rest " or " and put the rest "
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case(" and the rest "),
            tag_no_case(" and put the rest "),
            tag_no_case(". put the rest "),
        )),
    )
    .parse(rest);
    let (rest, ()) = res.ok()?;

    // Parse unchosen destination.
    let res: nom::IResult<&str, Zone, OracleError<'_>> = alt((
        value(
            Zone::Graveyard,
            tag_no_case("into their owners' graveyards"),
        ),
        value(Zone::Graveyard, tag_no_case("into their owner's graveyard")),
        value(Zone::Graveyard, tag_no_case("into your graveyard")),
        value(Zone::Hand, tag_no_case("into your hand")),
        value(Zone::Exile, tag_no_case("into exile")),
    ))
    .parse(rest);
    let (rest, unchosen_zone) = res.ok()?;

    // Only allow trailing period/whitespace.
    let rest = rest.trim_start_matches('.');
    let rest = rest.trim();
    if !rest.is_empty() {
        return None;
    }

    // Build chosen pile sub-effect.
    let chosen_effect = AbilityDefinition::new(
        kind,
        Effect::ChangeZone {
            actor: crate::types::ability::LibraryInstructionActor::Controller,
            library_shuffle: Default::default(),
            origin: None,
            destination: chosen_zone,
            target: TargetFilter::ParentTarget,
            owner_library: false,
            enter_transformed: false,
            enters_under: chosen_enters_under,
            enter_tapped: EtbTapState::Unspecified,
            enters_attacking: false,
            up_to: false,
            enter_with_counters: vec![],
            conditional_enter_with_counters: vec![],
            face_down_profile: None,
            enters_modified_if: None,
        },
    );

    // Build unchosen pile sub-effect.
    let unchosen_effect = AbilityDefinition::new(kind, make_change_zone_effect(unchosen_zone));

    Some((chosen_effect, unchosen_effect))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CR 700.3a: "each player separates ... into N piles. Then each player
    /// chooses one of their piles at random and <verb> those permanents" —
    /// the printed pile count and the random pick reach the layout; the
    /// population and the disposition are read, not fixed.
    #[test]
    fn each_player_separates_into_n_piles_picked_at_random() {
        for (text, count, filter) in [
            (
                "Starting with you, each player separates all permanents they control into three piles. Then each player chooses one of their piles at random and sacrifices those permanents.",
                3,
                TypeFilter::Permanent,
            ),
            (
                "Each player separates all creatures they control into four piles. Then each player chooses one of their piles at random and sacrifices those creatures.",
                4,
                TypeFilter::Creature,
            ),
        ] {
            let Some(Effect::SeparateIntoPiles {
                partition_subject,
                object_filter,
                chosen_pile_effect,
                layout,
                ..
            }) = try_parse_each_player_separate_pick_at_random(text, AbilityKind::Spell)
            else {
                panic!("{text:?} must parse");
            };
            assert_eq!(partition_subject, VoterScope::AllPlayers, "{text:?}");
            assert_eq!(
                object_filter,
                TargetFilter::Typed(TypedFilter::new(filter)),
                "{text:?}"
            );
            assert_eq!(
                layout,
                PileLayout {
                    count,
                    pick: PilePick::AtRandom
                },
                "{text:?}"
            );
            assert!(
                matches!(
                    &*chosen_pile_effect.effect,
                    Effect::Sacrifice {
                        target: TargetFilter::ParentTarget,
                        ..
                    }
                ),
                "{text:?}"
            );
        }
        // A pick that is not random, or a single pile, is not this shape.
        for declined in [
            "Each player separates all permanents they control into three piles. Then each player chooses one of their piles and sacrifices those permanents.",
            "Each player separates all permanents they control into one piles. Then each player chooses one of their piles at random and sacrifices those permanents.",
        ] {
            assert!(
                try_parse_each_player_separate_pick_at_random(declined, AbilityKind::Spell)
                    .is_none(),
                "{declined:?}"
            );
        }
    }

    /// CR 700.3 + CR 608.2c + CR 508.1c / CR 509.1b: the controller separates
    /// the creatures "that player" (the trigger's player, or each defending
    /// player) controls, that player picks a pile, and the creatures outside
    /// the chosen piles can't attack or block this turn. The chooser must be
    /// named exactly once ("and that player chooses one" with "the chosen
    /// pile(s)", or "the pile of their choice" alone); otherwise it declines.
    #[test]
    fn controller_separates_that_players_creatures_and_restricts_combat() {
        for (text, subject, mode) in [
            (
                "Separate all creatures that player controls into two piles. Only creatures in the pile of their choice can attack this turn.",
                VoterScope::ScopedPlayer,
                StaticMode::CantAttack,
            ),
            (
                "For each defending player, separate all creatures that player controls into two piles and that player chooses one. Only creatures in the chosen piles can block this turn.",
                VoterScope::EachOpponent,
                StaticMode::CantBlock,
            ),
        ] {
            let Some((
                Effect::SeparateIntoPiles {
                    partition_subject,
                    chooser,
                    chosen_pile_effect,
                    pile_source,
                    unchosen_pile_effect,
                    partitioner,
                    ..
                },
                then,
            )) = try_parse_pile_choice_restricts_combat(text, AbilityKind::Spell)
            else {
                panic!("{text:?} must parse");
            };
            assert_eq!(partition_subject, subject, "{text:?}");
            assert_eq!(chooser, PlayerScope::ScopedPlayer, "{text:?}");
            assert_eq!(partitioner, PilePartitioner::Controller, "{text:?}");
            assert_eq!(pile_source, PileSource::Battlefield, "{text:?}");
            assert!(matches!(*chosen_pile_effect.effect, Effect::NoOp), "{text:?}");
            assert!(unchosen_pile_effect.is_none(), "{text:?}");
            let Effect::GenericEffect {
                static_abilities,
                duration,
                ..
            } = &*then.effect
            else {
                panic!("{text:?}: {:?}", then.effect);
            };
            assert_eq!(*duration, Some(Duration::UntilEndOfTurn), "{text:?}");
            let [restriction] = static_abilities.as_slice() else {
                panic!("{text:?}: {static_abilities:?}");
            };
            assert_eq!(restriction.mode, mode, "{text:?}");
            let Some(TargetFilter::Typed(affected)) = &restriction.affected else {
                panic!("{text:?}: {:?}", restriction.affected);
            };
            assert!(affected.properties.contains(&FilterProp::Not {
                prop: Box::new(FilterProp::InTrackedSet {
                    id: TrackedSetId(0)
                }),
            }));
        }
        for text in [
            // The chooser named twice, or not at all.
            "Separate all creatures that player controls into two piles and that player chooses one. Only creatures in the pile of their choice can attack this turn.",
            "Separate all creatures that player controls into two piles. Only creatures in the chosen pile can attack this turn.",
            // Another instruction after the restriction.
            "Separate all creatures that player controls into two piles. Only creatures in the pile of their choice can attack this turn. Draw a card.",
        ] {
            assert!(
                try_parse_pile_choice_restricts_combat(text, AbilityKind::Spell).is_none(),
                "{text:?}"
            );
        }
    }

    /// CR 404.1 + CR 700.3 + CR 608.2d: the caster separates the cards of a
    /// type in their graveyard; "the pile of <chooser>'s choice" picks the
    /// pile the first move acts on and "the other" goes where the second move
    /// says. The population, chooser and both destinations are read.
    #[test]
    fn controller_separates_graveyard_cards_and_moves_each_pile() {
        let opponent = PlayerScope::Opponent {
            aggregate: AggregateFunction::Max,
        };
        for (text, filter, chooser, chosen, other) in [
            (
                "Separate all creature cards in your graveyard into two piles. Exile the pile of an opponent's choice and return the other to the battlefield.",
                TypeFilter::Creature,
                opponent.clone(),
                Zone::Exile,
                Zone::Battlefield,
            ),
            (
                "Separate all land cards in your graveyard into two piles. Return the pile of your choice to your hand and exile the rest.",
                TypeFilter::Land,
                PlayerScope::Controller,
                Zone::Hand,
                Zone::Exile,
            ),
        ] {
            let Some(Effect::SeparateIntoPiles {
                partition_subject,
                object_filter,
                chooser: parsed_chooser,
                chosen_pile_effect,
                pile_source,
                unchosen_pile_effect,
                ..
            }) = try_parse_controller_separates_graveyard(text, AbilityKind::Spell)
            else {
                panic!("{text:?} must parse");
            };
            assert_eq!(partition_subject, VoterScope::Controller, "{text:?}");
            assert_eq!(pile_source, PileSource::Graveyard, "{text:?}");
            assert_eq!(parsed_chooser, chooser, "{text:?}");
            let TargetFilter::Typed(typed) = &object_filter else {
                panic!("{text:?}: {object_filter:?}");
            };
            assert!(typed.type_filters.contains(&filter), "{text:?}: {typed:?}");
            let destination = |def: &AbilityDefinition| match &*def.effect {
                Effect::ChangeZone {
                    destination,
                    target: TargetFilter::ParentTarget,
                    ..
                } => *destination,
                other => panic!("{text:?}: {other:?}"),
            };
            assert_eq!(destination(&chosen_pile_effect), chosen, "{text:?}");
            assert_eq!(
                destination(unchosen_pile_effect.as_deref().expect("the other pile moves")),
                other,
                "{text:?}"
            );
        }
        // A rider after the moves, or a pile not picked by a player, is not
        // this shape.
        for declined in [
            "Separate all creature cards in your graveyard into two piles. Exile the pile of an opponent's choice and return the other to the battlefield. Draw a card.",
            "Separate all creature cards in your graveyard into two piles. Exile one pile and return the other to the battlefield.",
        ] {
            assert!(
                try_parse_controller_separates_graveyard(declined, AbilityKind::Spell).is_none(),
                "{declined:?}"
            );
        }
    }

    #[test]
    fn creatures_they_control_marker() {
        for head in ["the creatures", "creatures"] {
            assert_eq!(
                consume_creatures_they_control(&format!("{head} they control into two piles")),
                Some("into two piles"),
                "{head:?}"
            );
            for declined in [
                "you control",
                "that player controls",
                "controlled by that player",
                "the chosen player controls",
            ] {
                assert_eq!(
                    consume_creatures_they_control(&format!("{head} {declined} into two piles")),
                    None,
                    "{head:?} {declined:?}"
                );
            }
        }
    }

    /// The pile line keeps its original case, so a capitalized controller phrase
    /// is consumed exactly as its lowercase spelling is.
    #[test]
    fn creatures_they_control_marker_mixed_case() {
        for head in ["The Creatures", "Creatures"] {
            assert_eq!(
                consume_creatures_they_control(&format!("{head} They Control into two piles")),
                Some("into two piles"),
                "{head:?}"
            );
        }
    }

    /// CR 700.3: Make-an-Example body parses to a single
    /// `Effect::SeparateIntoPiles` with `EachOpponent` partition,
    /// `Controller` chooser, and a Sacrifice sub-effect.
    #[test]
    fn parses_make_an_example_body() {
        let text = "Each opponent separates the creatures they control into two piles. \
                    For each opponent, you choose one of their piles. \
                    Each opponent sacrifices the creatures in their chosen pile.";
        let pile = parse_separate_into_piles_ir(text, AbilityKind::Spell, &ParseContext::default())
            .expect("Make an Example body parses");
        let chain = pile.effect_chain(AbilityKind::Spell);
        match &chain.clauses[0].parsed.effect {
            Effect::SeparateIntoPiles {
                partition_subject,
                chooser,
                chosen_pile_effect,
                ..
            } => {
                assert!(matches!(partition_subject, VoterScope::EachOpponent));
                assert!(matches!(chooser, PlayerScope::Controller));
                assert!(
                    matches!(*chosen_pile_effect.effect, Effect::Sacrifice { .. }),
                    "expected Sacrifice sub-effect, got {:?}",
                    chosen_pile_effect.effect
                );
            }
            other => panic!("expected SeparateIntoPiles, got {other:?}"),
        }
    }

    /// CR 700.3 + CR 701.20a: Fact or Fiction Oracle text parses to a
    /// `SeparateIntoPiles` with `RevealedFromLibraryTop { count: 5 }`,
    /// `AnOpponent` partition, `Controller` chooser, ChangeZone(Hand)
    /// chosen sub-effect, and ChangeZone(Graveyard) unchosen sub-effect.
    #[test]
    fn parses_fact_or_fiction_body() {
        let text = "Reveal the top five cards of your library. \
                    An opponent separates those cards into two piles. \
                    Put one pile into your hand and the other into your graveyard.";
        let pile = parse_separate_into_piles_ir(text, AbilityKind::Spell, &ParseContext::default())
            .expect("Fact or Fiction body parses");
        let chain = pile.effect_chain(AbilityKind::Spell);
        match &chain.clauses[0].parsed.effect {
            Effect::SeparateIntoPiles {
                partition_subject,
                chooser,
                chosen_pile_effect,
                pile_source,
                unchosen_pile_effect,
                ..
            } => {
                assert!(
                    matches!(partition_subject, VoterScope::AnOpponent),
                    "expected AnOpponent, got {partition_subject:?}"
                );
                assert!(matches!(chooser, PlayerScope::Controller));
                assert!(
                    matches!(pile_source, PileSource::RevealedFromLibraryTop { count: 5 }),
                    "expected RevealedFromLibraryTop {{ count: 5 }}, got {pile_source:?}"
                );
                assert!(
                    matches!(
                        &*chosen_pile_effect.effect,
                        Effect::ChangeZone {
                            destination: Zone::Hand,
                            target: TargetFilter::ParentTarget,
                            ..
                        }
                    ),
                    "expected ChangeZone to Hand, got {:?}",
                    chosen_pile_effect.effect
                );
                let unchosen = unchosen_pile_effect
                    .as_ref()
                    .expect("unchosen_pile_effect should be Some");
                assert!(
                    matches!(
                        &*unchosen.effect,
                        Effect::ChangeZone {
                            destination: Zone::Graveyard,
                            target: TargetFilter::ParentTarget,
                            ..
                        }
                    ),
                    "expected ChangeZone to Graveyard, got {:?}",
                    unchosen.effect
                );
            }
            other => panic!("expected SeparateIntoPiles, got {other:?}"),
        }
    }

    #[test]
    fn parses_the_rest_pile_disposition_sibling() {
        let result = parse_pile_disposition_sentence(
            "Put one pile into your hand and the rest into your graveyard.",
        );
        assert_eq!(result, Some((Zone::Hand, Some(Zone::Graveyard))));
    }

    #[test]
    fn rejects_trailing_pile_disposition_rider() {
        let rider_free = "Put one pile into your hand and the other into your graveyard.";
        assert_eq!(
            parse_pile_disposition_sentence(rider_free),
            Some((Zone::Hand, Some(Zone::Graveyard)))
        );

        let with_rider = "Put one pile into your hand and the other into your graveyard. \
                          Then shuffle your graveyard into your library.";
        assert!(parse_pile_disposition_sentence(with_rider).is_none());
    }

    /// Non-matching body returns None — the dispatcher must fall back to
    /// generic chain parsing.
    #[test]
    fn rejects_non_pile_body() {
        let text = "Destroy target creature. Draw a card.";
        assert!(
            parse_separate_into_piles_ir(text, AbilityKind::Spell, &ParseContext::default())
                .is_none()
        );
    }

    /// CR 700.3 + CR 608.2c: Boneyard Parley mid-chain shape parses to
    /// `SeparateIntoPiles` with `ExiledThisWay` source, battlefield chosen
    /// destination (under your control), and graveyard unchosen destination.
    /// CR 700.3 + CR 608.2d: the controller separates the exiled cards and an
    /// opponent chooses a pile (Split the Spoils).
    #[test]
    fn parses_controller_separates_exiled_opponent_chooses() {
        let text = "Exile up to five target permanent cards from your graveyard and \
                    separate them into two piles. An opponent chooses one of those piles. \
                    Put that pile into your hand and the other into your graveyard.";
        let def = crate::parser::oracle_effect::parse_effect_chain(text, AbilityKind::Spell);
        let pile = def
            .sub_ability
            .as_ref()
            .expect("pile clause follows the exile");
        assert!(
            pile.sub_ability.is_none(),
            "the pile block is one clause: {pile:?}"
        );
        let Effect::SeparateIntoPiles {
            partition_subject,
            chooser,
            chosen_pile_effect,
            pile_source,
            unchosen_pile_effect,
            ..
        } = &*pile.effect
        else {
            panic!("expected SeparateIntoPiles, got {:?}", pile.effect);
        };
        assert_eq!(*partition_subject, VoterScope::Controller);
        assert!(matches!(chooser, PlayerScope::Opponent { .. }));
        assert_eq!(*pile_source, PileSource::ExiledThisWay);
        assert!(matches!(
            &*chosen_pile_effect.effect,
            Effect::ChangeZone {
                destination: Zone::Hand,
                ..
            }
        ));
        assert!(matches!(
            &*unchosen_pile_effect.as_ref().unwrap().effect,
            Effect::ChangeZone {
                destination: Zone::Graveyard,
                ..
            }
        ));
        assert!(is_controller_separates_head(
            "separate those cards into two piles."
        ));
        assert!(!is_controller_separates_head(
            "an opponent separates them into two piles."
        ));
    }

    #[test]
    fn parses_boneyard_parley_mid_chain() {
        let text = "An opponent separates those cards into two piles. \
                    Put all cards from the pile of your choice onto the battlefield \
                    under your control and the rest into their owners' graveyards.";
        let def = try_parse_mid_chain_opponent_separates(text, AbilityKind::Spell)
            .expect("Boneyard Parley mid-chain parses");
        match &*def.effect {
            Effect::SeparateIntoPiles {
                partition_subject,
                chooser,
                chosen_pile_effect,
                pile_source,
                unchosen_pile_effect,
                ..
            } => {
                assert!(
                    matches!(partition_subject, VoterScope::AnOpponent),
                    "expected AnOpponent, got {partition_subject:?}"
                );
                assert!(matches!(chooser, PlayerScope::Controller));
                assert!(
                    matches!(pile_source, PileSource::ExiledThisWay),
                    "expected ExiledThisWay, got {pile_source:?}"
                );
                assert!(
                    matches!(
                        &*chosen_pile_effect.effect,
                        Effect::ChangeZone {
                            destination: Zone::Battlefield,
                            target: TargetFilter::ParentTarget,
                            enters_under: Some(ControllerRef::You),
                            ..
                        }
                    ),
                    "expected ChangeZone to Battlefield under your control, got {:?}",
                    chosen_pile_effect.effect
                );
                let unchosen = unchosen_pile_effect
                    .as_ref()
                    .expect("unchosen_pile_effect should be Some");
                assert!(
                    matches!(
                        &*unchosen.effect,
                        Effect::ChangeZone {
                            destination: Zone::Graveyard,
                            target: TargetFilter::ParentTarget,
                            ..
                        }
                    ),
                    "expected ChangeZone to Graveyard, got {:?}",
                    unchosen.effect
                );
            }
            other => panic!("expected SeparateIntoPiles, got {other:?}"),
        }
    }

    /// Mid-chain parser returns None for non-matching text.
    #[test]
    fn mid_chain_rejects_non_matching() {
        let text = "Destroy target creature.";
        assert!(try_parse_mid_chain_opponent_separates(text, AbilityKind::Spell).is_none());
    }
}

#[cfg(test)]
mod parent_controller_population_tests {
    use super::*;
    use crate::types::ability::FilterProp;

    #[test]
    fn chosen_pile_parent_controller_population_keeps_permission_disabled() {
        for population in [
            "each creature",
            "each other creature with the same controller",
        ] {
            let text = format!("Each opponent separates the creatures they control into two piles. For each opponent, you choose one of their piles. ~ deals 2 damage to target creature and 1 damage to {population}.");
            let pile =
                parse_separate_into_piles_ir(&text, AbilityKind::Spell, &ParseContext::default())
                    .expect("partition's trailing-body entry");
            let chain = pile.effect_chain(AbilityKind::Spell);
            let Effect::SeparateIntoPiles {
                chosen_pile_effect, ..
            } = &chain.clauses[0].parsed.effect
            else {
                panic!("{chain:?}");
            };
            let tail = chosen_pile_effect
                .sub_ability
                .as_deref()
                .expect("population");
            let Effect::DamageAll {
                target: TargetFilter::Typed(filter),
                ..
            } = tail.effect.as_ref()
            else {
                panic!("{tail:?}");
            };
            assert_eq!(filter.type_filters, vec![TypeFilter::Creature]);
            assert_ne!(
                filter.controller,
                Some(ControllerRef::ParentTargetController)
            );
            assert!(!filter.properties.iter().any(|property| matches!(
                property, FilterProp::DistinctFrom { reference }
                    if reference.as_ref() == &TargetFilter::ParentTarget
            )));
        }
    }

    /// CR 700.3 + CR 608.2c: the imperative target-player pile form — the
    /// instruction names the pile "of that player's choice" and a rider
    /// sentence folds into its per-member form; the Liliana −6 sentence and a
    /// pile with no instruction stay outside it.
    #[test]
    fn target_player_chosen_pile_instruction_lowers_to_its_member_form() {
        let parsed = parse_target_player_chosen_pile_instruction(
            "Destroy all creatures in the pile of that player's choice. They can't be regenerated.",
            AbilityKind::Spell,
        )
        .expect("the destroy instruction acts on the chosen pile");
        assert!(matches!(
            parsed.effect.as_ref(),
            Effect::Destroy {
                target: TargetFilter::ParentTarget,
                cant_regenerate: true,
            }
        ));
        let plain = parse_target_player_chosen_pile_instruction(
            "Tap all creatures in the pile of that player's choice.",
            AbilityKind::Spell,
        )
        .expect("a rider is optional");
        assert!(matches!(
            plain.effect.as_ref(),
            Effect::SetTapState {
                target: TargetFilter::ParentTarget,
                scope: EffectScope::Single,
                ..
            }
        ));
        assert!(parse_target_player_chosen_pile_instruction(
            "That player sacrifices all permanents in the pile of their choice.",
            AbilityKind::Spell,
        )
        .is_none());
    }
}
