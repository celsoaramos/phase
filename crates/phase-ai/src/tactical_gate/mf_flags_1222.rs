//! Two casts whose value is provably nothing or strictly better later (MagicFinder
//! "jogada ruim do robô", handled 22/12/2026).
//!
//! - flags 3eb59981 and 230a6cb7: Turn Inside Out ("Target creature gets +3/+0 until
//!   end of turn. When it dies this turn, manifest dread.") cast in the robot's OWN
//!   draw step. CR 500.5 + CR 514.2: the main phases and the combat of the same turn are
//!   still ahead and the effect lasts until end of turn, so waiting loses nothing —
//!   not even a prowess trigger, which lasts exactly as long — and keeps the draw
//!   and the opponent's reactions in view.
//! - flag cf46fb35: Savage Beating at the beginning of combat with no creature:
//!   double strike and untap for "creatures you control", then one more combat with
//!   nobody to attack.
//!
//! Both reject only on proof and keep the action otherwise (fail open).

use engine::types::ability::{
    ControllerRef, DelayedTriggerCondition, DelayedTriggerLifetime, Effect, TargetFilter,
    TypeFilter,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::phase::{Phase, PhaseGroup, TurnSegment};

use super::mf_flags_1124::is_combat_trick_effect;
use super::GateDecision;
use crate::policies::context::PolicyContext;

fn instant_cast_from_priority(ctx: &PolicyContext<'_>) -> bool {
    matches!(ctx.candidate.action, GameAction::CastSpell { .. })
        && matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        && ctx.state.active_player == ctx.ai_player
        && ctx.cast_facts().is_some_and(|facts| {
            let types = &facts.object.card_types.core_types;
            types.contains(&CoreType::Instant) && !types.contains(&CoreType::Creature)
        })
}

/// An until-end-of-turn trick in the robot's own upkeep or draw step.
pub(super) fn assess_early_step_trick(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !instant_cast_from_priority(ctx) || !matches!(ctx.state.phase, Phase::Upkeep | Phase::Draw) {
        return None;
    }
    // Something of an opponent's on the stack may be what the trick answers.
    if ctx
        .state
        .stack
        .iter()
        .any(|entry| entry.controller != ctx.ai_player)
    {
        return None;
    }
    // CR 500.5: mana floating now is lost when the step ends; it may be the reason.
    let floating = ctx
        .state
        .players
        .iter()
        .find(|p| p.id == ctx.ai_player)
        .is_none_or(|p| p.mana_pool.total() > 0);
    if floating {
        return None;
    }
    let effects = ctx.effects();
    let tricks = effects
        .iter()
        .filter(|effect| is_combat_trick_effect(effect))
        .count();
    (tricks > 0
        && effects
            .iter()
            .all(|effect| is_combat_trick_effect(effect) || is_dies_this_turn_rider(effect)))
    .then_some(GateDecision::Reject)
}

/// CR 603.7b: "When it dies this turn, …" — no value of its own before combat.
fn is_dies_this_turn_rider(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::CreateDelayedTrigger {
            condition: DelayedTriggerCondition::WhenDies {
                filter: TargetFilter::ParentTarget,
                lifetime: DelayedTriggerLifetime::ThisTurn,
            },
            ..
        }
    )
}

/// A spell that only affects "creatures you control" and adds combat phases, cast
/// during the robot's combat while it controls no creature.
pub(super) fn assess_own_creatures_spell_without_creatures(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    if !instant_cast_from_priority(ctx) || !ctx.state.phase.is_combat() {
        return None;
    }
    let controls_creature = ctx.state.battlefield.iter().any(|id| {
        ctx.state.objects.get(id).is_some_and(|object| {
            object.controller == ctx.ai_player
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
    });
    if controls_creature || super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player) {
        return None;
    }
    let effects = ctx.effects();
    let reaches_own_creatures = |effect: &&&Effect| match effect {
        Effect::GenericEffect {
            static_abilities,
            target: None,
            ..
        } => {
            !static_abilities.is_empty()
                && static_abilities.iter().all(|definition| {
                    definition
                        .affected
                        .as_ref()
                        .is_some_and(is_creatures_you_control)
                })
        }
        Effect::PumpAll { target, .. } | Effect::SetTapState { target, .. } => {
            is_creatures_you_control(target)
        }
        _ => false,
    };
    let extra_combat = |effect: &&&Effect| {
        matches!(
            effect,
            Effect::AdditionalPhase {
                segment: TurnSegment::Phase(PhaseGroup::Combat),
                followed_by,
                ..
            } if followed_by.is_empty()
        )
    };
    (effects.iter().filter(reaches_own_creatures).count() > 0
        && effects
            .iter()
            .all(|effect| reaches_own_creatures(&effect) || extra_combat(&effect)))
    .then_some(GateDecision::Reject)
}

fn is_creatures_you_control(filter: &TargetFilter) -> bool {
    matches!(
        filter,
        TargetFilter::Typed(typed)
            if typed.controller == Some(ControllerRef::You)
                && typed.type_filters.contains(&TypeFilter::Creature)
    )
}
