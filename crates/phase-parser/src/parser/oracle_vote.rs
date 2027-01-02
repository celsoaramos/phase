//! CR 701.38 + CR 207.2c: Council's-dilemma / Will-of-the-Council voting parser.
//!
//! This module owns recognition of the full vote effect block:
//!
//! ```text
//! starting with you, each player votes for <choice-a> or <choice-b>.
//! For each <choice-a> vote, <effect-a>.
//! For each <choice-b> vote, <effect-b>.
//! ```
//!
//! Output: a synthesized `Effect::Vote` whose `per_choice_effect` slots carry
//! the parsed sub-effects in `choices` declaration order.
//!
//! Architectural rules:
//! * Nom combinators for ALL dispatch — never `find` / `contains` / `split_once`.
//! * Builds for the *class* of cards (every Will-of-the-Council / Council's-
//!   dilemma vote with two-or-more named choices), not just Tivit.
//! * The detector is pure: given vote text, it returns the synthesized
//!   `AbilityDefinition`. Failure to match returns `None`, leaving the caller
//!   free to fall back to the standard chain parser.

use crate::parser::oracle_nom::error::{oracle_err, OracleError, OracleResult};
use crate::parser::oracle_nom::primitives::{
    parse_number, scan_at_word_boundaries, scan_preceded, scan_split_at_phrase,
};
use nom::branch::alt;
use nom::bytes::complete::{tag, tag_no_case, take_until, take_while1};
use nom::character::complete::satisfy;
use nom::combinator::{all_consuming, map, not, opt, recognize, success, value, verify};
use nom::multi::separated_list1;
use nom::sequence::{delimited, preceded, terminated};
use nom::Parser;

use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, BallotObligation, ChoiceType, Comparator,
    ContinuousModification, ControllerRef, Duration, Effect, PlayerFilter, QuantityExpr,
    QuantityRef, StaticDefinition, TargetFilter, TieResolution, VotePlayerEligibility, VoteSubject,
    VoteTally, VoteVisibility, VoterScope,
};
use crate::types::keywords::Keyword;
use crate::types::zones::{EtbTapState, Zone};

// CR 701.38a: vote results are effects of the enclosing spell/ability, not
// independent ability bodies. All result-body entries retain the nested default,
// including when a helper strips a tally or distributes a shared player subject.
#[cfg(test)]
use super::oracle_effect::parse_effect_chain_with_context;
use super::oracle_effect::{
    parse_effect_chain_with_context_and_provenance, strip_trailing_duration,
};
use super::oracle_ir::context::ParseContext;
use super::oracle_ir::history_provenance::{InstructionStep, Lowered, PendingHistory};
use super::oracle_ir::trigger::VoteIr;
use super::oracle_keyword::parse_granted_keyword_fragment;
use super::oracle_target::{parse_target, parse_target_with_ctx};
use super::oracle_util::SELF_REF_TYPE_PHRASES;

/// Detect and parse the entire Council's-dilemma vote block into typed trigger
/// IR. The vote's per-choice sub-effects remain independently lowered payloads;
/// the root ballot and optional pre-ballot random choice stay typed until
/// trigger lowering.
///
/// The input is the trigger/effect *body* text — i.e., what comes after
/// "Whenever ~ enters or deals combat damage to a player, ". The "starting
/// with you, " prefix is consumed here (kept inside this module so chain-level
/// stripping in `parse_effect_chain_ir` doesn't interfere).
pub(crate) fn parse_vote_block_ir(
    text: &str,
    kind: AbilityKind,
    ctx: &ParseContext,
) -> Option<VoteIr> {
    match parse_vote_target_preamble(text) {
        Some((rest, target)) => parse_vote_block_body_ir(rest, kind, ctx)
            .map(|vote| vote.with_target_preamble(target).with_source(text)),
        // CR 115.1 + CR 601.2c: "You and target opponent each secretly choose
        // …" (Expert-Level Safe) declares the targeted chooser as the ability
        // is put on the stack; the choice hangs from that target.
        None => match parse_you_and_target_player_choosers(text) {
            Ok((_, target)) => parse_vote_block_body_ir(text, kind, ctx)
                .map(|vote| vote.with_target_preamble(target).with_source(text)),
            Err(_) => parse_vote_block_body_ir(text, kind, ctx),
        },
    }
}

/// CR 115.1: "you and target opponent each " / "you and target player each "
/// — the controller and one targeted player are the choosers. Returns the
/// target the phrase declares.
fn parse_you_and_target_player_choosers(input: &str) -> OracleResult<'_, TargetFilter> {
    let (rest, phrase) = preceded(
        tag_no_case("you and "),
        alt((tag_no_case("target opponent"), tag_no_case("target player"))),
    )
    .parse(input)?;
    let (rest, _) = tag_no_case(" each ").parse(rest)?;
    Ok((rest, parse_target(phrase).0))
}

/// CR 115.1 + CR 601.2c: a "Choose target <spell or ability>." sentence ahead
/// of the vote opener (Split Decision: "Choose target instant or sorcery
/// spell. Starting with you, each player votes for denial or duplication.").
/// The target is chosen as the spell is cast, and the vote's outcomes refer
/// back to it ("counter the spell", "copy the spell"). Returns the text after
/// the sentence and the target.
#[inline(never)]
fn parse_vote_target_preamble(text: &str) -> Option<(&str, TargetFilter)> {
    tag_no_case::<_, _, OracleError<'_>>("choose target ")
        .parse(text)
        .ok()?;
    let (sentence, rest) = read_sentence(text);
    // The effect parser owns "Choose target <object>" (stack spells via the
    // spell-type restriction, abilities via the stack-object disjunction).
    match super::oracle_effect::parse_effect(sentence) {
        Effect::TargetOnly { target } => Some((rest, target)),
        _ => None,
    }
}

/// [`parse_vote_block_ir`] over the text from the vote opener on.
fn parse_vote_block_body_ir(text: &str, kind: AbilityKind, ctx: &ParseContext) -> Option<VoteIr> {
    // Case-insensitive nom tags (`tag_no_case`) match directly against the
    // original-case input, so the entire vote-detection pipeline operates on
    // `text` without an upfront `to_lowercase()` allocation. On the failure
    // path (every non-vote spell line that reaches this probe) the first
    // `tag_no_case` in `parse_each_player_votes_clause` short-circuits on the
    // first byte mismatch and no allocation is ever performed.
    let (i, starting_with) = parse_starting_with(text).unwrap_or((text, ControllerRef::You));
    // Phase 2: opener clause. Shapes covered (see `parse_each_player_votes_clause`):
    //   * "each player votes for <a> or <b>."           → AllPlayers / Open
    //   * "each player secretly votes for <a> or <b>."  → AllPlayers / Secret
    //   * "each player may vote for <a> or <b>."        → AllPlayers / Open
    //   * "each player chooses <a> or <b>."             → AllPlayers / Open
    //   * "each opponent chooses <a> or <b>."           → EachOpponent / Open
    //   * "each opponent may choose <a> or <b>."        → EachOpponent / Open
    // CR 701.38c: "chooses" patterns aren't strict votes per the rules but
    // are mechanically identical for the engine's purposes — the resolver
    // tallies and fans out per-choice effects the same way.
    let ParsedVoteOpener {
        rest: i,
        choice_text,
        voter_scope,
        visibility,
    } = parse_each_player_votes_clause(i)?;
    // CR 701.38b: When the "choice list" is a target phrase (e.g. "a nonland
    // permanent you don't control") rather than an "<a> or <b>" word list,
    // `split_choices` fails — route to the object-pool vote path (Council's
    // Judgment, Prime Minister's Cabinet Room).
    // CR 701.38b: a vote for players ("votes for another player" — Mob
    // Verdict; "votes for a player" — Círdan the Shipwright).
    if let Ok((_, eligibility)) = all_consuming(parse_player_vote_candidates).parse(choice_text) {
        return parse_player_vote_block(
            i,
            eligibility,
            kind,
            starting_with,
            voter_scope,
            visibility,
        )
        .map(|vote| vote.with_source(text).with_context(ctx));
    }
    let choices = match split_choices(choice_text) {
        Some(choices) if choices.len() >= 2 => choices,
        // Card-name / choice-name collision: a card named after its own vote
        // choices (Truth or Consequences → choices "truth or consequences")
        // has its choice list normalized to the self-reference `~`. Recover the
        // named choices from the body's vote-count references
        // ("the number of <x> votes" / "for each <y> vote").
        _ if choice_text.trim() == "~" => {
            let recovered = recover_choices_from_body(i);
            if recovered.len() >= 2 {
                recovered
            } else {
                return None;
            }
        }
        _ => match split_named_phrase_choices(choice_text, i) {
            Some(named) => named,
            None => {
                return parse_object_vote_block(
                    i,
                    choice_text,
                    kind,
                    starting_with,
                    voter_scope,
                    visibility,
                )
                .map(|vote| vote.with_source(text).with_context(ctx))
            }
        },
    };
    // CR 701.38a: Will-of-the-council threshold votes. Shape:
    //   "If <a> gets more votes, <effect-a>. If <b> gets more votes or the
    //    vote is tied, <effect-b>."
    // The strict-majority/tie outcome is card-defined, not a CR subrule.
    // Exactly ONE outcome resolves (the winner), with the tie clause naming
    // the default. This is structurally distinct from the per-vote fan-out
    // loop below — try it first; on `None` fall through to the classic
    // Council's-dilemma per-choice parser. Covers Plea for Power, Split
    // Decision, Coercive Portal, Magister of Worth, Tyrant's Choice, and the
    // Trial of a Time Lord IV chapter clause.
    if let Some(def) = parse_threshold_vote_clauses(
        i,
        &choices,
        kind,
        starting_with.clone(),
        voter_scope,
        visibility,
    ) {
        return Some(def.with_source(text).with_context(ctx));
    }
    // CR 701.38c + CR 608.2c: outcomes keyed on every chooser making the same
    // choice (Prisoner's Dilemma: "If each opponent chose silence, … If each
    // opponent chose snitch, … Otherwise, …").
    if let Some(def) = parse_unanimous_choice_outcomes(
        i,
        &choices,
        kind,
        starting_with.clone(),
        voter_scope,
        visibility,
    ) {
        return Some(def.with_source(text).with_context(ctx));
    }
    // CR 701.38a: "...or tied for most votes" all-tied outcome over named
    // choices (Council Guardian: "This creature gains protection from each
    // color with the most votes or tied for most votes"). Tried after the
    // single-winner threshold shape and before the per-vote fan-out loop.
    if let Some(def) = parse_all_tied_vote_clause(
        i,
        &choices,
        kind,
        starting_with.clone(),
        voter_scope,
        visibility,
    ) {
        return Some(def.with_source(text).with_context(ctx));
    }
    // Phase 3: per-choice clauses. Three shapes covered, dispatched by scope:
    //   * "For each <choice> vote, <effect>."                     (Tivit / classic)
    //   * "For each player who chose <choice>, <effect>."          (Master of Ceremonies)
    //   * "Each <choice> <effect>."                                (Battlebond friend-or-foe)
    // The first two run once per ballot, with the voter as the scoped player.
    // For `ControllerLabels`, every per-class effect implicitly distributes
    // across labeled players and the body refers to "they" / "their" — these
    // are the labeled players, not the spell controller. Wire each parsed
    // sub-effect with `PlayerFilter::VotedFor { choice_index }` so the runtime
    // re-binds the sub-effect controller to each labeled player.
    let is_controller_labels = matches!(voter_scope, VoterScope::ControllerLabels);
    let mut slots: Vec<Option<Lowered<AbilityDefinition>>> =
        (0..choices.len()).map(|_| None).collect();
    // CR 608.2d + CR 102.2: a "[then ]choose a(n) opponent/player at random."
    // setup sentence that precedes a "for each <choice> vote" damage clause is
    // hoisted to a wrapping `Effect::Choose` (see below). The suffix-clause
    // parser surfaces it here so the loop can record it once.
    let mut pre_vote_choose: Option<ChoiceType> = None;
    let mut walk = i.trim_start();
    while !walk.is_empty() {
        // CR 121.1 + CR 608.2c: "For each card drawn this way, discard a card"
        // after a choice's draw (Messenger Jays) follows that draw, reading
        // the number of cards it actually drew; a choice with no votes drew
        // nothing, so its rider never runs.
        if let Some((rest, rider)) = parse_drawn_this_way_rider(walk, kind) {
            let draw = slots
                .iter_mut()
                .flatten()
                .map(|slot| &mut slot.value)
                .find(|body| {
                    matches!(&*body.effect, Effect::Draw { .. }) && body.sub_ability.is_none()
                })?;
            draw.sub_ability = Some(Box::new(rider));
            walk = rest.trim_start();
            continue;
        }
        // CR 701.38 (Council's dilemma) + CR 608.2c: conjoined dual-suffix
        // clause — "Each [subject] [verb-A] for each <a> vote and [verb-B] for
        // each <b> vote" (Capital Punishment). Tried before the single-suffix
        // branch; only fires when ≥2 "for each <choice> vote" suffixes are
        // joined by "and", so the single-suffix + random-setup path (Truth or
        // Consequences) stays untouched. Fills every conjunct's slot at once.
        if let Some((rest, pairs)) = parse_conjoined_suffix_clauses(walk, &choices, kind) {
            for (idx, parsed) in pairs {
                if slots[idx].is_some() {
                    // Same choice referenced twice — shape we don't model.
                    return None;
                }
                slots[idx] = Some(parsed);
            }
            walk = rest.trim_start();
            continue;
        }
        // Each iteration consumes exactly one per-choice clause. Shapes are
        // tried in priority order (ControllerLabels is mutually exclusive with
        // the other two):
        //   1. ControllerLabels  → "Each <choice> <effect>."         (Battlebond)
        //   2. "For each <choice> vote, <effect>." / "...who chose..." (classic)
        //   3. Aggregate tally   → "<effect ...a number of...> equal to
        //      [<multiplier>] the number of <choice> votes."          (Emissary Green)
        // `voted_for` records whether the parsed sub-effect must fan out across
        // the players who chose this option (CR 701.38 + CR 101.4); the
        // aggregate-tally shape is controller-performed, so it stays `false`.
        let (rest, idx, mut parsed, voted_for) = if is_controller_labels {
            let (rest, (choice, effect_text, who_chose), restated_recipient) =
                match parse_each_class_clause(walk, &choices) {
                    Some((rest, (choice, effect_text, who_chose))) => {
                        (rest, (choice, effect_text.to_string(), who_chose), false)
                    }
                    None => {
                        let (rest, clause) = parse_damage_to_each_class_clause(walk, &choices)?;
                        (rest, clause, true)
                    }
                };
            let idx = choices.iter().position(|c| c == &choice)?;
            let mut parsed = parse_per_choice_body(
                &effect_text,
                kind,
                who_chose.then_some(ControllerRef::ScopedPlayer),
            );
            if restated_recipient {
                // CR 608.2c: "their hand" in the restated damage body is the
                // iterated (damaged) player's hand.
                super::oracle_effect::rewrite_player_scope_refs(&mut parsed.value);
            }
            if parsed.value.sub_ability.is_some() {
                // CR 608.2c: a multi-instruction class body ("discards …, then
                // draws that many cards plus one") is performed in full by each
                // labeled player, exactly like the "each player …" form.
                if let Some(each) = parse_class_body_as_each_player(&effect_text, kind, idx) {
                    parsed = each;
                }
            }
            (rest, idx, parsed, who_chose)
        } else if let Some((rest, (choice, effect_text, who_chose))) =
            parse_for_each_vote_clause(walk, &choices)
        {
            let idx = choices.iter().position(|c| c == &choice)?;
            let parsed = parse_per_choice_body(
                effect_text,
                kind,
                who_chose.then_some(ControllerRef::ScopedPlayer),
            );
            // CR 608.2c + CR 701.38c: "For each player who chose <choice>,
            // <effect>" is performed by the ability's controller once for each
            // such player, with "that player" naming that player; it is not
            // performed by the player who chose. Each such player made exactly
            // one choice ("chooses" is not a vote, so no extra votes apply), so
            // the per-ballot iteration ("For each <choice> vote", Expropriate)
            // is exactly once per such player: it binds the chooser as the
            // scoped player and leaves "you" as the controller. A `VotedFor`
            // fan-out would instead make each chooser the acting controller.
            (rest, idx, parsed, false)
        } else if let Some((rest, idx, parsed_def, setup)) =
            parse_vote_for_each_suffix_clause(walk, &choices, kind)
        {
            // CR 120.1 + CR 701.38: trailing-suffix aggregate ("<effect> for each
            // <choice> vote"), the sibling of the prefix aggregate handled in the
            // final `else`. The count slot is already bound to the scaled
            // `QuantityRef::VoteCount` inside the helper. A preceding random
            // "choose an opponent/player" setup is hoisted to wrap the Vote.
            if setup.is_some() {
                pre_vote_choose = setup;
            }
            (rest, idx, parsed_def, false)
        } else {
            // CR 701.38 + CR 122.1 + CR 608.2c: aggregate-tally shape (Emissary
            // Green). The effect body carries a placeholder count slot (the
            // "a number of <X>" form); we parse it, then bind that slot to a
            // typed `QuantityRef::VoteCount { choice_index }` scaled by the
            // per-vote multiplier. The Vote resolver runs an aggregate-count
            // body exactly ONCE and `resolve_ref` sums the full tally, so the
            // bound count yields `multiplier × votes` total without re-running
            // the body per vote.
            let (rest, choice, head, multiplier) = parse_aggregate_tally_clause(walk, &choices)?;
            let idx = choices.iter().position(|c| c == &choice)?;
            let tally = QuantityExpr::Ref {
                qty: QuantityRef::VoteCount {
                    choice_index: Some(idx as u32),
                },
            }
            .scaled_by(multiplier);
            // CR 701.38a + CR 608.2c: the head lost its "equal to … votes"
            // binder to the strip above, so stage the tally as the caller-bound
            // count the head's count position reads ("You create a number of
            // Treasure tokens").
            let mut parsed = parse_effect_chain_with_context_and_provenance(
                head,
                kind,
                &mut ParseContext {
                    caller_bound_count: Some(tally.clone()),
                    ..Default::default()
                },
            );
            // CR 608.2c: bind the tally count into the parsed effect's count
            // slot (the put-counter count position does not read the staged
            // count). A tally body whose effect exposes no bindable count slot
            // (GAP 2 strict-failure) must NOT silently mis-parse with a wrong
            // count — `?` falls through by returning None so dispatch can try
            // another shape or emit a diagnostic, rather than producing an
            // effect with the wrong (placeholder) count.
            *parsed.value.effect.count_expr_mut()? = tally;
            (rest, idx, parsed, false)
        };
        if slots[idx].is_some() {
            // Same choice referenced twice — shape we don't yet model.
            return None;
        }
        if voted_for {
            // CR 101.4: "Each <choice> <effect>" under ControllerLabels
            // (Battlebond friend-or-foe; no explicit CR section) routes to
            // every labeled player, re-binding the sub-effect controller to
            // each labeled player so "they" / "their" refers correctly.
            parsed.value.player_scope = Some(PlayerFilter::VotedFor {
                choice_index: idx as u32,
            });
        }
        slots[idx] = Some(parsed);
        walk = rest.trim_start();
    }
    let mut history = Vec::new();
    let per_choice_effect: Vec<Box<AbilityDefinition>> =
        slots
            .into_iter()
            .enumerate()
            .map(|(index, slot)| {
                let lowered = slot?;
                history.extend(lowered.history.into_iter().map(|record| {
                    PendingHistory::nested(record, InstructionStep::VoteChoice(index))
                }));
                Some(Box::new(lowered.value))
            })
            .collect::<Option<Vec<_>>>()?;

    let vote = Effect::Vote {
        choices,
        per_choice_effect,
        starting_with,
        voter_scope,
        tally_mode: VoteTally::PerVote,
        subject: VoteSubject::Named,
        visibility,
    };
    // CR 701.38 + CR 608.2d: retain the ballot and its optional random setup
    // as typed trigger IR. The setup becomes the root only during lowering;
    // the trigger body itself never needs a pre-lowered AbilityDefinition.
    match pre_vote_choose {
        // CR 608.2d + CR 102.2: the card chooses the opponent unconditionally
        // ("Then choose an opponent at random"), even with a zero tally, so the
        // choose is hoisted to wrap the Vote rather than nested under one
        // per-choice slot. `persist: true` records the pick as
        // `ChosenAttribute::Player` so the damage clause's
        // `TargetFilter::SourceChosenPlayer` resolves it during the tally
        // (CR 608.2c). The random pick is independent of the tally, so choosing
        // before vs. after the ballot is outcome-equivalent.
        Some(choice_type) => Some(
            VoteIr::new(vote, Some(choice_type))
                .with_history(history)
                .with_source(text)
                .with_context(ctx),
        ),
        None => Some(
            VoteIr::new(vote, None)
                .with_history(history)
                .with_source(text)
                .with_context(ctx),
        ),
    }
}

/// Compatibility entry point for non-trigger callers that still consume a
/// lowered definition. Trigger parsing uses [`parse_vote_block_ir`] so its root
/// goes through the ordinary trigger effect-chain arm.
pub fn parse_vote_block(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    parse_vote_block_with_provenance(text, kind).map(|lowered| lowered.value)
}

