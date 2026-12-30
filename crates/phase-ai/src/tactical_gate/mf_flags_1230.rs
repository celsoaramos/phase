//! Two activations that spent something for nothing (MagicFinder "jogada ruim do robô",
//! 29/12/2026).
//!
//! - ce484387: Hex Parasite ("{X}{B/P}: Remove up to X counters from target permanent. For
//!   each counter removed this way, ~ gets +1/+0 until end of turn.") activated over and
//!   over with X = 0, paying 2 life each time.
//! - 66fdb20f: Goblin Bombardment fed Krenko, Tin Street Kingpin, the robot's only creature,
//!   for 1 damage.
//!
//! Both reject only on proof; anything unrecognized keeps the action (fail open).

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::targeting::find_legal_targets;
use engine::game::{max_x_value, players};
use engine::types::ability::{
    AbilityCost, AbilityDefinition, Effect, EffectScope, QuantityExpr, QuantityRef, TargetFilter,
    TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::mana::ManaCost;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

use super::mf_flags_1116::reads_leaving;
use super::mf_flags_1225::{creatures, power};
use super::GateDecision;
use crate::policies::context::PolicyContext;

/// The source and ability of an `ActivateAbility` at priority.
fn activated<'a>(ctx: &PolicyContext<'a>) -> Option<(&'a GameObject, &'a AbilityDefinition)> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. }) {
        return None;
    }
    let source = ctx.state.objects.get(source_id)?;
    Some((source, source.abilities.get(*ability_index)?))
}

fn is_x(count: &QuantityExpr) -> bool {
    match count {
        QuantityExpr::UpTo { max } => is_x(max),
        QuantityExpr::Ref {
            qty: QuantityRef::Variable { name },
        } => name == "X",
        _ => false,
    }
}

/// "{X}…: Remove [up to] X counters from target permanent", whose only follow-up pumps the
/// source once per counter removed.
fn removes_x_counters(ability: &AbilityDefinition) -> Option<(&ManaCost, &TargetFilter)> {
    let Some(AbilityCost::Mana { cost }) = &ability.cost else {
        return None;
    };
    let Effect::RemoveCounter {
        count,
        target,
        scope: EffectScope::Single,
        ..
    } = ability.effect.as_ref()
    else {
        return None;
    };
    let rider_is_the_pump = ability.sub_ability.as_deref().is_none_or(|rider| {
        rider.sub_ability.is_none()
            && rider.else_ability.is_none()
            && matches!(
                rider.effect.as_ref(),
                Effect::Pump {
                    target: TargetFilter::SelfRef,
                    ..
                }
            )
            && matches!(
                rider.repeat_for,
                Some(QuantityExpr::Ref {
                    qty: QuantityRef::PreviousEffectAmount { .. }
                })
            )
    });
    (is_x(count) && rider_is_the_pump && ability.else_ability.is_none()).then_some((cost, target))
}

/// A permanent with counters the robot may want gone: any on an opponent's, and on its own
/// anything but +1/+1 counters (a Saga's lore, -1/-1, stun).
fn counters_worth_removing(state: &GameState, player: PlayerId, object: &GameObject) -> bool {
    object.counters.iter().any(|(kind, count)| {
        *count > 0
            && (players::is_opponent(state, player, object.controller)
                || *kind != CounterType::Plus1Plus1)
    })
}

/// `ActivateAbility` that removes X counters while X can only be 0, or while no legal target
/// has a counter worth removing.
pub(super) fn assess_counter_removal_for_nothing(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let (source, ability) = activated(ctx)?;
    let (cost, target) = removes_x_counters(ability)?;
    let state = ctx.state;
    let nothing_to_remove = || {
        !find_legal_targets(state, target, ctx.ai_player, source.id)
            .into_iter()
            .any(|legal| match legal {
                TargetRef::Object(id) => state
                    .objects
                    .get(&id)
                    .is_some_and(|object| counters_worth_removing(state, ctx.ai_player, object)),
                TargetRef::Player(_) => true,
            })
    };
    (max_x_value(state, ctx.ai_player, cost, Some(source.id)) == 0 || nothing_to_remove())
        .then_some(GateDecision::Reject)
}

/// `ActivateAbility` paid with a creature card, the only thing the robot can sacrifice, for
/// fixed damage that ends no opponent and kills no creature bigger than the one given up. Only
/// with an empty stack and outside combat, where that creature is in no danger.
pub(super) fn assess_last_body_for_a_ping(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let (source, ability) = activated(ctx)?;
    let state = ctx.state;
    if !state.stack.is_empty() || state.combat.is_some() || ability.sub_ability.is_some() {
        return None;
    }
    let Some(AbilityCost::Sacrifice(cost)) = &ability.cost else {
        return None;
    };
    let Effect::DealDamage {
        amount: QuantityExpr::Fixed { value },
        damage_source: None,
        ..
    } = ability.effect.as_ref()
    else {
        return None;
    };
    let filter_ctx = FilterContext::from_source(state, source.id);
    let payers: Vec<&GameObject> = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|object| {
            object.controller == ctx.ai_player
                && matches_target_filter(state, object.id, &cost.target, &filter_ctx)
        })
        .collect();
    let [body] = payers[..] else {
        return None;
    };
    if cost.requirement.fixed_count() != Some(1)
        || body.is_token
        || !body.card_types.core_types.contains(&CoreType::Creature)
        || body.id == source.id
    {
        return None;
    }
    // Something of the robot's is paid when a permanent leaves: the death may be the point.
    if battlefield_active_triggers(state).any(|(watcher, active)| {
        watcher.controller == ctx.ai_player
            && reads_leaving(&active.definition.mode)
            && active.definition.destination != Some(Zone::Battlefield)
    }) {
        return None;
    }
    let worth_it = players::opponents(state, ctx.ai_player)
        .into_iter()
        .any(|opponent| {
            state
                .players
                .iter()
                .any(|p| p.id == opponent && p.life <= *value)
                || creatures(state, opponent).any(|creature| {
                    power(creature) > power(body)
                        && creature
                            .toughness
                            .is_some_and(|t| t - creature.damage_marked as i32 <= *value)
                })
        });
    (!worth_it).then_some(GateDecision::Reject)
}
