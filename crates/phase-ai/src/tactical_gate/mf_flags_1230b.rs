//! Two plays the robot lost to (MagicFinder "jogada ruim do robô", 30/12/2026).
//!
//! - 1fe895a9: Spinerock Knoll ("{R}, {T}: You may play the exiled card without paying its
//!   mana cost if an opponent was dealt 7 or more damage this turn.") activated in its own
//!   upkeep, with no damage dealt: two lands spent for nothing.
//! - 9d79208d: declined Mana Vault's "you may pay {4}. If you do, untap ~" with the mana
//!   open. The Vault's draw-step damage then started the opponent's Sanguine Bond +
//!   Exquisite Blood loop, 40 life in one go.
//!
//! Both reject only on proof; anything unrecognized keeps the action (fail open).

use engine::game::casting::ability_condition_currently_met;
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::players::is_opponent;
use engine::types::ability::{
    AbilityCost, Effect, QuantityExpr, QuantityRef, ResolvedAbility, TapStateChange, TargetFilter,
    TriggerCondition,
};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::resolution::ResolutionFrame;
use engine::types::triggers::TriggerMode;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// Mana and the source's own tap: a cost that cannot make a false payoff condition true.
fn only_mana_and_tap(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Mana { .. } | AbilityCost::Tap => true,
        AbilityCost::Composite { costs } => costs.iter().all(only_mana_and_tap),
        _ => false,
    }
}

/// `ActivateAbility` whose whole payoff hangs on a condition that is false now (CR 608.2c),
/// with nothing on the stack that could still change it before it resolves.
pub(super) fn assess_payoff_condition_unmet(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    let state = ctx.state;
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. }) || !state.stack.is_empty() {
        return None;
    }
    let ability = state
        .objects
        .get(source_id)?
        .abilities
        .get(*ability_index)?;
    if ability.sub_ability.is_some()
        || ability.else_ability.is_some()
        || !ability.cost.as_ref().is_some_and(only_mana_and_tap)
    {
        return None;
    }
    (ability_condition_currently_met(state, *source_id, *ability_index) == Some(false))
        .then_some(GateDecision::Reject)
}

/// "You may pay {N}. If you do, untap ~."
fn pays_mana_to_untap_itself(ability: &ResolvedAbility) -> bool {
    matches!(
        &ability.effect,
        Effect::PayCost {
            cost: AbilityCost::Mana { .. },
            payer: TargetFilter::Controller,
            ..
        }
    ) && ability.sub_ability.as_deref().is_some_and(|then| {
        matches!(
            &then.effect,
            Effect::SetTapState {
                target: TargetFilter::SelfRef,
                state: TapStateChange::Untap,
                ..
            }
        )
    })
}

/// Damage `source` deals to its controller in the coming draw step for being tapped.
fn tapped_draw_step_damage(state: &GameState, source: ObjectId) -> i32 {
    battlefield_active_triggers(state)
        .filter(|(object, active)| {
            object.id == source
                && active.definition.mode == TriggerMode::Phase
                && active.definition.phase == Some(Phase::Draw)
                && active.definition.condition == Some(TriggerCondition::SourceIsTapped)
        })
        .filter_map(|(_, active)| active.definition.execute.as_deref())
        .filter_map(|execute| match execute.effect.as_ref() {
            Effect::DealDamage {
                amount: QuantityExpr::Fixed { value },
                target: TargetFilter::Controller,
                ..
            } => Some((*value).max(0)),
            _ => None,
        })
        .sum()
}

fn that_much(amount: &QuantityExpr) -> bool {
    matches!(
        amount,
        QuantityExpr::Ref {
            qty: QuantityRef::EventContextAmount
        }
    )
}

/// An opponent of `player` controls both halves of the drain loop: "whenever an opponent
/// loses life, you gain that much" and "whenever you gain life, an opponent loses that much".
/// In a duel, so the life lost can only be `player`'s.
fn faces_a_drain_loop(state: &GameState, player: PlayerId) -> bool {
    let holds = |controller: PlayerId, mode: TriggerMode, half: fn(&Effect) -> bool| {
        battlefield_active_triggers(state).any(|(object, active)| {
            object.controller == controller
                && active.definition.mode == mode
                && active.definition.condition.is_none()
                && active.definition.constraint.is_none()
                && active
                    .definition
                    .execute
                    .as_deref()
                    .is_some_and(|execute| execute.condition.is_none() && half(&execute.effect))
        })
    };
    state.players.len() == 2
        && state.players.iter().any(|other| {
            is_opponent(state, player, other.id)
                && holds(
                    other.id,
                    TriggerMode::LifeLost,
                    |effect| matches!(effect, Effect::GainLife { amount, .. } if that_much(amount)),
                )
                && holds(
                    other.id,
                    TriggerMode::LifeGained,
                    |effect| matches!(effect, Effect::LoseLife { amount, .. } if that_much(amount)),
                )
        })
}

/// Declining to untap a permanent whose draw-step damage for staying tapped ends the game,
/// by itself or through an opponent's drain loop.
pub(super) fn declining_leaves_lethal_tapped_damage(ctx: &PolicyContext<'_>) -> bool {
    let GameAction::DecideOptionalEffect { accept: false } = ctx.candidate.action else {
        return false;
    };
    let state = ctx.state;
    let me = ctx.ai_player;
    let Some(ability) = state
        .resolution_stack
        .iter()
        .filter_map(|frame| match frame {
            ResolutionFrame::OptionalEffect(frame) => Some(frame.ability.as_ref()),
            _ => None,
        })
        .last()
    else {
        return false;
    };
    let asked = matches!(&ctx.decision.waiting_for, WaitingFor::OptionalEffectChoice { player, .. } if *player == me);
    let still_tapped = state
        .objects
        .get(&ability.source_id)
        .is_some_and(|source| source.tapped);
    if !asked
        || ability.controller != me
        || state.active_player != me
        || state.phase != Phase::Upkeep
        || !pays_mana_to_untap_itself(ability)
        || !still_tapped
    {
        return false;
    }
    let damage = tapped_draw_step_damage(state, ability.source_id);
    let life = state.players.iter().find(|p| p.id == me).map(|p| p.life);
    damage > 0 && (life.is_some_and(|life| life <= damage) || faces_a_drain_loop(state, me))
}