pub(crate) fn parse_vote_block_with_provenance(
    text: &str,
    kind: AbilityKind,
) -> Option<Lowered<AbilityDefinition>> {
    parse_vote_block_ir(text, kind, &ParseContext::default())
        .map(|vote| vote.into_ability_with_provenance(kind))
}

/// CR 701.38c + CR 608.2c: the outcome sentences of a choice whose result
/// depends on whether every chooser chose the same option (Prisoner's
/// Dilemma):
///
/// ```text
/// If each opponent chose <x>, <effect-x>.
/// If each opponent chose <y>, <effect-y>.
/// Otherwise, <effect>.
/// ```
///
/// or on whether the choices all match ("If they match, <effect>. Otherwise,
/// <effect>." — Expert-Level Safe).
///
/// The branches are exclusive and tried in order: a later sentence applies
/// only when no earlier condition held, and "Otherwise" when none did. The
/// choice itself carries no per-choice effect; the branches follow it.
fn parse_unanimous_choice_outcomes(
    input: &str,
    choices: &[String],
    kind: AbilityKind,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
) -> Option<VoteIr> {
    // "each of them" names the choosers themselves, where a player filter
    // names them.
    let choosers = match voter_scope {
        VoterScope::EachOpponent => Some(PlayerFilter::Opponent),
        VoterScope::AllPlayers => Some(PlayerFilter::All),
        VoterScope::ControllerAndTargetPlayer => None,
        VoterScope::AnOpponent
        | VoterScope::ControllerLabels
        | VoterScope::TargetPlayerByController
        | VoterScope::ScopedPlayer
        | VoterScope::Controller => return None,
    };
    let mut branches = Vec::new();
    let mut otherwise = None;
    let mut walk = input.trim_start();
    while !walk.is_empty() {
        let (sentence, rest) = read_sentence(walk);
        walk = rest;
        if otherwise.is_some() {
            // Nothing follows "Otherwise" in this shape.
            return None;
        }
        if let Some((choice, body)) = parse_each_chooser_chose(sentence, choices) {
            let outcome = parse_choice_outcome_body(body, kind, choosers.as_ref(), choices)?;
            branches.push((every_chooser_chose(choice, choices.len()), outcome));
        } else if let Ok((body, ())) = parse_choices_match(sentence) {
            let outcome = parse_choice_outcome_body(body, kind, choosers.as_ref(), choices)?;
            branches.push((choices_match(choices.len()), outcome));
        } else {
            let (body, ()) = value((), tag_no_case::<_, _, OracleError<'_>>("otherwise, "))
                .parse(sentence)
                .ok()?;
            otherwise = Some(parse_choice_outcome_body(
                body,
                kind,
                choosers.as_ref(),
                choices,
            )?);
        }
    }
    let mut chain = otherwise;
    for (condition, mut branch) in branches.into_iter().rev() {
        branch.value.condition = Some(condition);
        if let Some(else_branch) = chain.take() {
            for mut record in else_branch.history {
                record.prepend(InstructionStep::ElseAbility);
                branch.history.push(record);
            }
            branch.value.else_ability = Some(Box::new(else_branch.value));
        }
        chain = Some(branch);
    }
    let following = chain?;
    // A lone "Otherwise" is not this shape.
    following.value.condition.as_ref()?;
    let per_choice_effect = choices
        .iter()
        .map(|_| Box::new(AbilityDefinition::new(kind, Effect::NoOp)))
        .collect();
    Some(
        VoteIr::new(
            Effect::Vote {
                choices: choices.to_vec(),
                per_choice_effect,
                starting_with,
                voter_scope,
                tally_mode: VoteTally::PerVote,
                subject: VoteSubject::Named,
                visibility,
            },
            None,
        )
        .with_following(following),
    )
}

/// "If each opponent chose <choice>, <body>" / "If each player chose …" —
/// the index of the named choice and the body.
fn parse_each_chooser_chose<'a>(sentence: &'a str, choices: &[String]) -> Option<(usize, &'a str)> {
    let (after, ()) = value(
        (),
        (
            tag_no_case::<_, _, OracleError<'_>>("if each "),
            alt((tag_no_case("opponent"), tag_no_case("player"))),
            tag_no_case(" chose "),
        ),
    )
    .parse(sentence)
    .ok()?;
    choices.iter().enumerate().find_map(|(idx, choice)| {
        let (body, ()) = value(
            (),
            (
                tag_no_case::<_, _, OracleError<'_>>(choice.as_str()),
                tag(", "),
            ),
        )
        .parse(after)
        .ok()?;
        Some((idx, body))
    })
}

/// "If they match, <body>" / "If those choices match, <body>" — the body.
fn parse_choices_match(sentence: &str) -> OracleResult<'_, ()> {
    value(
        (),
        (
            tag_no_case("if "),
            alt((
                tag_no_case("they"),
                tag_no_case("the choices"),
                tag_no_case("those choices"),
            )),
            tag_no_case(" match, "),
        ),
    )
    .parse(sentence)
}

/// CR 608.2c: the choices match exactly when every chooser chose the same
/// option — one of the options was the only one chosen.
fn choices_match(choice_count: usize) -> AbilityCondition {
    AbilityCondition::Or {
        conditions: (0..choice_count)
            .map(|choice| every_chooser_chose(choice, choice_count))
            .collect(),
    }
}

/// CR 701.38c: every chooser chose `choice` exactly when no one chose any
/// other option.
fn every_chooser_chose(choice: usize, choice_count: usize) -> AbilityCondition {
    let mut nobody_else: Vec<AbilityCondition> = (0..choice_count)
        .filter(|&other| other != choice)
        .map(|other| AbilityCondition::QuantityCheck {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::VoteCount {
                    choice_index: Some(other as u32),
                },
            },
            comparator: Comparator::EQ,
            rhs: QuantityExpr::Fixed { value: 0 },
        })
        .collect();
    if nobody_else.len() == 1 {
        nobody_else.remove(0)
    } else {
        AbilityCondition::And {
            conditions: nobody_else,
        }
    }
}

/// CR 120.3 + CR 701.38c: one outcome of a choice. Damage "to each of them"
/// is dealt to each chooser; damage "to each opponent who chose <choice>" to
/// each player who chose it. Any other body parses as written.
fn parse_choice_outcome_body(
    body: &str,
    kind: AbilityKind,
    choosers: Option<&PlayerFilter>,
    choices: &[String],
) -> Option<Lowered<AbilityDefinition>> {
    let parse = |text: &str| {
        parse_effect_chain_with_context_and_provenance(text, kind, &mut ParseContext::default())
    };
    if let Some((head, choice, tail)) = scan_preceded(body, |i| {
        let (i, _) = tag_no_case::<_, _, OracleError<'_>>("who chose ").parse(i)?;
        let choice = choices
            .iter()
            .position(|choice| {
                tag_no_case::<_, _, OracleError<'_>>(choice.as_str())
                    .parse(i)
                    .is_ok()
            })
            .ok_or_else(|| oracle_err(i))?;
        Ok((&i[choices[choice].len()..], choice))
    }) {
        if !tail.trim().is_empty() {
            return None;
        }
        let mut parsed = parse(head.trim_end());
        damage_each_player(
            &mut parsed.value,
            PlayerFilter::VotedFor {
                choice_index: choice as u32,
            },
        )?;
        return Some(parsed);
    }
    let mut parsed = parse(body);
    if matches!(
        &*parsed.value.effect,
        Effect::DamageAll {
            target: TargetFilter::ParentTarget,
            ..
        }
    ) {
        damage_each_player(&mut parsed.value, choosers?.clone())?;
    }
    Some(parsed)
}

/// Make a damage instruction deal its damage to each player `players` names.
fn damage_each_player(def: &mut AbilityDefinition, players: PlayerFilter) -> Option<()> {
    match &mut *def.effect {
        Effect::DamageEachPlayer { player_filter, .. } => *player_filter = players,
        Effect::DamageAll {
            amount,
            damage_source,
            ..
        } => {
            *def.effect = Effect::DamageEachPlayer {
                amount: amount.clone(),
                player_filter: players,
                damage_source: *damage_source,
            };
        }
        _ => return None,
    }
    Some(())
}

/// CR 701.38a: Parse the Will-of-the-council threshold-clause body that
/// follows the "each player votes for <a> or <b>." opener. The strict-majority
/// / tie outcome is card-defined, not a CR subrule. Two sub-shapes:
///
/// ```text
/// // Binary outcome (Plea for Power, Split Decision, Coercive Portal, ...):
/// If <choice-x> gets more votes, <effect-x>.
/// If <choice-y> gets more votes or the vote is tied, <effect-y>.
///
/// // Single conditional (Trial of a Time Lord IV):
/// If <choice-x> gets more votes, <effect-x>.
/// ```
///
/// Each `If` clause names one of the vote `choices` and a single outcome
/// effect. A choice with no clause resolves to `Effect::NoOp` (CR 101.3 — no
/// effect). The `tie_breaker_index` is the choice whose clause carries the
/// "...or the vote is tied" qualifier; in the single-conditional shape (no tie
/// clause) the tie/loss outcome does nothing, so the tie-breaker points at the
/// unlisted no-op choice. Clauses may appear in either order; each effect binds
/// to its named choice's slot.
///
/// Returns a synthesized `Effect::Vote` with `tally_mode =
/// VoteTally::TopVotes { tie: TieResolution::Breaker(tie_breaker_index) }`, or
/// `None` when the body is not in this shape (so the caller falls through to the
/// classic per-vote fan-out parser).
fn parse_threshold_vote_clauses(
    input: &str,
    choices: &[String],
    kind: AbilityKind,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
) -> Option<VoteIr> {
    // Per-choice effect slots, parallel to `choices`, plus the discovered
    // tie-breaker index. Each named clause binds to its choice's slot; unlisted
    // choices stay `None` and are filled with `Effect::NoOp` below.
    let mut slots: Vec<Option<Lowered<AbilityDefinition>>> =
        (0..choices.len()).map(|_| None).collect();
    let mut tie_breaker_index: Option<u8> = None;
    let mut walk = input.trim_start();
    let mut clause_count = 0usize;

    while !walk.is_empty() {
        let (rest, choice_lower, has_tie, effect_text) = parse_one_threshold_clause(walk, choices)?;
        let idx = choices.iter().position(|c| c == &choice_lower)?;
        if slots[idx].is_some() {
            // Same choice named twice — not a shape we model.
            return None;
        }
        let parsed = parse_effect_chain_with_context_and_provenance(
            effect_text,
            kind,
            &mut ParseContext::default(),
        );
        slots[idx] = Some(parsed);
        if has_tie {
            if tie_breaker_index.is_some() {
                // Two "...or the vote is tied" qualifiers — malformed.
                return None;
            }
            tie_breaker_index = Some(idx as u8);
        }
        clause_count += 1;
        walk = rest.trim_start();
    }

    // At least one well-formed "If <choice> gets more votes, ..." clause is
    // required — otherwise the body is not a threshold vote and the caller
    // should fall through to the per-vote parser.
    if clause_count == 0 {
        return None;
    }

    // Resolve the tie-breaker. If a clause carried the explicit "...or the vote
    // is tied" qualifier, use it. Otherwise (single-conditional shape: "If X
    // gets more votes, Y" with no alternative) the tie/loss does nothing, so
    // the tie-breaker is the first choice with no clause — its NoOp slot. If
    // every choice has a clause but none carried the tie qualifier, the body is
    // ambiguous about ties; reject so it isn't silently mis-modeled.
    let tie_breaker_index = match tie_breaker_index {
        Some(idx) => idx,
        None => slots.iter().position(|s| s.is_none()).map(|i| i as u8)?,
    };

    // CR 101.3: Fill any unlisted choice with a no-op outcome so the
    // `per_choice_effect.len() == choices.len()` Vote invariant holds.
    let mut history = Vec::new();
    let per_choice_effect: Vec<Box<AbilityDefinition>> = slots
        .into_iter()
        .enumerate()
        .map(|(index, slot)| match slot {
            Some(lowered) => {
                history.extend(lowered.history.into_iter().map(|record| {
                    PendingHistory::nested(record, InstructionStep::VoteChoice(index))
                }));
                Box::new(lowered.value)
            }
            None => Box::new(AbilityDefinition::new(kind, Effect::NoOp)),
        })
        .collect();

    Some(
        VoteIr::new(
            Effect::Vote {
                choices: choices.to_vec(),
                per_choice_effect,
                starting_with,
                voter_scope,
                tally_mode: VoteTally::TopVotes {
                    tie: TieResolution::Breaker(tie_breaker_index),
                },
                subject: VoteSubject::Named,
                visibility,
            },
            None,
        )
        .with_history(history),
    )
}

/// CR 701.38a: Parse the "...or tied for most votes" all-tied outcome over named
/// choices. Shape (Council Guardian):
///
/// ```text
/// This creature gains protection from each color with the most votes or tied
/// for most votes.
/// ```
///
/// The outcome sentence carries a self-reference grant template
/// (`[self-ref] gains <keyword> from each <characteristic>`) followed by the
/// "with the most votes [or tied for most votes]" suffix. For each named choice
/// the `each <characteristic>` distributor is substituted with that choice and
/// the per-choice effect is built via the standard keyword building block
/// (`parse_granted_keyword_fragment`), wrapped in a continuous self-grant.
///
/// CR 611.2a: the grant has no stated duration, so it lasts until the end of the
/// game (`Duration::Permanent`) — NOT the `UntilEndOfTurn` keyword-grant default.
/// CR 611.2b ("for as long as …") is a different case and is not used here.
///
/// Returns `None` (so dispatch falls through) when the outcome is not in this
/// self-reference keyword-grant shape.
fn parse_all_tied_vote_clause(
    input: &str,
    choices: &[String],
    kind: AbilityKind,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
) -> Option<VoteIr> {
    let (sentence, _rest) = read_sentence(input);
    // Locate the "with the most votes [or tied for most votes]" suffix; `head`
    // is the grant template preceding it.
    let (head, (), tail) = scan_preceded(sentence, parse_most_votes_suffix)?;
    if !tail.trim().is_empty() {
        // Reject trailing text we are not modeling (keeps the detector tight).
        return None;
    }
    let head = head.trim_end();

    // CR 611.2a: detect any explicit trailing duration; absent → end of game.
    let (head_no_duration, explicit_duration) = strip_trailing_duration(head);

    // Split "[self-ref] gains <keyword-template>" → (subject, keyword template).
    let (subject, keyword_template) = split_self_grant(head_no_duration)?;
    if !is_self_reference(subject.trim()) {
        // Only a self-reference grant (this creature gains …) is modeled here.
        return None;
    }

    // For each named choice, substitute the `each <characteristic>` distributor
    // with the choice word and parse the resulting keyword phrase.
    let mut per_choice_effect: Vec<Box<AbilityDefinition>> = Vec::with_capacity(choices.len());
    for choice in choices {
        let phrase = substitute_each_noun(keyword_template, choice)?;
        let keyword = parse_granted_keyword_fragment(&phrase.to_lowercase())?;
        per_choice_effect.push(Box::new(build_self_keyword_grant(
            kind,
            keyword,
            explicit_duration.clone(),
            &phrase,
        )));
    }

    Some(VoteIr::new(
        Effect::Vote {
            choices: choices.to_vec(),
            per_choice_effect,
            starting_with,
            voter_scope,
            tally_mode: VoteTally::TopVotes {
                tie: TieResolution::AllTied,
            },
            subject: VoteSubject::Named,
            visibility,
        },
        None,
    ))
}

/// CR 701.38b: Parse an object-pool vote (Council's Judgment, Prime Minister's
/// Cabinet Room). The "choice list" was a target phrase (so `split_choices`
/// failed); parse it into a `candidate_filter`, then parse the
/// "Exile each <noun> with the most votes [or tied for most votes]" outcome
/// sentence into a single-target exile `outcome_template`.
///
/// `choice_text` is the raw target phrase ("a nonland permanent you don't
/// control"); `input` is the remainder after the opener sentence.
///
/// Returns `None` (strict failure → falls through) when the candidate phrase
/// does not fully parse, or the outcome is not a top-tally exile.
fn parse_object_vote_block(
    input: &str,
    choice_text: &str,
    kind: AbilityKind,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
) -> Option<VoteIr> {
    // CR 701.38a: "votes for up to one creature" lets a voter cast no vote.
    let (choice_text, ballot) =
        match tag_no_case::<_, _, OracleError<'_>>("up to one ").parse(choice_text.trim()) {
            Ok((rest, _)) => (rest, BallotObligation::Optional),
            Err(_) => (choice_text, BallotObligation::Required),
        };
    // Strip a leading article so `parse_target` sees the bare descriptor.
    let candidate_phrase = strip_leading_article(choice_text.trim());
    // CR 115.1 + CR 608.2c: "you and target opponent each secretly choose a
    // creature that player controls" (Malik, Grim Manipulator) — "that
    // player" is the targeted chooser, read from the declared player target.
    let (candidate_filter, rest) = match voter_scope {
        VoterScope::ControllerAndTargetPlayer => parse_target_with_ctx(
            candidate_phrase,
            &mut ParseContext {
                relative_player_scope: Some(ControllerRef::TargetPlayer),
                ..ParseContext::default()
            },
        ),
        _ => parse_target(candidate_phrase),
    };
    if !rest.trim().is_empty() {
        // The candidate phrase was not fully classified — do not mis-parse.
        return None;
    }

    // CR 608.2c: "If no <noun> got votes, <effect>. Otherwise, <outcome>" — the
    // first branch is an instruction after the vote that reads its empty
    // tally; the top-votes outcome below already does nothing when no votes
    // were cast, so it is the "otherwise" branch as written.
    let (input, no_votes) = match parse_no_votes_branch(input) {
        Some((rest, body)) => {
            let mut branch = parse_effect_chain_with_context_and_provenance(
                body,
                kind,
                &mut ParseContext::default(),
            );
            branch.value.condition = Some(AbilityCondition::QuantityCheck {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount { choice_index: None },
                },
                comparator: Comparator::EQ,
                rhs: QuantityExpr::Fixed { value: 0 },
            });
            (rest, Some(branch))
        }
        None => (input, None),
    };

    // CR 701.38b + CR 608.2c: "Then those choices are revealed, and that
    // player sacrifices those creatures" (Malik, Grim Manipulator) — every
    // object that was chosen undergoes the instruction once, however many
    // choosers chose it.
    if let Some(outcome) = parse_chosen_objects_outcome(input, kind) {
        return Some(object_vote_ir(
            outcome,
            VoteTally::PerVote,
            candidate_filter,
            ballot,
            starting_with,
            voter_scope,
            visibility,
            no_votes,
        ));
    }

    // CR 701.38b + CR 608.2c: "For each <noun> with one or more votes,
    // <body>" (Trap the Trespassers) — every candidate that got a vote
    // undergoes the body, with "that many" reading its own votes.
    if let Some(body) = parse_each_voted_object_clause(input) {
        let mut outcome = parse_effect_chain_with_context_and_provenance(
            body,
            kind,
            &mut ParseContext::default(),
        )
        .value;
        bind_object_outcome_to_voted_object(&mut outcome)?;
        return Some(object_vote_ir(
            outcome,
            VoteTally::PerVote,
            candidate_filter,
            ballot,
            starting_with,
            voter_scope,
            visibility,
            no_votes,
        ));
    }

    // Outcome sentence: "Exile each <noun> with the most votes [or tied…]",
    // "Destroy each <noun> with the most votes [or tied…]" or "Return each
    // card with the most votes [or tied…] to your hand" (Custodi Squire).
    let (sentence, _rest) = read_sentence(input);
    let (head, (), tail) = scan_preceded(sentence, parse_most_votes_suffix)?;
    let outcome = parse_object_vote_outcome(head.trim(), tail.trim())?;

    // CR 701.38b + CR 608.2c: single-target move. The specific winning object
    // is injected as `chain.targets[0]` by `resolve_top_votes_tally`, so the
    // template target is `Any` ("exile it") — the enumeration already applied
    // `candidate_filter`, and a top tie moves exactly the tied winners. The
    // candidates live in the zone their filter names (the battlefield unless
    // it says otherwise — "a card in your graveyard").
    let origin = candidate_filter
        .extract_in_zone()
        .unwrap_or(Zone::Battlefield);
    let destination = match outcome {
        ObjectVoteOutcome::Move(zone) => zone,
        // CR 701.8a: destroy each winning permanent.
        ObjectVoteOutcome::Destroy => {
            return Some(object_vote_ir(
                AbilityDefinition::new(
                    kind,
                    Effect::Destroy {
                        target: TargetFilter::Any,
                        cant_regenerate: false,
                    },
                ),
                VoteTally::TopVotes {
                    tie: TieResolution::AllTied,
                },
                candidate_filter,
                ballot,
                starting_with,
                voter_scope,
                visibility,
                no_votes,
            ));
        }
    };
    let exile = Effect::ChangeZone {
        actor: crate::types::ability::LibraryInstructionActor::Controller,
        library_shuffle: Default::default(),
        origin: Some(origin),
        destination,
        target: TargetFilter::Any,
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
    };
    Some(object_vote_ir(
        AbilityDefinition::new(kind, exile),
        VoteTally::TopVotes {
            tie: TieResolution::AllTied,
        },
        candidate_filter,
        ballot,
        starting_with,
        voter_scope,
        visibility,
        no_votes,
    ))
}

