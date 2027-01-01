//! CR 706.2 + CR 706.4: changing the results of a die roll after the dice land and before
//! anything uses them (`StaticMode::AdjustDieRolls`).
//!
//! Every roll passes through [`settle`] once its CR 706.6 ignored rolls are known: an
//! `Effect::RollDie` and the CR 701.52a roll to visit Attractions alike. When the roller
//! controls something that can change a result, the roll waits on
//! `WaitingFor::DieRollAdjustment`; otherwise it goes straight on.

use std::ops::ControlFlow;

use crate::game::cost_payability::AbilityCostPayability;
use crate::game::{costs, functioning_abilities};
use crate::types::ability::{
    AbilityCost, ContinuousModification, DieRollIgnoreRule, Duration, Effect, EffectError,
    ResolvedAbility, TargetFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::resolution::{
    DieResultChange, DieRollAdjustmentOption, DieRollContinuation, PendingDieRoll,
};
use crate::types::statics::{CastFrequency, DieRollAdjustment, StaticMode};

use super::{roll_die, ResolutionProgress};
use crate::game::engine::EngineError;

/// The most dice whose every combination is offered to be rerolled together; past it, the
/// offer is each die alone or all of them.
const MAX_REROLL_COMBINATION_DICE: usize = 5;

/// CR 706.2: go on from the settled ignore set, letting the roller change the surviving
/// results first when something they control says they may.
pub(crate) fn settle(
    state: &mut GameState,
    pending: PendingDieRoll,
    ignored: Vec<usize>,
    events: &mut Vec<GameEvent>,
    ability: Option<&ResolvedAbility>,
) -> Result<ResolutionProgress, EffectError> {
    let (pending, ignored) = match choose_ignored(state, pending, ignored) {
        ControlFlow::Continue(settled) => settled,
        ControlFlow::Break(()) => return Ok(ResolutionProgress::Waiting),
    };
    open(state, pending, ignored, Vec::new(), events, ability)
}

/// CR 706.6: "you choose one of those rolls to ignore" (Bamboozling Beeble) — the
/// effect's controller picks among the rolls the other rules left. `Break` when the roll
/// waits for that pick, which comes back through [`settle`].
fn choose_ignored(
    state: &mut GameState,
    mut pending: PendingDieRoll,
    mut ignored: Vec<usize>,
) -> ControlFlow<(), (PendingDieRoll, Vec<usize>)> {
    while let Some(rule) = pending
        .ignore_rules
        .iter()
        .position(|rule| matches!(rule, DieRollIgnoreRule::Chosen { .. }))
    {
        let DieRollIgnoreRule::Chosen { chooser } = pending.ignore_rules.remove(rule) else {
            unreachable!("the position names a chosen rule");
        };
        let left: Vec<usize> = (0..pending.results.len())
            .filter(|die| !ignored.contains(die))
            .collect();
        if left.len() <= 1 {
            ignored.extend(left);
            continue;
        }
        // CR 800.4h: with that player gone, the next in turn order picks.
        let chooser = chooser.unwrap_or(pending.roller);
        let chooser = if crate::game::players::is_alive(state, chooser) {
            chooser
        } else {
            crate::game::players::next_player_in_turn_order(state, chooser)
        };
        state.waiting_for = WaitingFor::DieKeepChoice {
            player: chooser,
            results: pending.results.clone(),
            ignorable_indices: left,
            ignore_count: 1,
        };
        pending.forced_ignored = ignored;
        state.push_die_roll_frame(pending);
        return ControlFlow::Break(());
    }
    ControlFlow::Continue((pending, ignored))
}

/// CR 706.2: offer what is left to change after one change was made.
pub(crate) fn reopen(
    state: &mut GameState,
    pending: PendingDieRoll,
    used: Vec<(ObjectId, usize)>,
    events: &mut Vec<GameEvent>,
) -> Result<ResolutionProgress, EffectError> {
    let ignored = pending.forced_ignored.clone();
    open(state, pending, ignored, used, events, None)
}

fn open(
    state: &mut GameState,
    mut pending: PendingDieRoll,
    ignored: Vec<usize>,
    used: Vec<(ObjectId, usize)>,
    events: &mut Vec<GameEvent>,
    ability: Option<&ResolvedAbility>,
) -> Result<ResolutionProgress, EffectError> {
    let options = options(state, &pending, &ignored, &used);
    if options.is_empty() {
        return finish(state, pending, ignored, events, ability);
    }
    state.waiting_for = WaitingFor::DieRollAdjustment {
        player: pending.roller,
        sides: pending.sides,
        results: (0..pending.results.len())
            .map(|die| result_of(&pending, die))
            .collect(),
        options,
        used,
    };
    pending.forced_ignored = ignored;
    state.push_die_roll_frame(pending);
    Ok(ResolutionProgress::Waiting)
}

/// CR 706.4: the results stand; whoever rolled uses them.
pub(crate) fn finish(
    state: &mut GameState,
    pending: PendingDieRoll,
    ignored: Vec<usize>,
    events: &mut Vec<GameEvent>,
    ability: Option<&ResolvedAbility>,
) -> Result<ResolutionProgress, EffectError> {
    if matches!(state.waiting_for, WaitingFor::DieRollAdjustment { .. }) {
        state.waiting_for = WaitingFor::Priority {
            player: pending.controller,
        };
    }
    match pending.continuation {
        DieRollContinuation::Resolution => {
            roll_die::resume_after_ignore(state, pending, ignored, events, ability)
        }
        DieRollContinuation::RollToVisitAttractions => {
            crate::game::attractions::finish_roll_to_visit(state, &pending, &ignored, events);
            Ok(ResolutionProgress::Complete)
        }
    }
}

/// The result a die shows now, before the roll's own modifier.
fn result_of(pending: &PendingDieRoll, die: usize) -> u8 {
    pending
        .adjusted
        .get(die)
        .copied()
        .flatten()
        .unwrap_or(pending.results[die])
}

fn options(
    state: &GameState,
    pending: &PendingDieRoll,
    ignored: &[usize],
    used: &[(ObjectId, usize)],
) -> Vec<DieRollAdjustmentOption> {
    let mut options = Vec::new();
    for (source, definition) in functioning_abilities::game_active_statics(state) {
        let StaticMode::AdjustDieRolls {
            adjustment,
            sides,
            result,
            cost,
            frequency,
        } = &definition.mode
        else {
            continue;
        };
        // CR 109.5: "you roll" — the dice of the source's controller. CR 614.12: a die
        // rolled as a permanent enters is rolled before its own abilities function.
        if crate::game::engine_replacement::entrant_has_not_entered(state, source.id)
            || source.controller != pending.roller
            || sides.is_some_and(|sides| sides != pending.sides)
            || (*frequency == CastFrequency::OncePerTurn
                && state
                    .die_adjusters_used
                    .as_ref()
                    .is_some_and(|used| used.contains(&source.id)))
            // CR 118.3: a cost that can't be paid can't be offered.
            || cost.as_ref().is_some_and(|cost| {
                !cost.is_payable_for_replacement(state, pending.roller, source.id)
            })
        {
            continue;
        }
        let dice: Vec<usize> = (0..pending.results.len())
            .filter(|die| !ignored.contains(die))
            .filter(|&die| result.is_none_or(|result| result_of(pending, die) == result))
            .collect();
        let mut offer = |change| {
            options.push(DieRollAdjustmentOption {
                source_id: source.id,
                change,
            });
        };
        match adjustment {
            DieRollAdjustment::ShiftByOne => {
                for die in dice {
                    if used.contains(&(source.id, die)) {
                        continue;
                    }
                    offer(DieResultChange::Increase { die });
                    if result_of(pending, die) > 0 {
                        offer(DieResultChange::Decrease { die });
                    }
                }
            }
            DieRollAdjustment::Reroll if result.is_some() => {
                for die in dice {
                    offer(DieResultChange::Reroll { dice: vec![die] });
                }
            }
            DieRollAdjustment::Reroll => {
                for dice in combinations(&dice) {
                    offer(DieResultChange::Reroll { dice });
                }
            }
            DieRollAdjustment::ExchangeWithBasePowerOrToughness => {
                // CR 706.2: one result per roll, and the result is the number after the
                // roll's own modifier, which only an unmodified roll shows here.
                if used.iter().any(|(user, _)| *user == source.id)
                    || pending.modifier.is_some()
                    || base_stats(state, source.id).is_none()
                {
                    continue;
                }
                for die in dice {
                    offer(DieResultChange::ExchangeWithBasePower { die });
                    offer(DieResultChange::ExchangeWithBaseToughness { die });
                }
            }
        }
    }
    options
}

/// "one or more dice": every non-empty choice among them, smaller ones first.
fn combinations(dice: &[usize]) -> Vec<Vec<usize>> {
    if dice.len() > MAX_REROLL_COMBINATION_DICE {
        return dice
            .iter()
            .map(|&die| vec![die])
            .chain([dice.to_vec()])
            .collect();
    }
    let mut all: Vec<Vec<usize>> = (1..1usize << dice.len())
        .map(|picked| {
            dice.iter()
                .enumerate()
                .filter(|(bit, _)| picked & (1 << bit) != 0)
                .map(|(_, &die)| die)
                .collect()
        })
        .collect();
    all.sort_by_key(Vec::len);
    all
}

/// CR 208.4b: a creature's base power and toughness, as the effects that set them left it.
fn base_stats(state: &GameState, id: ObjectId) -> Option<(i32, i32)> {
    let object = state.objects.get(&id)?;
    Some((
        object.layer_base_power.or(object.base_power)?,
        object.layer_base_toughness.or(object.base_toughness)?,
    ))
}

/// CR 706.2 + CR 118.12: pay for the change and make it.
pub(crate) fn apply(
    state: &mut GameState,
    player: PlayerId,
    pending: &mut PendingDieRoll,
    choice: &DieRollAdjustmentOption,
    events: &mut Vec<GameEvent>,
) -> Result<(), EngineError> {
    let source = choice.source_id;
    let (cost, frequency) = state
        .objects
        .get(&source)
        .and_then(|object| {
            functioning_abilities::active_static_definitions(state, object).find_map(|definition| {
                match &definition.mode {
                    StaticMode::AdjustDieRolls {
                        cost, frequency, ..
                    } => Some((cost.clone(), *frequency)),
                    _ => None,
                }
            })
        })
        .ok_or_else(|| {
            EngineError::InvalidAction("The permanent no longer changes die rolls".to_string())
        })?;
    if let Some(cost) = cost {
        pay(state, player, source, &cost, events)?;
    }
    if frequency == CastFrequency::OncePerTurn {
        state
            .die_adjusters_used
            .get_or_insert_with(Box::default)
            .push(source);
    }

    pending.adjusted.resize(pending.results.len(), None);
    match &choice.change {
        DieResultChange::Increase { die } => {
            pending.adjusted[*die] = Some(result_of(pending, *die).saturating_add(1));
        }
        DieResultChange::Decrease { die } => {
            pending.adjusted[*die] = Some(result_of(pending, *die).saturating_sub(1));
        }
        DieResultChange::Reroll { dice } => {
            for &die in dice {
                // CR 706.2: the new roll has its own natural result.
                pending.results[die] = roll_die::roll_natural(state, pending.sides);
                pending.adjusted[die] = None;
            }
        }
        DieResultChange::ExchangeWithBasePower { die } => {
            let result = i32::from(result_of(pending, *die));
            if let Some((power, _)) = base_stats(state, source) {
                pending.adjusted[*die] = Some(as_result(power));
                set_base_stat(
                    state,
                    source,
                    player,
                    ContinuousModification::SetPower { value: result },
                );
            }
        }
        DieResultChange::ExchangeWithBaseToughness { die } => {
            let result = i32::from(result_of(pending, *die));
            if let Some((_, toughness)) = base_stats(state, source) {
                pending.adjusted[*die] = Some(as_result(toughness));
                set_base_stat(
                    state,
                    source,
                    player,
                    ContinuousModification::SetToughness { value: result },
                );
            }
        }
    }
    Ok(())
}

fn pay(
    state: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    cost: &AbilityCost,
    events: &mut Vec<GameEvent>,
) -> Result<(), EngineError> {
    // CR 122.1: "remove a … counter from this creature" (Xenosquirrels). The shared
    // resolution payment has no arm for it, as the unless-cost payment of the same shape
    // (Junk Golem) notes.
    if let AbilityCost::RemoveCounter {
        count,
        counter_type,
        target: None,
        ..
    } = cost
    {
        let kind = super::counters::resolve_counter_match_for_removal(state, source, counter_type)
            .filter(|kind| {
                state
                    .objects
                    .get(&source)
                    .and_then(|object| object.counters.get(kind))
                    .is_some_and(|present| present >= count)
            });
        if let Some(kind) = kind {
            super::counters::remove_counter_with_replacement(state, source, kind, *count, events);
            return Ok(());
        }
    } else {
        let payment = ResolvedAbility::new(Effect::NoOp, Vec::new(), source, player);
        if costs::pay_ability_cost_for_resolution(state, player, cost, &payment, events)?
            == costs::PaymentOutcome::Paid
        {
            return Ok(());
        }
    }
    Err(EngineError::InvalidAction(
        "The change to the die roll can't be paid for".to_string(),
    ))
}

/// CR 107.1b: a result is never negative.
fn as_result(value: i32) -> u8 {
    u8::try_from(value.max(0)).unwrap_or(u8::MAX)
}

/// CR 613.4b: the creature's base power or toughness becomes the result, for good.
fn set_base_stat(
    state: &mut GameState,
    source: ObjectId,
    player: PlayerId,
    modification: ContinuousModification,
) {
    state.add_transient_continuous_effect(
        source,
        player,
        Duration::Permanent,
        TargetFilter::SpecificObject { id: source },
        vec![modification],
        None,
    );
    crate::game::layers::flush_layers(state);
}
