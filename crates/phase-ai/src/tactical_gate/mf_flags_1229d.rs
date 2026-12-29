//! Two plays that left the robot worse off (MagicFinder "jogada ruim do robô",
//! 29/12/2026).
//!
//! - 53bbe788: Cleansing Nova ("Destroy all creatures.") at 8 life against Blood Artist and
//!   Zulaport Cutthroat with twenty creatures on the battlefield. The death triggers take
//!   more life than the robot has.
//! - 41d56898: outlast on Abzan Falconer 7/8, the best body on the board, at 7 life facing
//!   19 power. One +1/+1 counter for a tapped blocker.
//!
//! Both reject only on proof; anything unrecognized keeps the action (fail open).

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::types::ability::{AbilityDefinition, Effect, PlayerFilter, QuantityExpr, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::GameState;
use engine::types::keywords::Keyword;
use engine::types::player::PlayerId;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::mf_flags_1225::{activation_cost, creatures, power, sole_opponent, taps_itself};
use super::GateDecision;
use crate::policies::context::PolicyContext;

fn life(state: &GameState, id: PlayerId) -> Option<i32> {
    state.players.iter().find(|p| p.id == id).map(|p| p.life)
}

/// Life one death trigger takes from `victim`: "target player loses N life" (its controller
/// aims it) or "each opponent loses N life", with a fixed N and no condition.
fn death_drain(execute: &AbilityDefinition) -> i32 {
    let Effect::LoseLife {
        amount: QuantityExpr::Fixed { value },
        target,
    } = execute.effect.as_ref()
    else {
        return 0;
    };
    let reaches_an_opponent = matches!(target, Some(TargetFilter::Player))
        || (target.is_none() && matches!(execute.player_scope, Some(PlayerFilter::Opponent)));
    if reaches_an_opponent && execute.condition.is_none() && !execute.optional {
        (*value).max(0)
    } else {
        0
    }
}

/// `CastSpell` of a sorcery or instant that destroys creatures en masse while the
/// opponents' death triggers would take the caster's whole life for it.
pub(super) fn assess_sweep_the_drain_makes_lethal(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    let spell = state.objects.get(object_id)?;
    if !spell
        .card_types
        .core_types
        .iter()
        .any(|t| matches!(t, CoreType::Instant | CoreType::Sorcery))
    {
        return None;
    }
    let my_life = life(state, ctx.ai_player)?;
    let spell_ctx = FilterContext::from_source(state, spell.id);
    let drain_of = |filter: &TargetFilter| -> i32 {
        let dying: Vec<&GameObject> = state
            .battlefield
            .iter()
            .filter_map(|id| state.objects.get(id))
            .filter(|object| {
                object.card_types.core_types.contains(&CoreType::Creature)
                    && object.is_phased_in()
                    && !object.has_keyword(&Keyword::Indestructible)
                    && matches_target_filter(state, object.id, filter, &spell_ctx)
            })
            .collect();
        battlefield_active_triggers(state)
            .filter(|(source, active)| {
                is_opponent(state, ctx.ai_player, source.controller)
                    && active.definition.mode == TriggerMode::ChangesZone
                    && active.definition.origin == Some(Zone::Battlefield)
                    && active.definition.destination == Some(Zone::Graveyard)
                    && active.definition.condition.is_none()
                    && active.definition.constraint.is_none()
                    && !active.definition.batched
            })
            .map(|(source, active)| {
                let (Some(execute), Some(valid)) = (
                    active.definition.execute.as_deref(),
                    active.definition.valid_card.as_ref(),
                ) else {
                    return 0;
                };
                let drain = death_drain(execute);
                if drain == 0 {
                    return 0;
                }
                let watcher = FilterContext::from_source(state, source.id);
                let deaths = dying
                    .iter()
                    .filter(|object| matches_target_filter(state, object.id, valid, &watcher))
                    .count();
                drain.saturating_mul(deaths as i32)
            })
            .sum()
    };
    spell
        .abilities
        .iter()
        .filter_map(|ability| match ability.effect.as_ref() {
            Effect::DestroyAll { target, .. } if ability.condition.is_none() => Some(target),
            _ => None,
        })
        .any(|filter| drain_of(filter) >= my_life)
        .then_some(GateDecision::Reject)
}

/// `{T}` of an untapped creature whose only yield is a +1/+1 counter on itself (outlast),
/// while the opponent's board has lethal power for its next attack and the robot's own
/// attack cannot win this turn.
pub(super) fn assess_self_counter_with_a_needed_blocker(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let state = ctx.state;
    if state.active_player != ctx.ai_player || !activation_cost(ctx).is_some_and(taps_itself) {
        return None;
    }
    let source = ctx.source_object()?;
    let effects = ctx.effects();
    if source.tapped
        || !source.card_types.core_types.contains(&CoreType::Creature)
        || effects.is_empty()
        || !effects.iter().all(|effect| {
            matches!(
                effect,
                Effect::PutCounter {
                    counter_type: CounterType::Plus1Plus1,
                    target: TargetFilter::SelfRef,
                    ..
                }
            )
        })
    {
        return None;
    }
    let opponent = sole_opponent(state, ctx.ai_player)?;
    let crackback: i32 = creatures(state, opponent).map(power).sum();
    (crackback >= life(state, ctx.ai_player)?).then_some(GateDecision::Reject)
}