/// CR 701.38b + CR 608.2c: "For each <noun> with one or more votes, <body>"
/// as the whole outcome sentence; returns the body.
fn parse_each_voted_object_clause(input: &str) -> Option<&str> {
    let (sentence, rest) = read_sentence(input);
    if !rest.trim().is_empty() {
        return None;
    }
    let (body, _) = (
        tag_no_case::<_, _, OracleError<'_>>("for each "),
        take_until(" with one or more votes, "),
        tag_no_case(" with one or more votes, "),
    )
        .parse(sentence)
        .ok()?;
    (!body.trim().is_empty()).then_some(body)
}

/// CR 701.38b + CR 608.2c: an object vote's outcome acts on the voted object
/// ("it", injected as its target when it resolves), and its "that many" reads
/// that object's votes (`QuantityRef::VoteCount` without a choice, bound per
/// object by the tally). Fails closed when the body is not about that object.
fn bind_object_outcome_to_voted_object(outcome: &mut AbilityDefinition) -> Option<()> {
    // "it" with no antecedent in the body reads as the source; here it is the
    // voted object, injected as the template's target, which every later
    // instruction reads as its parent's target.
    let names_voted_object = |filter: Option<&TargetFilter>| {
        matches!(
            filter,
            Some(TargetFilter::SelfRef | TargetFilter::ParentTarget)
        )
    };
    if !names_voted_object(outcome.effect.target_filter()) {
        return None;
    }
    *outcome.effect.target_filter_mut()? = TargetFilter::Any;
    let mut link = Some(outcome);
    let mut root = true;
    while let Some(node) = link {
        if matches!(&*node.effect, Effect::Unimplemented { .. }) {
            return None;
        }
        if !std::mem::take(&mut root) && names_voted_object(node.effect.target_filter()) {
            *node.effect.target_filter_mut()? = TargetFilter::ParentTarget;
        }
        if let Some(count) = node.effect.count_expr_mut() {
            if matches!(
                count,
                QuantityExpr::Ref {
                    qty: QuantityRef::EventContextAmount
                }
            ) {
                *count = QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount { choice_index: None },
                };
            }
        }
        link = node.sub_ability.as_deref_mut();
    }
    Some(())
}

/// CR 701.38b + CR 608.2c: the instruction joined to the reveal of a secret
/// object choice ("…, and that player sacrifices those creatures."), as the
/// whole remaining text. "Those <objects>" names the chosen objects; each is
/// injected in turn as the template's target, which the instruction reads as
/// its parent's target, so a chosen permanent is sacrificed by its own
/// controller (CR 701.21a).
fn parse_chosen_objects_outcome(input: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let (body, _) = (
        opt(tag::<_, _, OracleError<'_>>(",")),
        opt(tag(" ")),
        tag_no_case("and "),
    )
        .parse(input.trim_start())
        .ok()?;
    let (sentence, rest) = read_sentence(body);
    if !rest.trim().is_empty() {
        return None;
    }
    let mut outcome = parse_effect_chain_with_context_and_provenance(
        sentence,
        kind,
        &mut ParseContext::default(),
    )
    .value;
    if outcome.sub_ability.is_some()
        || !matches!(
            outcome.effect.target_filter(),
            Some(TargetFilter::TrackedSet { .. })
        )
    {
        return None;
    }
    *outcome.effect.target_filter_mut()? = TargetFilter::ParentTarget;
    Some(outcome)
}

/// CR 701.38b: an object vote whose winners each undergo `outcome_template`,
/// followed by the instruction that reads an empty tally, if the card has one.
#[allow(clippy::too_many_arguments)]
fn object_vote_ir(
    outcome_template: AbilityDefinition,
    tally_mode: VoteTally,
    candidate_filter: TargetFilter,
    ballot: BallotObligation,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
    no_votes: Option<Lowered<AbilityDefinition>>,
) -> VoteIr {
    let vote = VoteIr::new(
        Effect::Vote {
            choices: Vec::new(),
            per_choice_effect: Vec::new(),
            starting_with,
            voter_scope,
            tally_mode,
            subject: VoteSubject::Objects {
                candidate_filter,
                outcome_template: Box::new(outcome_template),
                ballot,
            },
            visibility,
        },
        None,
    );
    match no_votes {
        Some(mut following) => {
            following.value.sub_link = crate::types::ability::SubAbilityLink::SequentialSibling;
            vote.with_following(following)
        }
        None => vote,
    }
}

/// "If no <noun> got votes, <effect>. Otherwise, " — returns the text after
/// "Otherwise, " and the effect body.
fn parse_no_votes_branch(input: &str) -> Option<(&str, &str)> {
    let (rest, (_, _, _, body, _)) = (
        tag_no_case::<_, _, OracleError<'_>>("if no "),
        take_while1(|c: char| c.is_alphabetic()),
        tag(" got votes, "),
        terminated(take_until(". "), tag(". ")),
        tag_no_case("otherwise, "),
    )
        .parse(input.trim_start())
        .ok()?;
    Some((rest, body))
}

/// What each winner of an object vote undergoes.
enum ObjectVoteOutcome {
    /// Moved to a zone ("Exile each …", "Return each … to your hand").
    Move(Zone),
    /// CR 701.8a: "Destroy each …".
    Destroy,
}

/// CR 701.38b: the candidates of a player vote — "a player" (anyone, the
/// voter included) or "another player" (anyone but the voter).
fn parse_player_vote_candidates(input: &str) -> OracleResult<'_, VotePlayerEligibility> {
    alt((
        value(
            VotePlayerEligibility::OtherThanVoter,
            tag_no_case("another player"),
        ),
        value(VotePlayerEligibility::AnyPlayer, tag_no_case("a player")),
    ))
    .parse(input)
}

/// CR 701.38b + CR 608.2c: a player vote and the instructions after it. The
/// vote itself has no per-choice effect; each following sentence reads how
/// many votes a player received ("For each vote you received, draw a card"),
/// and they resolve in order once the votes are revealed.
fn parse_player_vote_block(
    body: &str,
    eligibility: VotePlayerEligibility,
    kind: AbilityKind,
    starting_with: ControllerRef,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
) -> Option<VoteIr> {
    let mut sentences = Vec::new();
    let mut walk = body.trim_start();
    while !walk.is_empty() {
        let (sentence, rest) = read_sentence(walk);
        if !sentence.is_empty() {
            sentences.push(
                parse_votes_received_per_player_sentence(sentence, kind)
                    .or_else(|| parse_vote_recipient_subject_sentence(sentence, kind))
                    .unwrap_or_else(|| {
                        parse_effect_chain_with_context_and_provenance(
                            sentence,
                            kind,
                            &mut ParseContext::default(),
                        )
                    }),
            );
        }
        walk = rest;
    }
    let vote = VoteIr::new(
        Effect::Vote {
            choices: Vec::new(),
            per_choice_effect: Vec::new(),
            starting_with,
            voter_scope,
            tally_mode: VoteTally::PerVote,
            subject: VoteSubject::Players { eligibility },
            visibility,
        },
        None,
    );
    Some(match link_sentences(sentences) {
        Some(mut following) => {
            following.value.sub_link = crate::types::ability::SubAbilityLink::SequentialSibling;
            vote.with_following(following)
        }
        None => vote,
    })
}

/// CR 701.38b + CR 608.2c: "For each vote an opponent received, <effect>" —
/// for each opponent (or each player, "a player"), the effect is performed
/// once per vote that player received, with "that player" naming them.
fn parse_votes_received_per_player_sentence(
    sentence: &str,
    kind: AbilityKind,
) -> Option<Lowered<AbilityDefinition>> {
    let (body, scope) = delimited(
        tag_no_case::<_, _, OracleError<'_>>("for each vote "),
        alt((
            value(PlayerFilter::Opponent, tag_no_case("an opponent")),
            value(PlayerFilter::All, tag_no_case("a player")),
        )),
        tag_no_case(" received, "),
    )
    .parse(sentence)
    .ok()?;
    let mut ctx = ParseContext::default();
    let mut parsed = ctx.with_player_scope(ControllerRef::ScopedPlayer, |ctx| {
        parse_effect_chain_with_context_and_provenance(body, kind, ctx)
    });
    parsed.value.player_scope = Some(scope);
    parsed.value.repeat_for = Some(QuantityExpr::Ref {
        qty: QuantityRef::VotesReceived {
            player: crate::types::ability::PlayerScope::ScopedPlayer,
        },
    });
    Some(parsed)
}

/// CR 701.38b + CR 608.2c: "Each player who received no votes <predicate>"
/// (Círdan the Shipwright) — the predicate is performed by each player whose
/// tally in the vote is zero, as "each player <predicate>" would be by every
/// player.
fn parse_vote_recipient_subject_sentence(
    sentence: &str,
    kind: AbilityKind,
) -> Option<Lowered<AbilityDefinition>> {
    let (predicate, ()) = value(
        (),
        (
            tag_no_case::<_, _, OracleError<'_>>("each player who received "),
            alt((tag_no_case("no votes"), tag_no_case("no vote"))),
            tag(" "),
        ),
    )
    .parse(sentence)
    .ok()?;
    // The shared "each player <predicate>" grammar owns the predicate (who
    // acts, "their hand", "may"); only the population narrows.
    let each_player = format!("each player {predicate}");
    let mut parsed = parse_effect_chain_with_context_and_provenance(
        &each_player,
        kind,
        &mut ParseContext::default(),
    );
    if parsed.value.player_scope != Some(PlayerFilter::All) {
        return None;
    }
    parsed.value.player_scope = Some(PlayerFilter::PlayerAttribute {
        relation: crate::types::ability::PlayerRelation::All,
        attr: Box::new(QuantityRef::VotesReceived {
            player: crate::types::ability::PlayerScope::ScopedPlayer,
        }),
        comparator: crate::types::ability::Comparator::EQ,
        value: Box::new(QuantityExpr::Fixed { value: 0 }),
    });
    Some(parsed)
}

/// CR 608.2c: join independently parsed sentences into one chain in text
/// order, each sentence hanging from the last instruction of the one before;
/// a joined sentence's history moves down by the links above it.
fn link_sentences(
    sentences: Vec<Lowered<AbilityDefinition>>,
) -> Option<Lowered<AbilityDefinition>> {
    let mut sentences = sentences.into_iter().rev();
    let mut joined = sentences.next()?;
    for mut head in sentences {
        let depth = chain_length(&head.value);
        for mut record in std::mem::take(&mut joined.history) {
            for _ in 0..depth {
                record.prepend(InstructionStep::SubAbility);
            }
            head.history.push(record);
        }
        // CR 608.2c: each sentence is the next instruction in the order written.
        joined.value.sub_link = crate::types::ability::SubAbilityLink::SequentialSibling;
        super::oracle::append_sub_ability(&mut head.value, joined.value);
        joined = head;
    }
    Some(joined)
}

/// The number of instructions in a chain (the head and its sub-abilities).
fn chain_length(def: &AbilityDefinition) -> usize {
    1 + def.sub_ability.as_deref().map_or(0, chain_length)
}

/// One filled per-choice slot produced by a conjoined-suffix clause:
/// `(choice_index, parsed_effect)`.
type VoteChoiceSlot = (usize, Lowered<AbilityDefinition>);

/// CR 701.38 + CR 608.2c: Parse a conjoined dual-suffix Council's-dilemma clause
/// (Capital Punishment): "Each [subject] [verb-A] for each <a> vote and [verb-B]
/// for each <b> vote." Succeeds only when ≥2 `for each <choice> vote` suffixes
/// are joined by `and`, so the single-suffix / random-setup path (Truth or
/// Consequences) is left to `parse_vote_for_each_suffix_clause`.
///
/// The shared subject text ("Each opponent ") is prepended to every conjunct so
/// `parse_effect_chain_with_context` derives a uniform `player_scope` (mirroring
/// the single-clause path). Each conjunct's count slot is bound to
/// `QuantityRef::VoteCount { choice_index }` scaled by its per-unit magnitude.
///
/// Returns `(remainder, [(choice_index, parsed_def)])`, or `None` when the
/// clause is not in this conjoined shape.
fn parse_conjoined_suffix_clauses<'a>(
    input: &'a str,
    choices: &[String],
    kind: AbilityKind,
) -> Option<(&'a str, Vec<VoteChoiceSlot>)> {
    let (sentence, rest) = read_sentence(input);
    // Peel the shared subject prefix. With none, the controller performs every
    // conjunct ("Put a +1/+1 counter on ~ for each strength vote and create a
    // 1/1 white Soldier creature token for each numbers vote").
    let subj_res: nom::IResult<&str, Option<&str>, OracleError<'_>> = opt(alt((
        tag_no_case("each opponent "),
        tag_no_case("each other player "),
        tag_no_case("each player "),
    )))
    .parse(sentence);
    let (after_subject, subject) = subj_res.ok()?;
    let subject = subject.unwrap_or_default();

    let mut pairs: Vec<VoteChoiceSlot> = Vec::new();
    let mut remaining = after_subject;
    loop {
        // Locate the next "for each <choice> vote[s]" suffix; `head` is the
        // effect fragment before it.
        let (head, idx, tail) =
            scan_preceded(remaining, |i| parse_for_each_vote_suffix(i, choices))?;
        let head = head.trim();
        if head.is_empty() {
            return None;
        }
        // Rebuild the conjunct with the shared subject so the chain parser
        // derives `player_scope` uniformly, then bind the scaled vote count.
        let conjunct_text = format!("{subject}{head}");
        let mut parsed = parse_effect_chain_with_context_and_provenance(
            &conjunct_text,
            kind,
            &mut ParseContext::default(),
        );
        bind_vote_count_aggregate(&mut parsed.value, idx)?;
        pairs.push((idx, parsed));

        let tail = tail.trim_start();
        if tail.is_empty() {
            break;
        }
        // Require an " and " connector between conjuncts.
        let conn: nom::IResult<&str, (), OracleError<'_>> =
            value((), tag_no_case("and ")).parse(tail);
        let (after_and, ()) = conn.ok()?;
        remaining = after_and.trim_start();
    }

    // Conjoined shape requires ≥2 suffixes; one suffix is the single-suffix
    // path's job.
    if pairs.len() < 2 {
        return None;
    }
    Some((rest, pairs))
}

/// CR 121.1 + CR 608.2c: a "For each card drawn this way, <effect>." sentence.
/// The parsed repetition reads the count of the event around it; following a
/// vote's draw, it reads that draw's own count instead.
fn parse_drawn_this_way_rider(input: &str, kind: AbilityKind) -> Option<(&str, AbilityDefinition)> {
    tag_no_case::<_, _, OracleError<'_>>("for each card drawn this way, ")
        .parse(input)
        .ok()?;
    let (sentence, rest) = read_sentence(input);
    let mut rider = parse_effect_chain_with_context_and_provenance(
        sentence,
        kind,
        &mut ParseContext::default(),
    )
    .value;
    let repeat = rider.repeat_for.as_mut()?;
    if !matches!(
        repeat,
        QuantityExpr::Ref {
            qty: QuantityRef::EventContextAmount
        }
    ) || matches!(&*rider.effect, Effect::Unimplemented { .. })
    {
        return None;
    }
    *repeat = QuantityExpr::Ref {
        qty: QuantityRef::PreviousEffectCount,
    };
    rider.sub_link = crate::types::ability::SubAbilityLink::SequentialSibling;
    Some((rest, rider))
}

/// CR 120.1 + CR 701.38: Match a trailing "for each <choice> vote[s]" suffix,
/// returning the matched choice index. Shared by the single-suffix and
/// conjoined-suffix clause parsers.
fn parse_for_each_vote_suffix<'a>(
    i: &'a str,
    choices: &[String],
) -> nom::IResult<&'a str, usize, OracleError<'a>> {
    let (i, _) = tag_no_case("for each ").parse(i)?;
    let (i, idx) = parse_choice_name(i, choices)?;
    let (i, _) = tag_no_case(" vote").parse(i)?;
    let (i, _) = opt(tag_no_case("s")).parse(i)?;
    Ok((i, idx))
}

/// CR 701.38b: One of the vote's named choices at the head of `i`, read whole
/// and case-insensitively, ending at a word boundary. The longest matching
/// choice wins, so a multi-word choice ("Redhorn Pass", "Mines of Moria") is
/// never cut to its first word. Returns the choice's index.
fn parse_choice_name<'a>(
    i: &'a str,
    choices: &[String],
) -> nom::IResult<&'a str, usize, OracleError<'a>> {
    let mut best: Option<(usize, &'a str)> = None;
    for (idx, choice) in choices.iter().enumerate() {
        let Ok((rest, _)) = tag_no_case::<_, _, OracleError<'a>>(choice.as_str()).parse(i) else {
            continue;
        };
        let at_boundary = rest.chars().next().is_none_or(|c| !c.is_alphanumeric());
        if at_boundary && best.is_none_or(|(prev, _)| choices[prev].len() < choice.len()) {
            best = Some((idx, rest));
        }
    }
    match best {
        Some((idx, rest)) => Ok((rest, idx)),
        None => Err(nom::Err::Error(nom::error::Error::new(
            i,
            nom::error::ErrorKind::Verify,
        ))),
    }
}

/// CR 608.2c: Bind a parsed effect's count slot to
/// `QuantityRef::VoteCount { choice_index }` scaled by its existing per-unit
/// `Fixed` magnitude ("deals 3 damage" → 3; "sacrifices a creature" → 1). The
/// aggregate body resolves once and `resolve_ref` sums the full tally. Returns
/// `None` (strict failure) when the effect exposes no bindable count slot.
fn bind_vote_count_aggregate(parsed: &mut AbilityDefinition, idx: usize) -> Option<()> {
    let tally = |per_unit: u32| {
        QuantityExpr::Ref {
            qty: QuantityRef::VoteCount {
                choice_index: Some(idx as u32),
            },
        }
        .scaled_by(per_unit)
    };
    let per_unit = match parsed.effect.count_expr() {
        Some(QuantityExpr::Fixed { value }) if *value >= 0 => Some(*value as u32),
        Some(_) => Some(1),
        None => None,
    };
    if let Some(per_unit) = per_unit {
        *parsed.effect.count_expr_mut()? = tally(per_unit);
        return Some(());
    }
    bind_vote_count_pick(parsed, tally(1))
}

/// CR 608.2c + CR 608.2d: a resolution-time move of "a <card>" repeated "for each
/// <choice> vote" moves that many cards, chosen together ("You may put a permanent
/// card from your hand onto the battlefield for each free vote" — Selvala's
/// Stampede). A "you may" pick is up to the tally, exactly like the printed "you
/// may put up to N <cards>"; a mandatory one picks the whole tally. Any other
/// effect without a count slot stays a strict failure.
fn bind_vote_count_pick(parsed: &mut AbilityDefinition, tally: QuantityExpr) -> Option<()> {
    let optional = parsed.optional;
    let Effect::ChangeZone { up_to, .. } = parsed.effect.as_mut() else {
        return None;
    };
    if parsed.multi_target.is_some()
        || parsed.target_choice_timing != crate::types::ability::TargetChoiceTiming::Resolution
    {
        return None;
    }
    *up_to = optional;
    let min = if optional {
        QuantityExpr::Fixed { value: 0 }
    } else {
        tally.clone()
    };
    parsed.multi_target = Some(crate::types::ability::MultiTargetSpec {
        min,
        max: Some(tally),
    });
    Some(())
}

/// CR 608.2c: sentences after a "<effect> for each <choice> vote" clause that
/// name no vote choice and refer back to that effect's cards ("Reveal cards …
/// until you reveal a creature card for each wild vote. Put those creature cards
/// onto the battlefield, then shuffle the rest into your library." — Selvala's
/// Stampede) continue that clause's instruction, so they are parsed with it as
/// one chain. Returns the joined body and the text after the last continuation.
fn absorb_vote_clause_continuations<'a>(
    head: &str,
    mut rest: &'a str,
    choices: &[String],
) -> (String, &'a str) {
    let mut body = head.to_string();
    loop {
        let (sentence, after) = read_sentence(rest);
        if sentence.is_empty() || !is_vote_clause_continuation(sentence, choices) {
            return (body, rest);
        }
        body.push_str(". ");
        body.push_str(sentence);
        rest = after;
    }
}

/// A sentence that names none of the vote's choices and carries a back-reference
/// to an earlier instruction's objects ("those …", "them", "the rest", "the
/// exiled …").
fn is_vote_clause_continuation(sentence: &str, choices: &[String]) -> bool {
    let names_choice =
        scan_at_word_boundaries(sentence, |i| parse_choice_name(i, choices)).is_some();
    let refers_back = scan_at_word_boundaries(sentence, |i| {
        value(
            (),
            alt((
                tag_no_case::<_, _, OracleError<'_>>("those "),
                terminated(
                    tag_no_case("them"),
                    not(satisfy(|c: char| c.is_alphanumeric())),
                ),
                tag_no_case("the rest"),
                tag_no_case("the exiled "),
            )),
        )
        .parse(i)
    })
    .is_some();
    !names_choice && refers_back
}

/// CR 701.38a: Match a "with the most votes[ or tied for most votes]" outcome
/// suffix. The optional "or tied for most votes" qualifier is the all-tied
/// signal; the bare form ("each X with the most votes") is likewise all-that-
/// tie, so both map to `TieResolution::AllTied` (the single-winner "or the vote
/// is tied" form is recognized by the distinct "If X gets more votes" threshold
/// shape, not this suffix). Returns `()` — the caller already knows it is
/// resolving an all-tied vote.
/// CR 701.38b: the move an object vote's outcome sentence names for the winning
/// object(s) — "exile each <noun>" with nothing after the tally phrase, or
/// "return each <noun> … to your hand". Any other verb or tail is a strict
/// failure rather than a silent mis-parse.
fn parse_object_vote_outcome(head: &str, tail: &str) -> Option<ObjectVoteOutcome> {
    let tail_is = |want: &str| {
        (tag_no_case::<_, _, OracleError<'_>>(want), opt(tag(".")))
            .parse(tail)
            .is_ok_and(|(rest, _)| rest.is_empty())
    };
    if tag_no_case::<_, _, OracleError<'_>>("exile ")
        .parse(head)
        .is_ok()
        && (tail.is_empty() || tail == ".")
    {
        return Some(ObjectVoteOutcome::Move(Zone::Exile));
    }
    if tag_no_case::<_, _, OracleError<'_>>("destroy ")
        .parse(head)
        .is_ok()
        && (tail.is_empty() || tail == ".")
    {
        return Some(ObjectVoteOutcome::Destroy);
    }
    if tag_no_case::<_, _, OracleError<'_>>("return ")
        .parse(head)
        .is_ok()
        && tail_is("to your hand")
    {
        return Some(ObjectVoteOutcome::Move(Zone::Hand));
    }
    None
}

fn parse_most_votes_suffix(i: &str) -> nom::IResult<&str, (), OracleError<'_>> {
    let (i, _) = tag_no_case("with the most votes").parse(i)?;
    let (i, _) = opt(tag_no_case(" or tied for most votes")).parse(i)?;
    Ok((i, ()))
}

/// Split a "[subject] gains <keyword-template>" grant head into its subject and
/// keyword-template halves. Accepts "gains"/"gain"/"has" as the grant verb. The
/// verb is matched as a standalone word at a word boundary (via `scan_preceded`),
/// so the returned template excludes the verb.
fn split_self_grant(head: &str) -> Option<(&str, &str)> {
    for verb in ["gains ", "gain ", "has "] {
        if let Some((subject, (), template)) = scan_preceded(head, |i| {
            value((), tag_no_case::<_, _, OracleError<'_>>(verb)).parse(i)
        }) {
            let template = template.trim();
            if !template.is_empty() {
                return Some((subject.trim(), template));
            }
        }
    }
    None
}

/// True when `subject` is a self-reference (`~`, or any
/// `SELF_REF_TYPE_PHRASES` entry such as "this creature").
fn is_self_reference(subject: &str) -> bool {
    let lower = subject.to_lowercase();
    lower == "~"
        || SELF_REF_TYPE_PHRASES
            .iter()
            .any(|p| lower == *p || lower == format!("{p}s"))
}

/// Substitute the `each <characteristic>` distributor in a keyword template with
/// a concrete choice word: "protection from each color" + "blue" → "protection
/// from blue". Returns `None` when no `each <noun>` distributor is present.
fn substitute_each_noun(template: &str, choice: &str) -> Option<String> {
    let (before, _, after_each) = scan_preceded(template, |i| {
        tag_no_case::<_, _, OracleError<'_>>("each ").parse(i)
    })?;
    // Drop the `<noun>` word following "each ".
    let (_noun, after_noun) = read_word(after_each)?;
    Some(format!("{before}{choice}{after_noun}"))
}

/// CR 611.2a + CR 702.16: Build a continuous self-grant of `keyword`. With no
/// stated duration the grant lasts until the end of the game
/// (`Duration::Permanent`) — for a `SelfRef` grant this naturally ends when the
/// host leaves play. An explicit trailing duration (e.g. "until end of turn")
/// is honored when present.
fn build_self_keyword_grant(
    kind: AbilityKind,
    keyword: Keyword,
    explicit_duration: Option<Duration>,
    description: &str,
) -> AbilityDefinition {
    AbilityDefinition::new(
        kind,
        Effect::GenericEffect {
            static_abilities: vec![StaticDefinition::continuous()
                .affected(TargetFilter::SelfRef)
                .modifications(vec![ContinuousModification::AddKeyword { keyword }])
                .description(description.to_string())],
            // CR 611.2a: resolution-set continuous effect, no stated duration →
            // until end of the game (NOT the EOT keyword-grant default, and NOT
            // CR 611.2b's "for as long as …" case).
            duration: Some(explicit_duration.unwrap_or(Duration::Permanent)),
            target: None,
            end_cost: None,
        },
    )
}

/// Strip a leading "a "/"an " article so a bare descriptor reaches `parse_target`
/// (which only strips articles before "target").
fn strip_leading_article(text: &str) -> &str {
    let res: nom::IResult<&str, (), OracleError<'_>> =
        value((), alt((tag_no_case("a "), tag_no_case("an ")))).parse(text);
    match res {
        Ok((rest, ())) => rest,
        Err(_) => text,
    }
}

/// Parse a single `"If <choice> gets more votes[ or the vote is tied], <effect>."`
/// clause. Returns the unconsumed remainder, the matched choice (lowercase),
/// whether the "...or the vote is tied" qualifier was present, and the inner
/// effect text (trailing period stripped).
pub(super) fn parse_one_threshold_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, String, bool, &'a str)> {
    // "if " opener (case-insensitive); operate on original-case input so the
    // extracted effect text keeps its casing.
    let res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), tag_no_case("if ")).parse(input);
    let (after_if, ()) = res.ok()?;

    let (choice, after_choice) = read_word(after_if)?;
    let choice_lower = choice.to_lowercase();
    if !choices.iter().any(|c| c == &choice_lower) {
        return None;
    }

    // " gets more votes" then an optional " or the vote is tied" before the
    // comma that introduces the effect body.
    let res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), tag_no_case(" gets more votes")).parse(after_choice);
    let (after_votes, ()) = res.ok()?;

    let tie_res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), tag_no_case(" or the vote is tied")).parse(after_votes);
    let (after_tie, has_tie) = match tie_res {
        Ok((rest, ())) => (rest, true),
        Err(_) => (after_votes, false),
    };

    let res: nom::IResult<&'a str, (), OracleError<'a>> = value((), tag(", ")).parse(after_tie);
    let (after_comma, ()) = res.ok()?;

    // The effect body extends until the next "If " clause or end of input.
    let (effect_text, rest) = read_effect_until_next_if(after_comma);
    Some((rest, choice_lower, has_tie, effect_text))
}

/// Read maximally up to the next `"If "` clause or end of input, stripping a
/// trailing period. Mirrors `read_effect_until_next_clause` but splits on the
/// threshold-vote `"If "` boundary.
fn read_effect_until_next_if(input: &str) -> (&str, &str) {
    let (head, tail) = scan_split_at_phrase(input, |i| {
        tag_no_case::<_, _, OracleError<'_>>("if ").parse(i)
    })
    .unwrap_or((input, ""));
    let head_trimmed = head.trim_end();
    // allow-noncombinator: structural period strip on pre-extracted sentence clause
    let head_no_period = head_trimmed.strip_suffix('.').unwrap_or(head_trimmed);
    (head_no_period.trim(), tail.trim_start())
}

/// Parse the optional "starting with you, " prefix. Returns the unconsumed
/// remainder plus the resolved `ControllerRef`. Other phrasings ("starting
/// with the player to your left") map to `ControllerRef::You` until we model
/// player-position refs.
fn parse_starting_with(input: &str) -> Option<(&str, ControllerRef)> {
    let res: nom::IResult<&str, (), OracleError<'_>> = value(
        (),
        alt((
            tag_no_case("starting with you, "),
            tag_no_case("starting with you "),
        )),
    )
    .parse(input);
    match res {
        Ok((rest, ())) => Some((rest, ControllerRef::You)),
        Err(_) => None,
    }
}

/// The parsed result of a vote opener clause: the remainder after the choice
/// sentence, the raw choice-list text (split into named choices or routed to the
/// object path by the caller), the voter scope, and the ballot visibility.
struct ParsedVoteOpener<'a> {
    rest: &'a str,
    choice_text: &'a str,
    voter_scope: VoterScope,
    visibility: VoteVisibility,
}

/// Parse the opener that precedes the vote choice list. Shapes:
///
/// | Pattern                                      | `VoterScope` / visibility    |
/// |----------------------------------------------|------------------------------|
/// | `"each player votes for "`                   | `AllPlayers` / `Open`        |
/// | `"each player secretly votes for "`          | `AllPlayers` / `Secret`      |
/// | `"each player may vote for "`                | `AllPlayers` / `Open`        |
/// | `"each player chooses "`                     | `AllPlayers` / `Open`        |
/// | `"each opponent chooses "`                   | `EachOpponent` / `Open`      |
/// | `"each opponent may choose "`                | `EachOpponent` / `Open`      |
/// | `"for each player, choose "`                 | `ControllerLabels` / `Open`  |
///
/// Returns a [`ParsedVoteOpener`] carrying the unconsumed remainder, the raw
/// choice-list text, the resolved voter scope, and the ballot visibility.
///
/// The secret opener (Truth or Consequences) is now a first-class branch: the
/// engine withholds per-ballot `VoteCast` events and scrubs running tallies
/// until the simultaneous reveal (`VoteVisibility::Secret`).
///
/// The `ControllerLabels` opener is Battlebond's friend-or-foe pattern
/// (no explicit CR section; resolution follows CR 101.4 APNAP + CR 608.2
/// general spell resolution). The leading `"for each player, "` is
/// consumed here (mirroring the `"starting with you, "` handling) so the
/// chain splitter does not bisect the opener.
fn parse_each_player_votes_clause(input: &str) -> Option<ParsedVoteOpener<'_>> {
    let res: nom::IResult<&str, (VoterScope, VoteVisibility), OracleError<'_>> = alt((
        // CR 115.1 + CR 701.38c: "you and target opponent each secretly
        // choose" (Expert-Level Safe) — the controller and the targeted player.
        preceded(
            parse_you_and_target_player_choosers,
            alt((
                value(
                    (
                        VoterScope::ControllerAndTargetPlayer,
                        VoteVisibility::Secret,
                    ),
                    tag_no_case("secretly choose "),
                ),
                value(
                    (VoterScope::ControllerAndTargetPlayer, VoteVisibility::Open),
                    tag_no_case("choose "),
                ),
            )),
        ),
        value(
            (VoterScope::AllPlayers, VoteVisibility::Secret),
            tag_no_case("each player secretly votes for "),
        ),
        value(
            (VoterScope::AllPlayers, VoteVisibility::Open),
            tag_no_case("each player votes for "),
        ),
        value(
            (VoterScope::AllPlayers, VoteVisibility::Open),
            tag_no_case("each player may vote for "),
        ),
        value(
            (VoterScope::EachOpponent, VoteVisibility::Secret),
            tag_no_case("each opponent secretly chooses "),
        ),
        value(
            (VoterScope::EachOpponent, VoteVisibility::Open),
            tag_no_case("each opponent chooses "),
        ),
        value(
            (VoterScope::EachOpponent, VoteVisibility::Open),
            tag_no_case("each opponent may choose "),
        ),
        value(
            (VoterScope::AllPlayers, VoteVisibility::Open),
            tag_no_case("each player chooses "),
        ),
        value(
            (VoterScope::ControllerLabels, VoteVisibility::Open),
            tag_no_case("for each player, choose "),
        ),
    ))
    .parse(input);
    let (rest, (voter_scope, visibility)) = res.ok()?;

    // Read the choice-list, then the caller splits it into named choices or
    // routes a target phrase to the object-pool vote path.
    //
    // The secret opener ends the choice list with ", then those votes are
    // revealed" (Truth or Consequences: "...votes for truth or consequences,
    // then those votes are revealed.") — there is no period before the reveal
    // marker. Open openers end the choice list at the sentence period.
    let (after, choice_text) = match visibility {
        VoteVisibility::Secret => {
            // "votes … then those votes are revealed" / "chooses … then the
            // choices are revealed" (Prisoner's Dilemma).
            let (before, _, after_reveal) = scan_preceded(rest, |i| {
                alt((
                    tag_no_case::<_, _, OracleError<'_>>("then those votes are revealed"),
                    tag_no_case("then the choices are revealed"),
                    tag_no_case("then those choices are revealed"),
                ))
                .parse(i)
            })?;
            // allow-noncombinator: structural list-tail trim on a pre-extracted clause
            let choice_text = before.trim().trim_end_matches([',', '.']).trim();
            // allow-noncombinator: structural sentence-boundary trim after the reveal marker
            let after = after_reveal
                .trim_start()
                .trim_start_matches('.')
                .trim_start();
            (after, choice_text)
        }
        VoteVisibility::Open => read_until_period(rest)?,
    };
    Some(ParsedVoteOpener {
        rest: after,
        choice_text,
        voter_scope,
        visibility,
    })
}

/// Parse a single "For each ..." clause. Two shapes are accepted:
///
/// 1. `"for each <choice> vote, <effect>."`            (Tivit / classic council's-dilemma)
/// 2. `"for each <player-noun> who chose <choice>, <effect>."` (Master of Ceremonies)
///
/// Returns the unconsumed remainder, the matched choice (lowercase), the
/// inner effect text, and a flag indicating whether the clause was the
/// "who chose" shape (whose body reads "that player" as the scoped chooser).
///
/// Whitespace handling:
/// * Accepts both upper- and lowercase "For"/"for".
/// * Consumes a trailing period if present.
fn parse_for_each_vote_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, (String, &'a str, bool))> {
    // Case-insensitive opener; operates directly on original-case input so
    // downstream slices preserve casing without offset arithmetic.
    let res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), tag_no_case("for each ")).parse(input);
    let (rest_after_for, ()) = res.ok()?;

    // Try the "<player-noun> who chose <choice>, " shape first — its prefix
    // is alphabetic-leading just like the simple "<choice> vote, " shape, so
    // a successful match here unambiguously names the chooser shape.
    if let Some((after_clause, choice_lower)) =
        parse_who_chose_player_clause(rest_after_for, choices)
    {
        let (effect_text, rest) = read_effect_until_next_clause(after_clause);
        return Some((rest, (choice_lower, effect_text, true)));
    }

    // Fallback: classic "<choice> vote, <effect>" shape. The choice is read
    // whole, so a multi-word choice ("For each Redhorn Pass vote, …") matches.
    let (after_choice, idx) = parse_choice_name(rest_after_for, choices).ok()?;
    let choice_lower = choices[idx].clone();
    // Consume " vote, " (singular) — plural "votes" would imply the resolver
    // re-tally pattern that Council's dilemma never uses; reject to keep the
    // detector tight.
    let (after_vote, _): (&str, &str) = tag::<_, _, OracleError<'_>>(" vote, ")
        .parse(after_choice)
        .ok()?;
    // Read up to terminator: either next "For each " OR end-of-string,
    // stripping trailing period.
    let (effect_text, rest) = read_effect_until_next_clause(after_vote);
    Some((rest, (choice_lower, effect_text, false)))
}

/// Parse a single "Each <choice> <effect>." clause used by Battlebond's
/// friend-or-foe cards (no explicit CR section): Pir's Whim, Khorvath's
/// Fury, Regna's Sanction, Virtus's Maneuver, Zndrsplt's Judgment. The
/// `<choice>` token must be a member of the parent vote's `choices` list
/// (canonically `["friend", "foe"]`).
///
/// Shape: `"Each <choice> <effect>."` — case-insensitive on `"Each"`.
///
/// Returns the unconsumed remainder, the matched choice (lowercase), the
/// inner effect text, and `who_chose=true` (the per-class fan-out always
/// routes via `PlayerFilter::VotedFor`).
///
/// Distinct from `parse_for_each_vote_clause`: that helper recognizes
/// `"For each <choice> vote, <effect>"` and `"For each player who chose
/// <choice>, <effect>"`. The bare-`"Each <choice>"` shape only fires
/// under `VoterScope::ControllerLabels`; otherwise it would false-match
/// general "Each creature..." imperatives.
fn parse_each_class_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, (String, &'a str, bool))> {
    // Case-insensitive opener; operates directly on original-case input.
    let res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), tag_no_case("each ")).parse(input);
    let (after_each, ()) = res.ok()?;
    // Read the choice token and confirm it's a valid class.
    let (choice, after_choice) = read_word(after_each)?;
    let choice_lower = choice.to_lowercase();
    if !choices.iter().any(|c| c == &choice_lower) {
        return None;
    }
    // Consume the single space between the class label and the verb. The
    // body extends until the next `"Each "` (start of the sibling class
    // clause) or end of input. Strip the trailing period.
    let (after_space, _): (&str, &str) =
        tag::<_, _, OracleError<'_>>(" ").parse(after_choice).ok()?;
    let (effect_text, rest) = read_effect_until_each_class(after_space, choices);
    Some((rest, (choice_lower, effect_text, true)))
}

/// Battlebond friend-or-foe (no explicit CR section; CR 120.3 + CR 608.2c for the
/// damage): a class clause whose class names the damage RECIPIENT instead of the
/// sentence subject — Khorvath's Fury: "~ deals damage to each foe equal to the
/// number of cards in their hand." The sentence fans out over the players with
/// that label like "Each <choice> <effect>", so the body is restated on the
/// iterated player: "~ deals damage to that player <tail>" (the per-choice body
/// is parsed with that player as the "that player" / "their" antecedent).
fn parse_damage_to_each_class_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, (String, String, bool))> {
    let (before, after_head) = scan_split_at_phrase(input, |i| {
        tag_no_case::<_, _, OracleError<'_>>("deals damage to each ").parse(i)
    })?;
    // The subject must sit in the same sentence as the verb.
    let subject = before.trim_end();
    if subject.is_empty() || subject.contains('.') {
        return None;
    }
    let (after_head, _) = tag_no_case::<_, _, OracleError<'_>>("deals damage to each ")
        .parse(after_head)
        .ok()?;
    let (choice, after_choice) = read_word(after_head)?;
    let choice_lower = choice.to_lowercase();
    if !choices.iter().any(|c| c == &choice_lower) {
        return None;
    }
    let (after_space, _): (&str, &str) =
        tag::<_, _, OracleError<'_>>(" ").parse(after_choice).ok()?;
    let (tail, rest) = read_effect_until_each_class(after_space, choices);
    let body = format!("{subject} deals damage to that player {tail}");
    Some((rest, (choice_lower, body, true)))
}

/// CR 608.2c + CR 109.5: re-reads a Battlebond class body under the "each player"
/// subject, so every instruction of the body ("discards …, then draws …") gets the
/// per-player scope and the possessives ("their hand") bind to the iterated
/// player, then narrows that scope from all players to the players labeled with
/// `choices[idx]`. `None` when the re-read is not a fully parsed per-player chain.
fn parse_class_body_as_each_player(
    body: &str,
    kind: AbilityKind,
    idx: usize,
) -> Option<Lowered<AbilityDefinition>> {
    fn narrow(def: &mut AbilityDefinition, idx: usize) -> bool {
        if matches!(*def.effect, Effect::Unimplemented { .. }) {
            return false;
        }
        if def.player_scope == Some(PlayerFilter::All) {
            def.player_scope = Some(PlayerFilter::VotedFor {
                choice_index: idx as u32,
            });
        }
        match def.sub_ability.as_deref_mut() {
            Some(sub) => narrow(sub, idx),
            None => true,
        }
    }
    let text = format!("each player {body}");
    let mut parsed =
        parse_effect_chain_with_context_and_provenance(&text, kind, &mut ParseContext::default());
    if parsed.value.player_scope != Some(PlayerFilter::All) {
        return None;
    }
    narrow(&mut parsed.value, idx).then_some(parsed)
}

/// Read maximally up to the next `"Each <choice>"` clause or end of input,
/// where `<choice>` is a member of the parent vote's `choices` list. Strips
/// trailing period.
///
/// Implementation: a single nom combinator (`tag_no_case("each ")` →
/// `take_while1` for the class word → verify membership and trailing space)
/// is tried at every word boundary in `input` via `scan_split_at_phrase`.
/// The dynamic `choices` vocabulary is handled by `take_while1` + an inline
/// membership check rather than `alt()`, because `alt()` requires a static
/// tuple of branches.
///
/// This prevents false positives on intra-body phrases like
/// `"on each creature they control"` (Regna's Sanction friend body) where
/// `"each"` is the distributive quantifier inside an imperative, not the
/// start of a sibling class clause: `take_while1` reads "creature", which
/// fails the class-label membership check.
fn read_effect_until_each_class<'a>(input: &'a str, choices: &[String]) -> (&'a str, &'a str) {
    let is_word_char = |c: char| c.is_alphanumeric() || c == '\'' || c == '-';
    let try_each_class_marker = |i: &'a str| -> nom::IResult<&'a str, (), OracleError<'a>> {
        // A "~ deals damage to each <choice>" sentence opens the sibling class
        // clause at its subject (see `parse_damage_to_each_class_clause`).
        let i = match tag::<_, _, OracleError<'a>>("~ deals damage to ").parse(i) {
            Ok((after, _)) => after,
            Err(_) => i,
        };
        let (after_each, _) = tag_no_case::<_, _, OracleError<'a>>("each ").parse(i)?;
        let (after_word, word) =
            take_while1::<_, _, OracleError<'a>>(is_word_char).parse(after_each)?;
        let (_, _) = tag::<_, _, OracleError<'a>>(" ").parse(after_word)?;
        if !choices.iter().any(|c| c.eq_ignore_ascii_case(word)) {
            return Err(nom::Err::Error(nom::error::Error::new(
                i,
                nom::error::ErrorKind::Verify,
            )));
        }
        Ok((after_word, ()))
    };
    let (head, tail) = scan_split_at_phrase(input, try_each_class_marker).unwrap_or((input, ""));
    let head_trimmed = head.trim_end();
    // allow-noncombinator: structural period strip on pre-extracted sentence clause
    let head_no_period = head_trimmed.strip_suffix('.').unwrap_or(head_trimmed);
    (head_no_period.trim(), tail.trim_start())
}

/// CR 608.2c: a per-choice body that runs once for each player who chose its
/// option (a "who chose" clause, run once per ballot with the chooser as the
/// scoped player; or a friend-or-foe label) is parsed with that player as its
/// third-person antecedent, so "that player", "they control" and a "they" that
/// acts as a player name that player; a "they" that a continuous modification
/// affects right after a clause acting on an object set ("Untap those creatures
/// and they gain haste") names that set (`subject.rs` · `resolve_they_pronoun`).
/// A body that does not fan out (`None`) parses on a default context.
fn parse_per_choice_body(
    text: &str,
    kind: AbilityKind,
    scope: Option<ControllerRef>,
) -> Lowered<AbilityDefinition> {
    let mut ctx = ParseContext::default();
    match scope {
        Some(scope) => ctx.with_player_scope(scope, |ctx| {
            parse_effect_chain_with_context_and_provenance(text, kind, ctx)
        }),
        None => parse_effect_chain_with_context_and_provenance(text, kind, &mut ctx),
    }
}

/// Parse the "who chose" sub-shape of a `for each ...` clause:
///
///   `"<player-noun> who chose <choice>, "`
///
/// where `<player-noun>` is `"player"` or `"opponent"` and `<choice>` must
/// be a member of the parent vote's `choices` list. Returns the remainder
/// after the trailing `", "` and the matched choice (lowercase).
fn parse_who_chose_player_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, String)> {
    let res: nom::IResult<&'a str, (), OracleError<'a>> =
        value((), alt((tag_no_case("player"), tag_no_case("opponent")))).parse(input);
    let (after_noun, ()) = res.ok()?;
    let (after_who, _): (&str, &str) = tag_no_case::<_, _, OracleError<'_>>(" who chose ")
        .parse(after_noun)
        .ok()?;
    let (choice_word, after_choice) = read_word(after_who)?;
    let choice_lower = choice_word.to_lowercase();
    if !choices.iter().any(|c| c == &choice_lower) {
        return None;
    }
    let (after_comma, _): (&str, &str) = tag::<_, _, OracleError<'_>>(", ")
        .parse(after_choice)
        .ok()?;
    Some((after_comma, choice_lower))
}

/// Read a maximal prefix up to (but not including) the next "For each "
/// clause or end of input. Strips a trailing period from the consumed slice.
///
/// `scan_split_at_phrase` + `tag_no_case` is the idiomatic combinator pair
/// for "split at the next word-boundary occurrence of <phrase>": it tries
/// the combinator at every word boundary and returns the split point on
/// the first match.
fn read_effect_until_next_clause(input: &str) -> (&str, &str) {
    let (head, tail) = scan_split_at_phrase(input, |i| {
        tag_no_case::<_, _, OracleError<'_>>("for each ").parse(i)
    })
    .unwrap_or((input, ""));
    let head_trimmed = head.trim_end();
    // allow-noncombinator: structural period strip on pre-extracted sentence clause
    let head_no_period = head_trimmed.strip_suffix('.').unwrap_or(head_trimmed);
    (head_no_period.trim(), tail.trim_start())
}

/// Parse one aggregate-tally per-choice clause (Emissary Green):
///
///   `"<effect ...a number of <X>...> equal to [<multiplier>] the number of <choice> votes."`
///
/// Canonical bodies:
///   * "You create a number of Treasure tokens equal to twice the number of profit votes."
///   * "Put a number of +1/+1 counters on each creature you control equal to the number of security votes."
///
/// The per-vote multiplier ("twice" → 2, "<n> times" → n, absent → 1) scales
/// the typed `QuantityRef::VoteCount` the caller binds into the effect's count
/// slot. The Vote resolver runs an aggregate-count body once and `resolve_ref`
/// sums the full tally (CR 701.38 + CR 608.2c), so the bound count yields
/// `multiplier × votes` total — exactly the aggregate the Oracle text describes.
///
/// Returns `(remainder_after_sentence, choice_lowercase, effect_head, multiplier)`,
/// where `effect_head` is the effect text preceding the "equal to ... votes"
/// tally suffix (still carrying its "a number of <X>" placeholder count, which
/// the caller rebinds). `None` when the clause is not in this shape, letting the
/// caller fall through.
fn parse_aggregate_tally_clause<'a>(
    input: &'a str,
    choices: &[String],
) -> Option<(&'a str, String, &'a str, u32)> {
    let (sentence, rest) = read_sentence(input);
    // Locate "equal to [<multiplier>] the number of <choice> votes" at a word
    // boundary via a single combinator; `scan_preceded` returns the head before
    // the match, the parsed (choice, multiplier), and the post-match remainder.
    let suffix = |i: &'a str| -> nom::IResult<&'a str, (String, u32), OracleError<'a>> {
        let (i, _) = tag_no_case("equal to ").parse(i)?;
        let (i, multiplier) = parse_tally_multiplier(i)?;
        let (i, _) = tag_no_case("the number of ").parse(i)?;
        let (i, choice) =
            take_while1(|c: char| c.is_alphanumeric() || c == '\'' || c == '-').parse(i)?;
        if !choices.iter().any(|c| c.eq_ignore_ascii_case(choice)) {
            return Err(nom::Err::Error(nom::error::Error::new(
                i,
                nom::error::ErrorKind::Verify,
            )));
        }
        let (i, _) = tag_no_case(" votes").parse(i)?;
        Ok((i, (choice.to_lowercase(), multiplier)))
    };
    let (head, (choice, multiplier), tail) = scan_preceded(sentence, suffix)?;
    // The tally clause must be the sentence suffix — reject trailing text we
    // are not modeling (keeps the detector tight).
    if !tail.trim().is_empty() {
        return None;
    }
    Some((rest, choice, head.trim_end(), multiplier))
}

/// Parse a trailing-suffix aggregate vote clause — the sibling of
/// [`parse_aggregate_tally_clause`] for the `"<effect> for each <choice> vote"`
/// shape, where the tally tail FOLLOWS the effect instead of preceding it.
///
/// Canonical body (Truth or Consequences):
///   `"Then choose an opponent at random. ~ deals 3 damage to that player for each consequences vote."`
///
/// Two optional pieces:
/// 1. A leading `"[then ]choose a(n) (opponent|player) at random. "` setup
///    sentence. When present its `ChoiceType` is returned so the caller can hoist
///    an `Effect::Choose { selection: Random, persist }` to wrap the Vote
///    (CR 608.2d random selection; CR 102.2 opponent). The `"that player"` anaphor
///    in the effect body — which `parse_effect_chain_with_context` lowers to
///    `TargetFilter::TriggeringPlayer` — is then retargeted to
///    `TargetFilter::SourceChosenPlayer` so the damage resolves against the
///    persisted chosen player (CR 608.2c).
/// 2. A per-unit multiplier carried by the parsed effect's own count/amount slot
///    (`"deals 3 damage ..."` → 3 per vote; `"create a Treasure token ..."` → 1
///    per vote). The slot is rebound to
///    `QuantityRef::VoteCount { choice_index }` scaled by that multiplier, so the
///    aggregate body resolves ONCE and `resolve_ref` sums the full tally
///    (CR 701.38 + CR 608.2c), yielding `multiplier × votes`.
///
/// Returns `(remainder, choice_index, parsed_def, setup_choice_type)`, or `None`
/// when the clause is not in this shape (so the caller falls through to the
/// prefix aggregate parser).
fn parse_vote_for_each_suffix_clause<'a>(
    input: &'a str,
    choices: &[String],
    kind: AbilityKind,
) -> Option<(
    &'a str,
    usize,
    Lowered<AbilityDefinition>,
    Option<ChoiceType>,
)> {
    // 1. Optional "[then ]choose a(n) opponent/player at random. " setup. The
    //    whole tuple is `opt`-wrapped, so when the leading "then " matches but the
    //    "choose ... at random" alternative does not, nom restores the original
    //    input (the "then " is not consumed) and `setup` is `None`.
    let setup_res: nom::IResult<&'a str, Option<ChoiceType>, OracleError<'a>> = opt((
        opt(tag_no_case("then ")),
        alt((
            value(
                ChoiceType::opponent(),
                tag_no_case("choose an opponent at random"),
            ),
            value(
                ChoiceType::player(),
                tag_no_case("choose a player at random"),
            ),
        )),
        tag(". "),
    ))
    .map(|opt_tuple| opt_tuple.map(|(_, ct, _)| ct))
    .parse(input);
    let (after_setup, setup) = setup_res.ok()?;

    // 2. Read the effect sentence and locate the trailing "for each <choice>
    //    vote" tally at a word boundary; it must be the sentence suffix.
    let (sentence, rest) = read_sentence(after_setup);
    let (head, idx, tail) = scan_preceded(sentence, |i| parse_for_each_vote_suffix(i, choices))?;
    let head = head.trim_end();
    if head.is_empty() {
        return None;
    }
    // CR 608.2c: a ", then <instruction>" after the tally in the same sentence
    // continues the tallied instruction ("You mill a card for each past vote,
    // then ~ deals damage to each opponent equal to the total mana value of
    // cards milled this way." — Fateful Tempest). One naming a choice is a
    // second tally this clause does not model.
    let same_sentence = match tail.trim() {
        "" => String::new(),
        tail => {
            let (then, _) = tag::<_, _, OracleError<'_>>(", then ").parse(tail).ok()?;
            if scan_at_word_boundaries(then, |i| parse_choice_name(i, choices)).is_some() {
                return None;
            }
            format!(", then {then}")
        }
    };
    let (body, rest) =
        absorb_vote_clause_continuations(&format!("{head}{same_sentence}"), rest, choices);

    // 3. Parse the effect head and bind the scaled vote count into its magnitude.
    //    CR 608.2c: an effect exposing no bindable count slot is a strict-failure
    //    (fall through via `?`) rather than a silent mis-parse — mirrors the
    //    prefix aggregate clause.
    let mut parsed =
        parse_effect_chain_with_context_and_provenance(&body, kind, &mut ParseContext::default());
    bind_vote_count_aggregate(&mut parsed.value, idx)?;

    // 4. When a random "choose <player>" setup was hoisted to wrap the Vote, the
    //    "that player" anaphor (lowered to TriggeringPlayer) refers to the
    //    persisted chosen player; retarget it so the damage resolves against that
    //    choice (CR 608.2c + CR 120.1).
    if setup.is_some() {
        retarget_that_player_to_chosen(parsed.value.effect.as_mut());
    }

    Some((rest, idx, parsed, setup))
}

/// Retarget a `"that player"` anaphor (`TargetFilter::TriggeringPlayer`) to the
/// persisted chosen player (`TargetFilter::SourceChosenPlayer`) on a
/// player-directed effect. Used after a random "choose an opponent" setup is
/// hoisted to wrap the Vote: the damage clause's recipient is the chosen
/// opponent, recorded as `ChosenAttribute::Player` and resolved by
/// `deal_damage::player_context_target`. Only `Effect::DealDamage` carries this
/// anaphor in the suffix-vote class today; extend with new arms as new shapes
/// ship.
///
/// CR 608.2c: the controller follows instructions in order written; later text
/// ("that player") modifies the meaning of earlier text by referring back to the
/// player chosen in the preceding "choose an opponent at random" instruction.
fn retarget_that_player_to_chosen(effect: &mut Effect) {
    if let Effect::DealDamage { target, .. } = effect {
        if matches!(target, TargetFilter::TriggeringPlayer) {
            *target = TargetFilter::SourceChosenPlayer;
        }
    }
}

/// Parse the optional per-vote multiplier preceding "the number of <choice>
/// votes": `"twice "` → 2, `"<n> times "` → n (digit or English word), and an
/// absent multiplier → 1. Always succeeds so it composes inside the tally
/// combinator.
fn parse_tally_multiplier(input: &str) -> OracleResult<'_, u32> {
    alt((
        value(2u32, tag_no_case("twice ")),
        map((parse_number, tag_no_case(" times ")), |(n, _)| n),
        success(1u32),
    ))
    .parse(input)
}

/// Split the input at the first period: returns `(sentence, remainder)` with
/// surrounding whitespace trimmed. The final clause may lack a trailing period,
/// in which case the whole input is the sentence and the remainder is empty.
fn read_sentence(input: &str) -> (&str, &str) {
    match input.find('.') {
        Some(idx) => (input[..idx].trim(), input[idx + 1..].trim_start()),
        None => (input.trim(), ""),
    }
}

/// Read a word (alphanumeric + apostrophes). Returns (word, remainder).
fn read_word(input: &str) -> Option<(&str, &str)> {
    let end = input
        .char_indices()
        .find(|(_, c)| !c.is_alphanumeric() && *c != '\'' && *c != '-')
        .map(|(i, _)| i)
        .unwrap_or(input.len());
    if end == 0 {
        return None;
    }
    Some((&input[..end], &input[end..]))
}

/// Read characters up to and including a period; return the substring before
/// the period and the remainder after it.
fn read_until_period(input: &str) -> Option<(&str, &str)> {
    let idx = input.find('.')?;
    Some((&input[idx + 1..], &input[..idx]))
}

/// CR 701.38: Recover the named vote choices from a vote body's tally
/// references when the opener's choice list was lost to card-name normalization
/// (a card named after its own choices — Truth or Consequences — has "truth or
/// consequences" replaced by `~`). Scans the body at word boundaries for
/// "the number of <word> vote[s]" and "for each <word> vote[s]", collecting the
/// referenced choice words in first-seen order (deduplicated).
fn recover_choices_from_body(body: &str) -> Vec<String> {
    let mut choices: Vec<String> = Vec::new();
    let mut remaining = body;
    while !remaining.is_empty() {
        if let Ok((_, word)) = parse_vote_ref_word(remaining) {
            let w = word.to_lowercase();
            // allow-noncombinator: Vec membership dedup, not parsing dispatch
            if !choices.contains(&w) {
                choices.push(w);
            }
        }
        // allow-noncombinator: word-boundary scan advance (PATTERNS.md §9 scanning loop)
        remaining = remaining
            .find(' ')
            .map_or("", |idx| remaining[idx + 1..].trim_start());
    }
    choices
}

/// Match a leading vote-count reference — "the number of <word> vote[s]" or
/// "for each <word> vote[s]" — returning the referenced choice word.
fn parse_vote_ref_word(i: &str) -> nom::IResult<&str, &str, OracleError<'_>> {
    let (i, _) = alt((tag_no_case("the number of "), tag_no_case("for each "))).parse(i)?;
    let (i, word) = take_while1(|c: char| c.is_alphanumeric() || c == '\'' || c == '-').parse(i)?;
    let (i, _) = tag_no_case(" vote").parse(i)?;
    let (i, _) = opt(tag_no_case("s")).parse(i)?;
    Ok((i, word))
}

/// CR 701.38b: Split a list of multi-word named choices ("Redhorn Pass or
/// Mines of Moria") into lowercase choices. A phrase list is also how an
/// object vote's candidate pool reads ("an artifact or creature"), so the
/// list counts as named choices only when the vote body refers to every one of
/// them as a "<choice> vote" — the per-vote tally that only named choices have.
fn split_named_phrase_choices(input: &str, body: &str) -> Option<Vec<String>> {
    let lower = input.trim().to_lowercase();
    let (_, choices) = all_consuming(separated_list1(choice_separator, choice_phrase))
        .parse(lower.as_str())
        .ok()?;
    if choices.len() < 2 {
        return None;
    }
    let referenced = |choice: &str| {
        scan_at_word_boundaries(body, |i| {
            (
                tag_no_case::<_, _, OracleError<'_>>(choice),
                tag_no_case(" vote"),
            )
                .parse(i)
        })
        .is_some()
    };
    choices
        .iter()
        .all(|choice| referenced(choice))
        .then(|| choices.iter().map(|choice| choice.to_string()).collect())
}

/// A named choice: words joined by single spaces, none of them "or".
fn choice_phrase(i: &str) -> OracleResult<'_, &str> {
    recognize(separated_list1(tag(" "), choice_word)).parse(i)
}

fn choice_word(i: &str) -> OracleResult<'_, &str> {
    verify(
        take_while1(|c: char| c.is_alphanumeric() || c == '\'' || c == '-'),
        |w: &str| w != "or",
    )
    .parse(i)
}

/// The separators of a choice list: "a or b", "a, b, or c", "a, b".
fn choice_separator(i: &str) -> OracleResult<'_, &str> {
    alt((tag(", or "), tag(" or "), tag(", "))).parse(i)
}

/// Split a list like "evidence or bribery" or "guards, hounds, or dragons"
/// into individual lowercase choices. Returns `None` if fewer than two
/// choices were found.
///
/// Uses nom to consume word tokens separated by `", or "`, `" or "`, or `", "` —
/// handling the standard MTG list formats without string-splitting on raw bytes.
fn split_choices(input: &str) -> Option<Vec<String>> {
    let lower = input.trim().to_lowercase();
    if lower.is_empty() {
        return None;
    }
    let word_chars = |c: char| c.is_alphanumeric() || c == '\'' || c == '-';
    let mut choices: Vec<String> = Vec::new();
    let mut rest: &str = lower.as_str();
    loop {
        let (after_word, word) =
            nom::bytes::complete::take_while1::<_, &str, OracleError<'_>>(word_chars)
                .parse(rest)
                .ok()?;
        choices.push(word.to_string());
        rest = after_word;
        if rest.is_empty() {
            break;
        }
        // Consume separator; try longest match first to avoid partial matches.
        let sep_res: nom::IResult<&str, (), OracleError<'_>> =
            value((), alt((tag(", or "), tag(" or "), tag(", ")))).parse(rest);
        let (after_sep, ()) = sep_res.ok()?;
        rest = after_sep;
    }
    if choices.len() < 2 {
        return None;
    }
    Some(choices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ability::{TargetFilter, TypedFilter};

    #[test]
    fn parses_tivit_vote_block() {
        let text = "starting with you, each player votes for evidence or bribery. For each evidence vote, investigate. For each bribery vote, create a Treasure token.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                starting_with,
                voter_scope,
                ..
            } => {
                assert_eq!(
                    choices,
                    &vec!["evidence".to_string(), "bribery".to_string()]
                );
                assert_eq!(per_choice_effect.len(), 2);
                assert_eq!(starting_with, ControllerRef::You);
                assert_eq!(voter_scope, VoterScope::AllPlayers);
                // First per-choice = Investigate
                assert!(matches!(*per_choice_effect[0].effect, Effect::Investigate));
                // Second per-choice = Token (Treasure)
                assert!(matches!(*per_choice_effect[1].effect, Effect::Token { .. }));
                // Classic Tivit shape: per-choice sub-effects do not carry a
                // VotedFor scope (they fan out per-vote, not per-voter).
                assert!(per_choice_effect[0].player_scope.is_none());
                assert!(per_choice_effect[1].player_scope.is_none());
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// CR 800.4g: Master of Ceremonies's full upkeep-trigger body — three
    /// choices, `EachOpponent` voter scope, and "for each player who chose X,
    /// you and that player each Y" per-choice clauses. This is the canonical
    /// regression test for the bug fix this module was generalized to support.
    #[test]
    fn parses_master_of_ceremonies_vote_block() {
        let text = "each opponent chooses money, friends, or secrets. For each player who chose money, you and that player each create a Treasure token. For each player who chose friends, you and that player each create a 1/1 green and white Citizen creature token. For each player who chose secrets, you and that player each draw a card.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                voter_scope,
                ..
            } => {
                assert_eq!(
                    choices,
                    &vec![
                        "money".to_string(),
                        "friends".to_string(),
                        "secrets".to_string()
                    ]
                );
                assert_eq!(voter_scope, VoterScope::EachOpponent);
                assert_eq!(per_choice_effect.len(), 3);
                // CR 608.2c + CR 701.38c: each per-choice body runs once per
                // ballot, with the chooser as the scoped player; no body fans
                // out with the chooser as the acting controller.
                for body in per_choice_effect {
                    assert_eq!(body.player_scope, None);
                }

                // CR 109.5: Each per-choice body has been distributed by the
                // compound-subject combinator. The top-level effect's recipient
                // is `OriginalController`; the second half is in `sub_ability`
                // with `ScopedPlayer`.
                let assert_distributed = |idx: usize, label: &str| {
                    let body = &per_choice_effect[idx];
                    let top_target = match &*body.effect {
                        Effect::Token { owner, .. } => owner.clone(),
                        Effect::Draw { target, .. } => target.clone(),
                        other => panic!("[{}] unexpected per_choice top effect {:?}", label, other),
                    };
                    assert_eq!(
                        top_target,
                        TargetFilter::OriginalController,
                        "[{}] top half must target OriginalController",
                        label
                    );
                    let sub = body
                        .sub_ability
                        .as_ref()
                        .unwrap_or_else(|| panic!("[{}] expected per_choice sub_ability", label));
                    let sub_target = match &*sub.effect {
                        Effect::Token { owner, .. } => owner.clone(),
                        Effect::Draw { target, .. } => target.clone(),
                        other => panic!("[{}] unexpected per_choice sub effect {:?}", label, other),
                    };
                    assert_eq!(
                        sub_target,
                        TargetFilter::ScopedPlayer,
                        "[{}] sub half must target ScopedPlayer",
                        label
                    );
                };
                assert_distributed(0, "money");
                assert_distributed(1, "friends");
                assert_distributed(2, "secrets");
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// Two-choice variant of the "each opponent chooses ..." pattern.
    #[test]
    fn parses_each_opponent_chooses_two_options() {
        let text = "each opponent chooses left or right. For each player who chose left, you and that player each draw a card. For each player who chose right, you and that player each draw a card.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                voter_scope,
                ..
            } => {
                assert_eq!(choices, &vec!["left".to_string(), "right".to_string()]);
                assert_eq!(voter_scope, VoterScope::EachOpponent);
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// Three-choice variant of the "each opponent chooses ..." pattern.
    #[test]
    fn parses_each_opponent_chooses_three_options() {
        let text = "each opponent chooses one, two, or three. For each player who chose one, you and that player each draw a card. For each player who chose two, you and that player each draw a card. For each player who chose three, you and that player each draw a card.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                voter_scope,
                ref per_choice_effect,
                ..
            } => {
                assert_eq!(choices.len(), 3);
                assert_eq!(per_choice_effect.len(), 3);
                assert_eq!(voter_scope, VoterScope::EachOpponent);
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// Single-choice opener must be rejected — `parse_vote_block` requires
    /// at least two choices to avoid false-positives on unrelated text.
    #[test]
    fn rejects_each_opponent_with_only_one_choice() {
        let text = "each opponent chooses money. For each player who chose money, you and that player each draw a card.";
        // `split_choices` requires N>=2 — single-choice input fails the
        // detector outright.
        assert!(parse_vote_block(text, AbilityKind::Spell).is_none());
    }

    /// Regression: serialized vote effects from the previous schema
    /// (without `voter_scope`) deserialize as `VoterScope::AllPlayers`.
    /// We don't have direct access to a stale JSON blob here; instead,
    /// confirm the classic "starting with you, each player votes for ..."
    /// path produces `AllPlayers`, which is what the serde default emits.
    #[test]
    fn tivit_test_still_passes_with_default_voter_scope() {
        let text = "starting with you, each player votes for evidence or bribery. For each evidence vote, investigate. For each bribery vote, create a Treasure token.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        if let Effect::Vote { voter_scope, .. } = *def.effect {
            assert_eq!(voter_scope, VoterScope::AllPlayers);
        } else {
            panic!("expected Vote effect");
        }
    }

    /// Direct unit test for the "<player-noun> who chose <choice>, " sub-clause.
    #[test]
    fn parses_for_each_player_who_chose_money_clause() {
        let choices = vec!["money".to_string(), "friends".to_string()];
        let (rest, choice) =
            parse_who_chose_player_clause("player who chose money, do stuff", &choices)
                .expect("clause parses");
        assert_eq!(choice, "money");
        assert_eq!(rest, "do stuff");
        // Same with "opponent".
        let (rest2, choice2) =
            parse_who_chose_player_clause("opponent who chose friends, draw a card", &choices)
                .expect("clause parses");
        assert_eq!(choice2, "friends");
        assert_eq!(rest2, "draw a card");
    }

    /// Regression: existing N=3 voting card (Capital Punishment is the public
    /// reference; here we use its grammatical shape with stand-in choices).
    #[test]
    fn parses_capital_punishment_three_choice_vote() {
        let text = "starting with you, each player votes for first, second, or third. For each first vote, draw a card. For each second vote, investigate. For each third vote, create a Treasure token.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                voter_scope,
                ref per_choice_effect,
                ..
            } => {
                assert_eq!(choices.len(), 3);
                assert_eq!(per_choice_effect.len(), 3);
                assert_eq!(voter_scope, VoterScope::AllPlayers);
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    #[test]
    fn rejects_non_vote_text() {
        assert!(parse_vote_block("Draw a card.", AbilityKind::Spell).is_none());
    }

    /// CR 701.38 + CR 122.1 + CR 608.2c: Emissary Green's aggregate-tally vote.
    /// The per-choice effects reference the vote count via "a number of … equal
    /// to [twice] the number of <choice> votes" rather than the classic "For
    /// each <choice> vote, …" repetition. Each per-choice sub-effect's count
    /// slot is bound to a typed `QuantityRef::VoteCount { choice_index }` (scaled
    /// by the per-vote multiplier), and must NOT be VotedFor-scoped
    /// (controller-performed). The Vote resolver runs an aggregate-count body
    /// once; `resolve_ref` sums the full tally so `multiplier × votes` results.
    #[test]
    fn parses_emissary_green_aggregate_vote_block() {
        use crate::types::ability::{QuantityExpr, QuantityRef};
        let text = "starting with you, each player votes for profit or security. \
                    You create a number of Treasure tokens equal to twice the number of profit votes. \
                    Put a number of +1/+1 counters on each creature you control equal to the number of security votes.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                starting_with,
                voter_scope,
                ..
            } => {
                assert_eq!(choices, &vec!["profit".to_string(), "security".to_string()]);
                assert_eq!(starting_with, ControllerRef::You);
                assert_eq!(voter_scope, VoterScope::AllPlayers);
                assert_eq!(per_choice_effect.len(), 2);

                // profit → "create Treasure tokens", count = 2 × VoteCount{0}
                // (the "twice" multiplier scales the profit tally). scaled_by(2)
                // wraps the dynamic ref in Multiply.
                match &*per_choice_effect[0].effect {
                    Effect::Token { name, count, .. } => {
                        assert_eq!(name, "Treasure");
                        assert_eq!(
                            *count,
                            QuantityExpr::Multiply {
                                factor: 2,
                                inner: Box::new(QuantityExpr::Ref {
                                    qty: QuantityRef::VoteCount {
                                        choice_index: Some(0)
                                    },
                                }),
                            }
                        );
                    }
                    other => panic!("expected profit → Token, got {:?}", other),
                }
                // security → "put +1/+1 counters on each creature you control",
                // count = VoteCount{1} (multiplier 1 is identity, so scaled_by
                // returns the bare ref).
                match &*per_choice_effect[1].effect {
                    Effect::PutCounterAll { count, target, .. } => {
                        assert_eq!(
                            *count,
                            QuantityExpr::Ref {
                                qty: QuantityRef::VoteCount {
                                    choice_index: Some(1)
                                },
                            }
                        );
                        match target {
                            TargetFilter::Typed(tf) => {
                                assert_eq!(tf.controller, Some(ControllerRef::You));
                                assert!(
                                    tf.type_filters.iter().any(|t| matches!(
                                        t,
                                        crate::types::ability::TypeFilter::Creature
                                    )),
                                    "expected a Creature type filter, got {:?}",
                                    tf.type_filters
                                );
                            }
                            other => panic!("expected Typed creature target, got {:?}", other),
                        }
                    }
                    other => panic!("expected security → PutCounterAll, got {:?}", other),
                }

                // Controller-performed: no per-voter fan-out wiring.
                assert!(per_choice_effect[0].player_scope.is_none());
                assert!(per_choice_effect[1].player_scope.is_none());
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    #[test]
    fn parse_tally_multiplier_covers_twice_times_and_default() {
        // "twice " → 2
        let (rest, m) = parse_tally_multiplier("twice the number of profit votes").unwrap();
        assert_eq!(m, 2);
        assert_eq!(rest, "the number of profit votes");
        // "three times " → 3 (English word via parse_number)
        let (rest, m) = parse_tally_multiplier("three times the number of x votes").unwrap();
        assert_eq!(m, 3);
        assert_eq!(rest, "the number of x votes");
        // "4 times " → 4 (digit)
        let (_, m) = parse_tally_multiplier("4 times the number of x votes").unwrap();
        assert_eq!(m, 4);
        // absent → 1, consuming nothing
        let (rest, m) = parse_tally_multiplier("the number of security votes").unwrap();
        assert_eq!(m, 1);
        assert_eq!(rest, "the number of security votes");
    }

    /// CR 608.2c + CR 701.38: Documented parser gap (R5 in the
    /// implementation plan). The Master of Ceremonies vote skeleton parses
    /// correctly (see `parses_master_of_ceremonies_vote_block`), but the
    /// per-choice effect text "you and that player each create a Treasure
    /// token" is NOT yet distributed into a 2-element chain by
    /// `parse_effect_chain_with_context`.
    ///
    /// The current parser produces:
    ///   * top effect: `Effect::Unimplemented { name: "you", description: "you" }`
    ///   * sub_ability: `Effect::Draw { count: 1, target: Any }` (subject lost)
    ///
    /// The architecturally correct fix is to teach `oracle_effect` to
    /// recognize "<player-noun-A> and <player-noun-B> each Y" and emit a
    /// chain of two parallel sub-effects (one targeting `Controller`, one
    /// targeting `ScopedPlayer`/the recorded voter). That work is non-trivial
    /// new parser infrastructure (a new combinator + scoped-player wiring)
    /// and is therefore out of scope for this PR per the plan's R5 risk
    /// gate. Tracked as a follow-up.
    ///
    /// This test pins the current behavior so the gap is visible in the
    /// test suite and so any future fix updates this assertion in lockstep.
    /// CR 109.5 + CR 608.2c + CR 800.4g: "you and that player each Y" must
    /// distribute the body across two recipients. The first half is targeted
    /// at `OriginalController` (the printed ability controller); the second
    /// half is targeted at `ScopedPlayer` (the iterated voter from
    /// `PlayerFilter::VotedFor`). Halves chain via `sub_ability`.
    ///
    /// This was originally a documented gap test that pinned `Unimplemented`;
    /// it is now the positive regression for the R5 distribution combinator.
    #[test]
    fn parser_distributes_you_and_that_player_each_draw() {
        let parsed = parse_effect_chain_with_context(
            "you and that player each draw a card",
            AbilityKind::Spell,
            &mut ParseContext::default(),
        );
        match *parsed.effect {
            Effect::Draw { ref target, .. } => {
                assert_eq!(*target, TargetFilter::OriginalController);
            }
            other => panic!(
                "expected Draw {{ target: OriginalController }} for first half, got {:?}",
                other
            ),
        }
        let sub = parsed
            .sub_ability
            .expect("expected second-half sub_ability");
        match *sub.effect {
            Effect::Draw { ref target, .. } => {
                assert_eq!(*target, TargetFilter::ScopedPlayer);
            }
            other => panic!(
                "expected Draw {{ target: ScopedPlayer }} for second half, got {:?}",
                other
            ),
        }
    }

    /// "you and that player each create a Treasure token" — the canonical
    /// Master of Ceremonies "money" reward. Each half is `Effect::Token`
    /// with its `owner` field rewritten.
    #[test]
    fn parser_distributes_you_and_that_player_each_create_token() {
        let parsed = parse_effect_chain_with_context(
            "you and that player each create a Treasure token",
            AbilityKind::Spell,
            &mut ParseContext::default(),
        );
        match *parsed.effect {
            Effect::Token { ref owner, .. } => {
                assert_eq!(*owner, TargetFilter::OriginalController);
            }
            other => panic!("expected Token for first half, got {:?}", other),
        }
        let sub = parsed
            .sub_ability
            .expect("expected second-half sub_ability");
        match *sub.effect {
            Effect::Token { ref owner, .. } => {
                assert_eq!(*owner, TargetFilter::ScopedPlayer);
            }
            other => panic!("expected Token for second half, got {:?}", other),
        }
    }

    /// The coordinated set `AnyOf[Controller, TargetPlayer]` behind a
    /// `TargetOnly { opponent }` head — the declared player target.
    fn assert_targeted_coordinated_body(parsed: &AbilityDefinition) -> &AbilityDefinition {
        assert_eq!(
            *parsed.effect,
            Effect::TargetOnly {
                target: TargetFilter::Typed(
                    TypedFilter::default().controller(ControllerRef::Opponent)
                ),
            },
            "the head declares the targeted opponent"
        );
        let body = parsed.sub_ability.as_deref().expect("the coordinated body");
        assert_eq!(
            body.player_scope,
            Some(PlayerFilter::AnyOf {
                filters: vec![PlayerFilter::Controller, PlayerFilter::TargetPlayer],
            }),
            "exactly the caster and the targeted opponent act"
        );
        assert!(body.sub_ability.is_none(), "one body link, not two halves");
        body
    }

    /// "you and target opponent each create a Treasure token" — the chosen
    /// opponent is a real player target (the `TargetOnly` head), and one token
    /// effect is created per seat, owned by the seat (CR 111.2).
    #[test]
    fn parser_distributes_you_and_target_opponent_each_create_token() {
        let parsed = parse_effect_chain_with_context(
            "you and target opponent each create a Treasure token",
            AbilityKind::Spell,
            &mut ParseContext::default(),
        );
        let body = assert_targeted_coordinated_body(&parsed);
        match &*body.effect {
            Effect::Token { owner, .. } => assert_eq!(*owner, TargetFilter::ScopedPlayer),
            other => panic!("expected the body to create a Token, got {other:?}"),
        }
    }

    /// Fall of the First Civilization chapter I: "you and target opponent each
    /// draw two cards" — the opponent keeps a real opponent-scoped target slot
    /// (the `TargetOnly` head), and each seat draws two for itself.
    #[test]
    fn parser_distributes_you_and_target_opponent_each_draw_two() {
        let parsed = parse_effect_chain_with_context(
            "you and target opponent each draw two cards",
            AbilityKind::Spell,
            &mut ParseContext::default(),
        );
        let body = assert_targeted_coordinated_body(&parsed);
        assert_eq!(
            *body.effect,
            Effect::Draw {
                target: TargetFilter::ScopedPlayer,
                count: QuantityExpr::Fixed { value: 2 },
            }
        );
    }

    /// Full-line typed-token body (Citizen reward path): "1/1 green and white
    /// Citizen creature token" must round-trip through the body parser and
    /// retain its full type description on both halves.
    #[test]
    fn parser_distributes_you_and_that_player_each_chain_with_typed_token() {
        let parsed = parse_effect_chain_with_context(
            "you and that player each create a 1/1 green and white Citizen creature token",
            AbilityKind::Spell,
            &mut ParseContext::default(),
        );
        match *parsed.effect {
            Effect::Token {
                ref owner,
                ref types,
                ..
            } => {
                assert_eq!(*owner, TargetFilter::OriginalController);
                assert!(
                    types.iter().any(|t| t.eq_ignore_ascii_case("citizen")),
                    "expected types to include Citizen, got {:?}",
                    types
                );
            }
            other => panic!("expected Token for first half, got {:?}", other),
        }
        let sub = parsed
            .sub_ability
            .expect("expected second-half sub_ability");
        match *sub.effect {
            Effect::Token {
                ref owner,
                ref types,
                ..
            } => {
                assert_eq!(*owner, TargetFilter::ScopedPlayer);
                assert!(
                    types.iter().any(|t| t.eq_ignore_ascii_case("citizen")),
                    "expected sub types to include Citizen, got {:?}",
                    types
                );
            }
            other => panic!("expected Token for second half, got {:?}", other),
        }
    }

    // --- Battlebond friend-or-foe (Pir's Whim class) ---

    /// Pir's Whim is the canonical friend-or-foe spell (no explicit CR
    /// section; CR 101.4 APNAP + CR 608.2 resolution apply). The opener
    /// `"For each player, choose friend or foe."` emits a Vote with
    /// `voter_scope = ControllerLabels`; the two `"Each <choice> <effect>."`
    /// clauses emit per-choice sub-effects with `player_scope = VotedFor`.
    #[test]
    fn parses_pirs_whim_friend_or_foe_block() {
        let text = "For each player, choose friend or foe. \
                    Each friend searches their library for a land card, puts it onto \
                    the battlefield tapped, then shuffles. \
                    Each foe sacrifices an artifact or enchantment of their choice.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                voter_scope,
                ..
            } => {
                assert_eq!(choices, &vec!["friend".to_string(), "foe".to_string()]);
                assert_eq!(voter_scope, VoterScope::ControllerLabels);
                assert_eq!(per_choice_effect.len(), 2);
                assert_eq!(
                    per_choice_effect[0].player_scope,
                    Some(PlayerFilter::VotedFor { choice_index: 0 })
                );
                assert_eq!(
                    per_choice_effect[1].player_scope,
                    Some(PlayerFilter::VotedFor { choice_index: 1 })
                );
                // friend body parses to SearchLibrary chain
                assert!(
                    matches!(*per_choice_effect[0].effect, Effect::SearchLibrary { .. }),
                    "expected friend body to be SearchLibrary, got {:?}",
                    per_choice_effect[0].effect
                );
                // foe body parses to Sacrifice
                assert!(
                    matches!(*per_choice_effect[1].effect, Effect::Sacrifice { .. }),
                    "expected foe body to be Sacrifice, got {:?}",
                    per_choice_effect[1].effect
                );
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// The CR-ordering invariant — `choices[0]` must be `"friend"` so
    /// per-class fan-out runs friends before foes (Pir's Whim 2018-06-08
    /// ruling: "Friends perform their specified actions before foes."). All
    /// five Battlebond cards print the friend clause first.
    #[test]
    fn pirs_whim_emits_friend_before_foe_in_choices() {
        let text = "For each player, choose friend or foe. \
                    Each friend draws a card. Each foe loses 1 life.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote { ref choices, .. } => {
                assert_eq!(choices[0], "friend");
                assert_eq!(choices[1], "foe");
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// The bare `Each <choice>` per-class shape must not false-match
    /// intra-body `each` (e.g., "puts a +1/+1 counter on each creature they
    /// control" — Regna's Sanction friend body). The split discriminator
    /// requires the token after `each ` to be a known class label.
    #[test]
    fn regnas_sanction_friend_body_keeps_distributive_each_intact() {
        let text = "For each player, choose friend or foe. \
                    Each friend puts a +1/+1 counter on each creature they control. \
                    Each foe taps a creature.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                ..
            } => {
                assert_eq!(choices, &vec!["friend".to_string(), "foe".to_string()]);
                // Friend body should NOT be split at "each creature" — the full
                // body parses as PutCounterAll (distributive over creatures).
                assert!(
                    matches!(*per_choice_effect[0].effect, Effect::PutCounterAll { .. }),
                    "friend body must keep distributive 'each creature' intact, \
                     got {:?}",
                    per_choice_effect[0].effect
                );
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// CR 608.2c: a fan-out per-choice body runs once per player who chose its
    /// option, so its "they" names that player (`ScopedPlayer`). Regna's
    /// Sanction, verbatim: both bodies' "creature(s) they control" bind to the
    /// iterated player. A classic per-ballot body ("For each <choice> vote, …")
    /// does not fan out over voters and is not seeded.
    #[test]
    fn fan_out_vote_bodies_bind_they_to_the_iterated_player() {
        let text = "For each player, choose friend or foe. Each friend puts a +1/+1 counter on each creature they control. Each foe chooses one untapped creature they control, then taps the rest.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        let Effect::Vote {
            ref per_choice_effect,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        let Effect::PutCounterAll {
            target: TargetFilter::Typed(ref friend),
            ..
        } = *per_choice_effect[0].effect
        else {
            panic!(
                "expected the friend body's PutCounterAll, got {:?}",
                per_choice_effect[0].effect
            );
        };
        let Effect::TargetOnly {
            target: TargetFilter::Typed(ref foe),
        } = *per_choice_effect[1].effect
        else {
            panic!(
                "expected the foe body's chosen-creature TargetOnly, got {:?}",
                per_choice_effect[1].effect
            );
        };
        assert_eq!(friend.controller, Some(ControllerRef::ScopedPlayer));
        assert_eq!(foe.controller, Some(ControllerRef::ScopedPlayer));

        let classic = "starting with you, each player votes for grace or guilt. For each grace vote, put a +1/+1 counter on each creature they control. For each guilt vote, investigate.";
        let def = parse_vote_block(classic, AbilityKind::Spell).expect("vote block parses");
        let Effect::Vote {
            ref per_choice_effect,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        assert!(per_choice_effect[0].player_scope.is_none());
        let Effect::PutCounterAll {
            target: TargetFilter::Typed(ref grace),
            ..
        } = *per_choice_effect[0].effect
        else {
            panic!(
                "reach-guard: expected the grace body's PutCounterAll, got {:?}",
                per_choice_effect[0].effect
            );
        };
        assert!(
            grace.controller.is_some(),
            "reach-guard: the classic body's \"they control\" must bind a controller, got {grace:?}"
        );
        assert_ne!(grace.controller, Some(ControllerRef::ScopedPlayer));
    }

    /// Seize the Spotlight's Oracle text, verbatim.
    const SEIZE_THE_SPOTLIGHT: &str = "Each opponent chooses fame or fortune. For each player who chose fame, gain control of a creature that player controls until end of turn. Untap those creatures and they gain haste until end of turn. For each player who chose fortune, you draw a card and create a Treasure token.";

    /// The fame body of a Seize-shaped vote: its `player_scope`, its head, and
    /// the node after the head ("Untap those creatures").
    fn fame_body(text: &str) -> AbilityDefinition {
        let def = parse_vote_block(text, AbilityKind::Spell).expect("vote block parses");
        let Effect::Vote {
            mut per_choice_effect,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        let fame = per_choice_effect.swap_remove(0);
        assert_eq!(
            fame.player_scope, None,
            "reach-guard: the fame body runs once per ballot, not as a fan-out"
        );
        let untap = fame
            .sub_ability
            .as_deref()
            .expect("reach-guard: the fame body continues past its head");
        assert!(
            matches!(
                *untap.effect,
                Effect::SetTapState {
                    target: TargetFilter::TrackedSet { .. },
                    ..
                }
            ),
            "reach-guard: \"Untap those creatures\" acts on the tracked set, got {:?}",
            untap.effect
        );
        *fame
    }

    /// CR 608.2c + CR 611.2c: in a fan-out body, "they" right after "Untap those
    /// creatures" is the affected object of the haste grant, so it names those
    /// creatures (`ParentTarget`), not the iterated player.
    #[test]
    fn fan_out_continuous_grant_they_keeps_its_object_antecedent() {
        let fame = fame_body(SEIZE_THE_SPOTLIGHT);
        let Effect::GainControl {
            target: TargetFilter::Typed(ref stolen),
        } = *fame.effect
        else {
            panic!("reach-guard: expected GainControl, got {:?}", fame.effect);
        };
        assert_eq!(
            stolen.controller,
            Some(ControllerRef::ScopedPlayer),
            "reach-guard: the per-choice seed reached the body"
        );
        let grant = fame
            .sub_ability
            .as_deref()
            .and_then(|untap| untap.sub_ability.as_deref())
            .expect("the haste grant follows the untap");
        let Effect::GenericEffect {
            ref static_abilities,
            ..
        } = *grant.effect
        else {
            panic!("expected the haste GenericEffect, got {:?}", grant.effect);
        };
        let haste = &static_abilities[0];
        assert!(haste
            .modifications
            .contains(&ContinuousModification::AddKeyword {
                keyword: Keyword::Haste
            }));
        assert_ne!(haste.affected, Some(TargetFilter::ScopedPlayer));
        assert_eq!(haste.affected, Some(TargetFilter::ParentTarget));
    }

    /// CR 608.2c: under the same seed and right after the same object-set clause,
    /// a "they" that acts as a player still names the iterated player.
    #[test]
    fn fan_out_player_action_they_after_an_object_set_names_the_player() {
        let fame = fame_body(
            "Each opponent chooses fame or fortune. For each player who chose fame, gain control of a creature that player controls until end of turn. Untap those creatures, then they draw a card. For each player who chose fortune, you create a Treasure token.",
        );
        let draw = fame
            .sub_ability
            .as_deref()
            .and_then(|untap| untap.sub_ability.as_deref())
            .expect("reach-guard: the draw follows the untap");
        assert!(
            draw.sub_ability.is_none(),
            "reach-guard: the draw ends the body"
        );
        let Effect::Draw { ref target, .. } = *draw.effect else {
            panic!("reach-guard: expected Draw, got {:?}", draw.effect);
        };
        assert_eq!(*target, TargetFilter::ScopedPlayer);
    }

    /// Rejects single-class openers — every friend-or-foe card prints two
    /// classes. A single-choice opener like `"For each player, choose
    /// friend."` is malformed and must fail (matches the existing
    /// single-choice rejection for classic votes).
    #[test]
    fn rejects_single_class_friend_or_foe_opener() {
        let text = "For each player, choose friend. Each friend draws a card.";
        assert!(parse_vote_block(text, AbilityKind::Spell).is_none());
    }

    /// CR 701.38d + issue #821: Expropriate — the money clause's "choose a
    /// permanent owned by the voter" must parse to `ChooseFromZone` with
    /// `zone_owner: ScopedPlayer` (interactive choice seam) and a sub_ability
    /// of `GainControl`. The chain splitter splits on " and gain control of
    /// it" producing two clauses that get linked via sub_ability.
    #[test]
    fn parses_expropriate_money_clause_with_voter_ownership() {
        use crate::types::ability::{ControllerRef, ZoneOwner};
        use crate::types::zones::Zone;
        let text = "starting with you, each player votes for time or money. \
                    For each time vote, take an extra turn after this one. \
                    For each money vote, choose a permanent owned by the voter \
                    and gain control of it.";
        let def =
            parse_vote_block(text, AbilityKind::Spell).expect("Expropriate vote block must parse");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                starting_with,
                voter_scope,
                ..
            } => {
                assert_eq!(choices, &vec!["time".to_string(), "money".to_string()]);
                assert_eq!(starting_with, ControllerRef::You);
                assert_eq!(voter_scope, VoterScope::AllPlayers);
                assert_eq!(per_choice_effect.len(), 2);
                // time → ExtraTurn
                assert!(
                    matches!(*per_choice_effect[0].effect, Effect::ExtraTurn { .. }),
                    "expected time → ExtraTurn, got {:?}",
                    per_choice_effect[0].effect
                );
                // money → ChooseFromZone { Battlefield, ScopedPlayer }
                let money_effect = &per_choice_effect[1];
                // The per-choice sub-effect should NOT have player_scope
                // (it uses per-ballot iteration, not per-voter fan-out).
                assert!(
                    money_effect.player_scope.is_none(),
                    "money clause must not carry player_scope (uses per-ballot iteration)"
                );
                // Verify the money clause produces ChooseFromZone with
                // zone_owner = ScopedPlayer (voter identity).
                match *money_effect.effect {
                    Effect::ChooseFromZone {
                        ref zone,
                        zone_owner,
                        ..
                    } => {
                        assert_eq!(
                            *zone,
                            Zone::Battlefield,
                            "money clause must choose from Battlefield, got {:?}",
                            zone
                        );
                        assert_eq!(
                            zone_owner,
                            ZoneOwner::ScopedPlayer,
                            "money clause zone_owner must be ScopedPlayer (voter)"
                        );
                    }
                    ref other => panic!("expected money → ChooseFromZone, got {:?}", other),
                }
                // Verify GainControl is present in the sub_ability chain.
                fn chain_contains_gain_control(
                    def: &crate::types::ability::AbilityDefinition,
                ) -> bool {
                    if matches!(*def.effect, Effect::GainControl { .. }) {
                        return true;
                    }
                    if let Some(ref sub) = def.sub_ability {
                        return chain_contains_gain_control(sub);
                    }
                    false
                }
                assert!(
                    chain_contains_gain_control(money_effect),
                    "money clause must contain GainControl in its sub_ability chain, got {:?}",
                    money_effect
                );
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    // --- Will-of-the-council threshold votes (CR 701.38a; strict-majority/tie
    //     outcome is card-defined, not a CR subrule) ---

    /// CR 701.38a: Binary Will-of-the-council vote (Plea for Power shape). Both
    /// outcomes are printed; the second clause carries "...or the vote is
    /// tied", making it the `tie_breaker_index`. Exactly one effect resolves.
    #[test]
    fn parses_plea_for_power_threshold_vote() {
        let text = "Starting with you, each player votes for time or knowledge. \
                    If time gets more votes, take an extra turn after this one. \
                    If knowledge gets more votes or the vote is tied, draw three cards.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("threshold vote parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                tally_mode,
                ..
            } => {
                assert_eq!(choices, &vec!["time".to_string(), "knowledge".to_string()]);
                assert_eq!(
                    tally_mode,
                    VoteTally::TopVotes {
                        tie: TieResolution::Breaker(1)
                    }
                );
                assert!(matches!(
                    *per_choice_effect[0].effect,
                    Effect::ExtraTurn { .. }
                ));
                assert!(matches!(*per_choice_effect[1].effect, Effect::Draw { .. }));
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// CR 701.38a + CR 101.3: Single-conditional Will-of-the-council vote
    /// (Trial of a Time Lord IV shape). Only the winning outcome is printed;
    /// the unlisted choice resolves to `Effect::NoOp` and the tie-breaker
    /// points at it ("If guilty gets more votes, X" — innocent / tied does
    /// nothing).
    #[test]
    fn parses_single_conditional_threshold_vote_with_noop_default() {
        let text = "Starting with you, each player votes for innocent or guilty. \
                    If guilty gets more votes, the owner of each card exiled with ~ \
                    puts that card on the bottom of their library.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("threshold vote parses");
        match *def.effect {
            Effect::Vote {
                ref choices,
                ref per_choice_effect,
                tally_mode,
                ..
            } => {
                assert_eq!(choices, &vec!["innocent".to_string(), "guilty".to_string()]);
                // innocent (index 0) is unlisted → NoOp and the tie-breaker.
                assert_eq!(
                    tally_mode,
                    VoteTally::TopVotes {
                        tie: TieResolution::Breaker(0)
                    }
                );
                assert!(matches!(*per_choice_effect[0].effect, Effect::NoOp));
                // guilty (index 1) reaches the source-linked exile owner path.
                assert_eq!(
                    per_choice_effect[1].player_scope,
                    Some(PlayerFilter::OwnersOfCardsExiledBySource)
                );
                assert!(matches!(
                    *per_choice_effect[1].effect,
                    Effect::PutAtLibraryPosition { .. }
                ));
            }
            other => panic!("expected Vote, got {:?}", other),
        }
    }

    /// CR 701.38a + CR 406.2 + CR 610.3: End-to-end regression for Trial of a
    /// Time Lord IV. Drives the FULL chapter-IV Oracle text (post self-ref
    /// normalization to `~`) through `parse_vote_block` and asserts the
    /// owner-of-exiled clause is genuinely reachable — the bottom-of-library
    /// move targets the linked cards the owner owns, not the
    /// `ParentTarget` anaphor it parses to before the `rewrite_player_scope_refs`
    /// rebind. This is the assertion that fails if the vote-threshold grammar
    /// regresses and the card falls back to `Effect::Unimplemented`.
    #[test]
    fn trial_of_a_time_lord_iv_reaches_owner_of_exiled_clause() {
        use crate::types::ability::{LibraryPosition, TargetFilter};
        let text = "Starting with you, each player votes for innocent or guilty. \
                    If guilty gets more votes, the owner of each card exiled with ~ \
                    puts that card on the bottom of their library.";
        let def = parse_vote_block(text, AbilityKind::Spell)
            .expect("Trial of a Time Lord IV must parse as a threshold vote");
        let Effect::Vote {
            ref per_choice_effect,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        // The "guilty" outcome must lower to the source-linked exile cleanup —
        // NOT remain Unimplemented and NOT target the trigger source.
        match &*per_choice_effect[1].effect {
            Effect::PutAtLibraryPosition {
                target,
                count,
                position: LibraryPosition::Bottom,
                arranger,
            } => {
                // CR 401.4 + CR 608.2c: each owner moves every linked card they
                // own, and arranges them.
                assert_eq!(
                    *target,
                    crate::parser::oracle_nom::quantity::linked_exile_owned_filter(),
                    "owner-of-exiled clause must move the owner's exiled cards"
                );
                assert_eq!(*count, QuantityExpr::Fixed { value: 0 }, "the whole pool");
                assert_eq!(*arranger, Some(TargetFilter::Controller));
            }
            other => {
                panic!("guilty outcome must reach PutAtLibraryPosition(Bottom), got {other:?}")
            }
        }
        assert_eq!(
            per_choice_effect[1].player_scope,
            Some(PlayerFilter::OwnersOfCardsExiledBySource),
            "guilty outcome must carry the OwnersOfCardsExiledBySource scope"
        );
    }

    /// A two-clause body where both choices have effects but neither carries
    /// the "...or the vote is tied" qualifier is ambiguous about ties and must
    /// be rejected (fall through to the per-vote parser) rather than silently
    /// guessing a tie-breaker.
    #[test]
    fn rejects_threshold_body_without_tie_clause_when_all_choices_listed() {
        let text = "Starting with you, each player votes for time or knowledge. \
                    If time gets more votes, draw a card. \
                    If knowledge gets more votes, investigate.";
        // No tie clause and no unlisted no-op choice → ambiguous → None.
        assert!(parse_threshold_vote_clauses(
            "If time gets more votes, draw a card. If knowledge gets more votes, investigate.",
            &["time".to_string(), "knowledge".to_string()],
            AbilityKind::Spell,
            ControllerRef::You,
            VoterScope::AllPlayers,
            VoteVisibility::Open,
        )
        .is_none());
        // The full block falls through to the per-vote parser, which also
        // rejects (these are not "For each ... vote" clauses), so the whole
        // detector returns None.
        assert!(parse_vote_block(text, AbilityKind::Spell).is_none());
    }

    /// CR 701.38 secret ballot (Truth or Consequences): the secret opener parses
    /// to a `VoteVisibility::Secret` vote. This uses the REAL card-name-normalized
    /// text — the choices "truth or consequences" ARE the card name and are
    /// replaced by `~`, so the choices are recovered from the body's vote-count
    /// references. The draw (aggregate over truth votes) and the random-opponent
    /// damage (suffix aggregate over consequences votes) both bind to typed
    /// `VoteCount` quantities.
    #[test]
    fn parses_truth_or_consequences_secret_block() {
        // Card-name normalization has collapsed "truth or consequences" (opener)
        // and the "Truth or Consequences deals" clause to `~`; "truth"/"consequences"
        // in the tally clauses survive because they are not the full card name.
        let text = "Each player secretly votes for ~, then those votes are \
                    revealed. You draw cards equal to the number of truth votes. \
                    Then choose an opponent at random. \
                    ~ deals 3 damage to that player for each consequences vote.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("secret vote parses");
        // The random "choose an opponent" setup wraps the Vote in an
        // Effect::Choose; the Vote itself carries the secret visibility.
        let vote = match &*def.effect {
            Effect::Choose { .. } => def
                .sub_ability
                .as_ref()
                .map(|s| s.effect.as_ref())
                .expect("vote nested under the random Choose setup"),
            other => other,
        };
        match vote {
            Effect::Vote {
                choices,
                visibility,
                ..
            } => {
                assert_eq!(
                    choices,
                    &vec!["truth".to_string(), "consequences".to_string()]
                );
                assert_eq!(*visibility, VoteVisibility::Secret);
            }
            other => panic!("expected secret Vote, got {other:?}"),
        }
    }

    /// CR 701.38b: a vote for players carries no per-choice effect; the
    /// sentences after it read the votes each player received, in order —
    /// "for each vote an opponent received" repeats per opponent with "that
    /// player" bound, "for each vote you received" counts the controller's.
    #[test]
    fn player_vote_reads_the_votes_each_player_received() {
        let def = parse_vote_block(
            "Each player secretly votes for another player, then those votes are revealed. \
             For each vote an opponent received, ~ deals 2 damage to that player and each \
             creature that player controls. For each vote you received, draw a card.",
            AbilityKind::Spell,
        )
        .expect("player vote parses");
        let Effect::Vote {
            ref subject,
            ref per_choice_effect,
            visibility,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        assert_eq!(
            *subject,
            VoteSubject::Players {
                eligibility: VotePlayerEligibility::OtherThanVoter
            }
        );
        assert!(per_choice_effect.is_empty());
        assert_eq!(visibility, VoteVisibility::Secret);
        let received = |player| {
            Some(QuantityExpr::Ref {
                qty: QuantityRef::VotesReceived { player },
            })
        };
        let damage = def.sub_ability.as_deref().expect("damage sentence");
        assert!(matches!(*damage.effect, Effect::DamageAll { .. }));
        assert_eq!(damage.player_scope, Some(PlayerFilter::Opponent));
        assert_eq!(
            damage.repeat_for,
            received(crate::types::ability::PlayerScope::ScopedPlayer)
        );
        let draw = damage.sub_ability.as_deref().expect("draw sentence");
        assert!(matches!(*draw.effect, Effect::Draw { .. }));
        assert_eq!(
            draw.repeat_for,
            received(crate::types::ability::PlayerScope::Controller)
        );
        assert_eq!(
            draw.sub_link,
            crate::types::ability::SubAbilityLink::SequentialSibling
        );
    }

    /// CR 701.38b: "votes for a player" admits the voter; "each player draws a
    /// card for each vote they received" counts each player's own votes; and
    /// "each player who received no votes" narrows the population to the
    /// players with none.
    #[test]
    fn player_vote_for_any_player_feeds_per_player_counts_and_populations() {
        let def = parse_vote_block(
            "each player secretly votes for a player, then those votes are revealed. Each \
             player draws a card for each vote they received. Each player who received no \
             votes may put a permanent card from their hand onto the battlefield.",
            AbilityKind::Spell,
        )
        .expect("player vote parses");
        assert!(matches!(
            *def.effect,
            Effect::Vote {
                subject: VoteSubject::Players {
                    eligibility: VotePlayerEligibility::AnyPlayer
                },
                ..
            }
        ));
        let draw = def.sub_ability.as_deref().expect("draw sentence");
        assert_eq!(draw.player_scope, Some(PlayerFilter::All));
        let Effect::Draw { ref count, .. } = *draw.effect else {
            panic!("expected Draw, got {:?}", draw.effect);
        };
        assert_eq!(
            *count,
            QuantityExpr::Ref {
                qty: QuantityRef::VotesReceived {
                    player: crate::types::ability::PlayerScope::ScopedPlayer
                }
            }
        );
        let put = draw.sub_ability.as_deref().expect("put sentence");
        assert!(put.optional);
        assert_eq!(
            put.player_scope,
            Some(PlayerFilter::PlayerAttribute {
                relation: crate::types::ability::PlayerRelation::All,
                attr: Box::new(QuantityRef::VotesReceived {
                    player: crate::types::ability::PlayerScope::ScopedPlayer
                }),
                comparator: crate::types::ability::Comparator::EQ,
                value: Box::new(QuantityExpr::Fixed { value: 0 }),
            })
        );
    }

    /// CR 701.38c + CR 608.2c: "each opponent secretly chooses" is a secret
    /// choice by the opponents; "If each opponent chose <x>" holds when no one
    /// chose another option, the branches nest as if / else-if / otherwise,
    /// "each of them" is each chooser and "each opponent who chose <x>" each
    /// player who chose it.
    #[test]
    fn unanimous_choice_outcomes_nest_as_exclusive_branches() {
        let def = parse_vote_block(
            "Each opponent secretly chooses silence or snitch, then the choices are revealed. \
             If each opponent chose silence, ~ deals 4 damage to each of them. If each \
             opponent chose snitch, ~ deals 8 damage to each of them. Otherwise, ~ deals 12 \
             damage to each opponent who chose silence.",
            AbilityKind::Spell,
        )
        .expect("secret choice parses");
        let Effect::Vote {
            ref choices,
            voter_scope,
            visibility,
            ..
        } = *def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        assert_eq!(choices, &["silence".to_string(), "snitch".to_string()]);
        assert_eq!(voter_scope, VoterScope::EachOpponent);
        assert_eq!(visibility, VoteVisibility::Secret);
        let nobody_chose = |choice_index| {
            Some(AbilityCondition::QuantityCheck {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount {
                        choice_index: Some(choice_index),
                    },
                },
                comparator: Comparator::EQ,
                rhs: QuantityExpr::Fixed { value: 0 },
            })
        };
        let damage = |node: &AbilityDefinition| match &*node.effect {
            Effect::DamageEachPlayer {
                amount: QuantityExpr::Fixed { value },
                player_filter,
                ..
            } => (*value, player_filter.clone()),
            other => panic!("expected DamageEachPlayer, got {other:?}"),
        };
        let silence = def.sub_ability.as_deref().expect("silence branch");
        assert_eq!(silence.condition, nobody_chose(1));
        assert_eq!(damage(silence), (4, PlayerFilter::Opponent));
        let snitch = silence.else_ability.as_deref().expect("snitch branch");
        assert_eq!(snitch.condition, nobody_chose(0));
        assert_eq!(damage(snitch), (8, PlayerFilter::Opponent));
        let otherwise = snitch.else_ability.as_deref().expect("otherwise branch");
        assert_eq!(otherwise.condition, None);
        assert_eq!(
            damage(otherwise),
            (12, PlayerFilter::VotedFor { choice_index: 0 })
        );
    }

    /// Secret-opener unit: "each player secretly votes for" parses to a
    /// `VoteVisibility::Secret` opener whose choice list ends at the reveal
    /// marker (no period precedes "then those votes are revealed").
    #[test]
    fn secret_opener_parses_secret_visibility() {
        let opener = parse_each_player_votes_clause(
            "each player secretly votes for truth or consequences, then those votes are revealed. \
             You draw cards.",
        )
        .expect("secret opener parses");
        assert_eq!(opener.visibility, VoteVisibility::Secret);
        assert_eq!(opener.choice_text, "truth or consequences");
        assert_eq!(opener.voter_scope, VoterScope::AllPlayers);
        assert_eq!(opener.rest, "You draw cards.");
    }

    /// Suffix-aggregate building block (general, no setup): "<effect> for each
    /// <choice> vote" binds the effect's count slot to `VoteCount{idx}` scaled by
    /// the per-unit magnitude (1 here) with no hoisted Choose.
    #[test]
    fn suffix_aggregate_clause_no_setup_binds_vote_count() {
        let choices = vec!["profit".to_string(), "loss".to_string()];
        let (rest, idx, def, setup) = parse_vote_for_each_suffix_clause(
            "create a Treasure token for each profit vote",
            &choices,
            AbilityKind::Spell,
        )
        .expect("suffix aggregate parses");
        let def = def.value;
        assert_eq!(idx, 0);
        assert_eq!(rest, "");
        assert!(setup.is_none());
        match &*def.effect {
            Effect::Token { name, count, .. } => {
                assert_eq!(name, "Treasure");
                assert_eq!(
                    *count,
                    QuantityExpr::Ref {
                        qty: QuantityRef::VoteCount {
                            choice_index: Some(0)
                        },
                    }
                );
            }
            other => panic!("expected Token, got {:?}", other),
        }
    }

    /// Suffix-aggregate with a random-opponent setup: the setup `ChoiceType` is
    /// surfaced for hoisting and the "that player" anaphor is retargeted to
    /// `SourceChosenPlayer`, with the per-unit damage (3) scaling `VoteCount{1}`.
    #[test]
    fn suffix_aggregate_clause_with_random_opponent_setup_retargets() {
        let choices = vec!["truth".to_string(), "consequences".to_string()];
        let (rest, idx, def, setup) = parse_vote_for_each_suffix_clause(
            "Then choose an opponent at random. ~ deals 3 damage to that player for each consequences vote.",
            &choices,
            AbilityKind::Spell,
        )
        .expect("suffix aggregate with setup parses");
        let def = def.value;
        assert_eq!(idx, 1);
        assert_eq!(rest, "");
        assert!(matches!(
            setup,
            Some(ChoiceType::Opponent {
                restriction: None,
                ..
            })
        ));
        match &*def.effect {
            Effect::DealDamage { amount, target, .. } => {
                assert_eq!(
                    *amount,
                    QuantityExpr::Multiply {
                        factor: 3,
                        inner: Box::new(QuantityExpr::Ref {
                            qty: QuantityRef::VoteCount {
                                choice_index: Some(1)
                            },
                        }),
                    }
                );
                assert_eq!(*target, TargetFilter::SourceChosenPlayer);
            }
            other => panic!("expected DealDamage, got {:?}", other),
        }
    }

    /// WS-A — Council Guardian: "vote for blue/black/red/green; this creature
    /// gains protection from each color with the most votes or tied for most
    /// votes." Parses to a `TopVotes { AllTied }` named vote whose per-choice
    /// effects each grant protection from the matching color. CR 611.2a: the
    /// grant has no stated duration, so it lasts until the end of the game
    /// (`Duration::Permanent`) — the regression guard against the EOT default.
    #[test]
    fn parses_council_guardian_all_tied_block() {
        use crate::types::keywords::ProtectionTarget;
        use crate::types::mana::ManaColor;
        let text = "starting with you, each player votes for blue, black, red, or green. \
                    This creature gains protection from each color with the most votes or \
                    tied for most votes.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("all-tied vote parses");
        match &*def.effect {
            Effect::Vote {
                choices,
                per_choice_effect,
                tally_mode,
                subject,
                ..
            } => {
                assert_eq!(
                    choices,
                    &vec![
                        "blue".to_string(),
                        "black".to_string(),
                        "red".to_string(),
                        "green".to_string()
                    ]
                );
                assert_eq!(
                    *tally_mode,
                    VoteTally::TopVotes {
                        tie: TieResolution::AllTied
                    }
                );
                assert_eq!(*subject, VoteSubject::Named);
                assert_eq!(per_choice_effect.len(), 4);
                let expected = [
                    ManaColor::Blue,
                    ManaColor::Black,
                    ManaColor::Red,
                    ManaColor::Green,
                ];
                for (i, color) in expected.iter().enumerate() {
                    match &*per_choice_effect[i].effect {
                        Effect::GenericEffect {
                            static_abilities,
                            duration,
                            ..
                        } => {
                            // CR 611.2a regression guard: indefinite, not EOT.
                            assert_eq!(duration, &Some(Duration::Permanent));
                            assert!(matches!(
                                &static_abilities[0].modifications[0],
                                ContinuousModification::AddKeyword {
                                    keyword: Keyword::Protection(ProtectionTarget::Color(c))
                                } if c == color
                            ));
                        }
                        other => panic!("expected protection grant, got {other:?}"),
                    }
                }
            }
            other => panic!("expected Vote, got {other:?}"),
        }
    }

    /// WS-B — Capital Punishment: "vote for death or taxes. Each opponent
    /// sacrifices a creature ... for each death vote and discards a card for
    /// each taxes vote." The conjoined dual-suffix clause fills BOTH per-choice
    /// slots with the shared `Each opponent` subject distributed, each bound to
    /// its own `VoteCount`. `tally_mode` stays `PerVote`.
    #[test]
    fn parses_capital_punishment_dual_suffix() {
        let text = "Starting with you, each player votes for death or taxes. \
                    Each opponent sacrifices a creature of their choice for each death vote \
                    and discards a card for each taxes vote.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("dual-suffix vote parses");
        match &*def.effect {
            Effect::Vote {
                choices,
                per_choice_effect,
                tally_mode,
                ..
            } => {
                assert_eq!(choices, &vec!["death".to_string(), "taxes".to_string()]);
                assert_eq!(*tally_mode, VoteTally::PerVote);
                assert_eq!(per_choice_effect.len(), 2);
                // death (idx 0): Sacrifice, count VoteCount{0}, scoped to opponents.
                assert_eq!(
                    per_choice_effect[0].player_scope,
                    Some(PlayerFilter::Opponent),
                    "death conjunct must inherit the 'Each opponent' subject"
                );
                assert!(matches!(
                    &*per_choice_effect[0].effect,
                    Effect::Sacrifice { .. }
                ));
                assert_eq!(
                    per_choice_effect[0].effect.count_expr(),
                    Some(&QuantityExpr::Ref {
                        qty: QuantityRef::VoteCount {
                            choice_index: Some(0)
                        }
                    }),
                    "death sacrifice count must be VoteCount{{death}}, not Fixed{{1}}"
                );
                // taxes (idx 1): Discard, count VoteCount{1}, scoped to opponents.
                assert_eq!(
                    per_choice_effect[1].player_scope,
                    Some(PlayerFilter::Opponent),
                    "taxes conjunct must inherit the 'Each opponent' subject"
                );
                assert_eq!(
                    per_choice_effect[1].effect.count_expr(),
                    Some(&QuantityExpr::Ref {
                        qty: QuantityRef::VoteCount {
                            choice_index: Some(1)
                        }
                    })
                );
            }
            other => panic!("expected Vote, got {other:?}"),
        }
    }

    /// CR 701.38a + CR 608.2c + CR 701.8a: "votes for up to one creature"
    /// lets each voter cast no vote; "If no creature got votes, <effect>" is
    /// the instruction after the vote, gated on an empty tally; "Otherwise,
    /// destroy each creature with the most votes" is the top-votes outcome.
    /// A required ballot and an exile outcome keep their old reading.
    #[test]
    fn parses_optional_object_vote_with_a_no_votes_branch() {
        let text = "Each player secretly votes for up to one creature, then those votes are \
                    revealed. If no creature got votes, each player draws a card. Otherwise, \
                    destroy each creature with the most votes or tied for most votes.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("optional object vote");
        let Effect::Vote {
            subject:
                VoteSubject::Objects {
                    outcome_template,
                    ballot,
                    ..
                },
            visibility,
            ..
        } = &*def.effect
        else {
            panic!("expected an object vote, got {:?}", def.effect);
        };
        assert_eq!(*ballot, BallotObligation::Optional);
        assert_eq!(*visibility, VoteVisibility::Secret);
        assert!(matches!(
            &*outcome_template.effect,
            Effect::Destroy {
                target: TargetFilter::Any,
                ..
            }
        ));
        let draw = def
            .sub_ability
            .as_deref()
            .expect("the no-votes instruction");
        assert!(matches!(&*draw.effect, Effect::Draw { .. }));
        assert_eq!(draw.player_scope, Some(PlayerFilter::All));
        assert_eq!(
            draw.condition,
            Some(AbilityCondition::QuantityCheck {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount { choice_index: None },
                },
                comparator: Comparator::EQ,
                rhs: QuantityExpr::Fixed { value: 0 },
            })
        );

        let def = parse_vote_block(
            "Starting with you, each player votes for a nonland permanent you don't control. \
             Exile each permanent with the most votes or tied for most votes.",
            AbilityKind::Spell,
        )
        .expect("required object vote");
        assert!(def.sub_ability.is_none());
        assert!(matches!(
            &*def.effect,
            Effect::Vote {
                subject: VoteSubject::Objects {
                    ballot: BallotObligation::Required,
                    ..
                },
                ..
            }
        ));
    }

    /// WS-B building block — the conjoined-suffix helper is not Capital
    /// Punishment-specific: a synthetic dual-suffix dilemma over different
    /// effects/choices fills both slots.
    #[test]
    fn conjoined_suffix_is_general_building_block() {
        let text = "Starting with you, each player votes for a or b. \
                    Each player draws a card for each a vote and gains 1 life for each b vote.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("synthetic dual-suffix parses");
        match &*def.effect {
            Effect::Vote {
                per_choice_effect, ..
            } => {
                assert_eq!(per_choice_effect.len(), 2);
                assert_eq!(
                    per_choice_effect[0].effect.count_expr(),
                    Some(&QuantityExpr::Ref {
                        qty: QuantityRef::VoteCount {
                            choice_index: Some(0)
                        }
                    })
                );
            }
            other => panic!("expected Vote, got {other:?}"),
        }
    }

    /// WS-C — Council's Judgment: object-pool vote. "Each player votes for a
    /// nonland permanent you don't control. Exile each permanent with the most
    /// votes or tied for most votes." Parses to a `TopVotes { AllTied }` object
    /// vote whose `subject` carries the candidate filter and a single-target
    /// exile `outcome_template`; `choices`/`per_choice_effect` are empty.
    #[test]
    fn parses_councils_judgment_object_vote() {
        let text = "Starting with you, each player votes for a nonland permanent you don't \
                    control. Exile each permanent with the most votes or tied for most votes.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("object vote parses");
        match &*def.effect {
            Effect::Vote {
                choices,
                per_choice_effect,
                tally_mode,
                subject,
                ..
            } => {
                assert!(choices.is_empty());
                assert!(per_choice_effect.is_empty());
                assert_eq!(
                    *tally_mode,
                    VoteTally::TopVotes {
                        tie: TieResolution::AllTied
                    }
                );
                match subject {
                    VoteSubject::Objects {
                        outcome_template, ..
                    } => {
                        assert!(matches!(
                            &*outcome_template.effect,
                            Effect::ChangeZone {
                                destination: Zone::Exile,
                                ..
                            }
                        ));
                    }
                    other => panic!("expected Objects subject, got {other:?}"),
                }
            }
            other => panic!("expected Vote, got {other:?}"),
        }
    }

    /// WS-C — Prime Minister's Cabinet Room (chaos-ensues body): the same object
    /// vote shape over "a creature you don't control".
    #[test]
    fn parses_pmcr_creature_object_vote() {
        let text = "starting with you, each player votes for a creature you don't control. \
                    Exile each creature with the most votes or tied for most votes.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("object vote parses");
        match &*def.effect {
            Effect::Vote {
                subject,
                tally_mode,
                ..
            } => {
                assert_eq!(
                    *tally_mode,
                    VoteTally::TopVotes {
                        tie: TieResolution::AllTied
                    }
                );
                assert!(matches!(subject, VoteSubject::Objects { .. }));
            }
            other => panic!("expected Vote, got {other:?}"),
        }
    }

    /// CR 701.38a + CR 608.2c: a conjoined dual suffix with no subject is
    /// performed by the controller ("Put a +1/+1 counter on ~ for each strength
    /// vote and create a 1/1 white Soldier creature token for each numbers
    /// vote"): each conjunct fills its own choice slot, unscoped, with the
    /// choice's vote count.
    #[test]
    fn subjectless_conjoined_suffix_is_controller_performed() {
        let text = "Starting with you, each player votes for a or b. \
                    Draw a card for each a vote and gain 1 life for each b vote.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("subject-less suffix parses");
        let Effect::Vote {
            per_choice_effect, ..
        } = &*def.effect
        else {
            panic!("expected Vote, got {:?}", def.effect);
        };
        assert_eq!(per_choice_effect.len(), 2);
        for (index, slot) in per_choice_effect.iter().enumerate() {
            assert_eq!(
                slot.player_scope, None,
                "slot {index} is controller-performed"
            );
            assert_eq!(
                slot.effect.count_expr(),
                Some(&QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount {
                        choice_index: Some(index as u32)
                    }
                })
            );
        }
        assert!(matches!(&*per_choice_effect[0].effect, Effect::Draw { .. }));
        assert!(matches!(
            &*per_choice_effect[1].effect,
            Effect::GainLife { .. }
        ));
    }

    /// CR 115.1 + CR 601.2c + CR 701.38a: a "Choose target <spell>." sentence
    /// ahead of the opener becomes a `TargetOnly` root the vote hangs from, so
    /// "counter the spell" resolves against that target. Without the vote
    /// opener after it, the preamble is not a vote.
    #[test]
    fn target_preamble_roots_the_vote() {
        let text = "Choose target instant or sorcery spell. Starting with you, each player \
                    votes for denial or duplication. If denial gets more votes, counter the \
                    spell. If duplication gets more votes or the vote is tied, draw a card.";
        let def = parse_vote_block(text, AbilityKind::Spell).expect("preamble vote parses");
        let Effect::TargetOnly { target } = &*def.effect else {
            panic!("expected TargetOnly root, got {:?}", def.effect);
        };
        assert!(!matches!(target, TargetFilter::Any), "a typed stack target");
        let vote = def
            .sub_ability
            .as_deref()
            .expect("the vote hangs from the target");
        let Effect::Vote {
            per_choice_effect, ..
        } = &*vote.effect
        else {
            panic!("expected Vote, got {:?}", vote.effect);
        };
        assert!(matches!(
            &*per_choice_effect[0].effect,
            Effect::Counter {
                target: TargetFilter::ParentTarget,
                ..
            }
        ));
        assert!(parse_vote_block(
            "Choose target instant or sorcery spell. Draw a card.",
            AbilityKind::Spell
        )
        .is_none());
    }

    /// CR 701.38b: a named choice is read whole, so multi-word choices fill
    /// their own slots, in both the leading "For each <choice> vote, …" form and
    /// the trailing "… for each <choice> vote" form, and the longer of two
    /// choices sharing a first word wins.
    #[test]
    fn multi_word_choices_are_read_whole() {
        let leading = "Starting with you, each player votes for Red Pass or Red Pass Ford. \
                       For each Red Pass vote, draw a card. For each Red Pass Ford vote, gain 1 life.";
        let trailing = "Starting with you, each player votes for Red Pass or Red Pass Ford. \
                        Draw a card for each Red Pass vote and gain 1 life for each Red Pass Ford vote.";
        for text in [leading, trailing] {
            let def = parse_vote_block(text, AbilityKind::Spell).expect(text);
            let Effect::Vote {
                choices,
                per_choice_effect,
                ..
            } = &*def.effect
            else {
                panic!("expected Vote, got {:?}", def.effect);
            };
            assert_eq!(
                choices,
                &["red pass".to_string(), "red pass ford".to_string()]
            );
            assert!(
                matches!(&*per_choice_effect[0].effect, Effect::Draw { .. }),
                "{text}"
            );
            assert!(
                matches!(&*per_choice_effect[1].effect, Effect::GainLife { .. }),
                "{text}"
            );
        }
    }
}

#[cfg(test)]
mod parent_controller_population_tests {
    use super::*;
    use crate::types::ability::FilterProp;

    fn assert_nested_population(definition: &AbilityDefinition) {
        let tail = std::iter::successors(Some(definition), |d| d.sub_ability.as_deref())
            .find(|d| matches!(d.effect.as_ref(), Effect::DamageAll { .. }))
            .expect("vote body reaches the ordinary or qualified population");
        let Effect::DamageAll {
            target: TargetFilter::Typed(filter),
            ..
        } = tail.effect.as_ref()
        else {
            panic!("{tail:?}");
        };
        assert_ne!(
            filter.controller,
            Some(ControllerRef::ParentTargetController)
        );
        assert!(!filter.properties.iter().any(|property| matches!(
            property, FilterProp::DistinctFrom { reference }
                if reference.as_ref() == &TargetFilter::ParentTarget
        )));
    }

    #[test]
    fn vote_result_bodies_keep_parent_controller_population_permission_disabled() {
        let choices = vec!["ember".to_string(), "frost".to_string()];
        for population in [
            "each creature",
            "each other creature with the same controller",
        ] {
            let body = format!("~ deals 2 damage to target creature and 1 damage to {population}");
            // The per-choice helper's two context arms (1111/1113).
            for scope in [None, Some(ControllerRef::ScopedPlayer)] {
                assert_nested_population(
                    &parse_per_choice_body(&body, AbilityKind::Spell, scope).value,
                );
            }
            let earlier_target = format!("Tap target creature and {body}");
            assert_nested_population(
                &parse_per_choice_body(&earlier_target, AbilityKind::Spell, None).value,
            );
            // The threshold result entry (371), with damage inside the If body.
            let threshold = format!("If ember gets more votes, {body}.");
            let threshold = parse_threshold_vote_clauses(
                &threshold,
                &choices,
                AbilityKind::Spell,
                ControllerRef::You,
                VoterScope::AllPlayers,
                VoteVisibility::Open,
            )
            .expect("threshold result-body entry")
            .into_ability(AbilityKind::Spell);
            let Effect::Vote {
                per_choice_effect, ..
            } = threshold.effect.as_ref()
            else {
                panic!("{threshold:?}");
            };
            assert_nested_population(&per_choice_effect[0]);
            // The suffix tally entry (1283), not a following damage sentence.
            let suffix = format!("{body} for each ember vote.");
            let (_, _, definition, _) =
                parse_vote_for_each_suffix_clause(&suffix, &choices, AbilityKind::Spell)
                    .expect("suffix aggregate body entry");
            assert_nested_population(&definition.value);
        }
    }

    #[test]
    fn vote_aggregate_parent_controller_population_neutral_entries_remain_tallied() {
        // The prefix aggregate entry (243) requires a bindable count after its
        // "equal to ... votes" suffix is removed; it is still part of the vote.
        let prefix = parse_vote_block(
            "Each player votes for ember or frost. You create a number of Treasure tokens equal to the number of ember votes. For each frost vote, draw a card.",
            AbilityKind::Spell,
        ).expect("prefix aggregate body entry");
        let Effect::Vote {
            per_choice_effect, ..
        } = prefix.effect.as_ref()
        else {
            panic!("{prefix:?}");
        };
        assert_eq!(
            per_choice_effect[0].effect.count_expr(),
            Some(&QuantityExpr::Ref {
                qty: QuantityRef::VoteCount {
                    choice_index: Some(0)
                },
            })
        );

        // The conjoined entry (633) reconstructs each fragment with the shared
        // player subject, then binds its magnitude. Neither is a new ability.
        let choices = vec!["ember".to_string(), "frost".to_string()];
        let (_, pairs) = parse_conjoined_suffix_clauses(
            "Each opponent loses 1 life for each ember vote and discards a card for each frost vote.",
            &choices, AbilityKind::Spell,
        ).expect("conjoined suffix body entries");
        for (idx, definition) in pairs {
            assert_eq!(
                definition.value.effect.count_expr(),
                Some(&QuantityExpr::Ref {
                    qty: QuantityRef::VoteCount {
                        choice_index: Some(idx as u32)
                    },
                })
            );
        }
    }

    /// CR 115.1 + CR 701.38c + CR 608.2c: "You and target opponent each
    /// secretly choose 1, 2, or 3. Then those choices are revealed. If they
    /// match, … Otherwise, …" declares the opponent target, makes the
    /// controller and that player the choosers, and gates the first branch on
    /// every chooser picking the same number.
    #[test]
    fn you_and_target_opponent_secret_choice_branches_on_a_match() {
        let def = parse_vote_block(
            "You and target opponent each secretly choose 1, 2, or 3. Then those choices are \
             revealed. If they match, sacrifice this artifact. Otherwise, draw a card.",
            AbilityKind::Activated,
        )
        .expect("secret choice parses");
        assert!(
            matches!(&*def.effect, Effect::TargetOnly { .. }),
            "{:?}",
            def.effect
        );
        let vote = def.sub_ability.as_deref().expect("the choice");
        let Effect::Vote {
            choices,
            voter_scope,
            visibility,
            ..
        } = &*vote.effect
        else {
            panic!("the choice: {:?}", vote.effect);
        };
        assert_eq!(choices, &["1", "2", "3"]);
        assert!(matches!(voter_scope, VoterScope::ControllerAndTargetPlayer));
        assert!(matches!(visibility, VoteVisibility::Secret));
        let branch = vote.sub_ability.as_deref().expect("the match branch");
        assert!(matches!(&*branch.effect, Effect::Sacrifice { .. }));
        let Some(AbilityCondition::Or { conditions }) = &branch.condition else {
            panic!("the match condition: {:?}", branch.condition);
        };
        assert_eq!(conditions.len(), 3);
        assert!(matches!(
            branch.else_ability.as_deref().map(|e| &*e.effect),
            Some(Effect::Draw { .. })
        ));
    }
}
