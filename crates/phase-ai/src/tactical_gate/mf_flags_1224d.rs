//! Two older MagicFinder "jogada ruim do robô" flags, 24/12/2026.
//!
//! - 5377375d: Deadly Dispute in the robot's own upkeep, whose only possible sacrifice was
//!   Emeritus of Woe, its only creature. Two cards and a Treasure for a real body.
//! - 3aaea67a: Academic Dispute in the end step. "Blocks this turn if able" and reach did
//!   nothing after combat, and Learn with no Lesson only trades a card for a card.
//!
//! Both reject only a proven loss; anything unrecognized keeps the action (fail open).

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::types::ability::{AbilityCost, AdditionalCost, Duration, Effect, QuantityExpr};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::keywords::KeywordKind;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// Mana value from which a creature is worth more than two fresh cards.
const REAL_BODY_MANA_VALUE: u32 = 3;

pub(super) fn cast_on_an_empty_stack(ctx: &PolicyContext<'_>) -> bool {
    matches!(ctx.candidate.action, GameAction::CastSpell { .. })
        && matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        && ctx.state.stack.is_empty()
}

/// `CastSpell` that draws up to two cards for a required sacrifice only one real creature
/// of the robot's can pay, with nothing on the stack or in combat about to take it.
pub(super) fn assess_cantrip_for_the_only_body(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !cast_on_an_empty_stack(ctx) || ctx.state.combat.is_some() {
        return None;
    }
    let spell = ctx.source_object()?;
    let Some(AdditionalCost::Required(AbilityCost::Sacrifice(cost))) = &spell.additional_cost
    else {
        return None;
    };
    let effects = ctx.effects();
    if cost.requirement.fixed_count() != Some(1)
        || effects.is_empty()
        || !effects.iter().all(|effect| match effect {
            Effect::Draw {
                count: QuantityExpr::Fixed { value },
                ..
            } => *value <= 2,
            Effect::Token { name, .. } => name == "Treasure",
            _ => false,
        })
    {
        return None;
    }
    let filter_ctx = FilterContext::from_source(ctx.state, spell.id);
    let mut payers = ctx
        .state
        .battlefield
        .iter()
        .filter_map(|id| ctx.state.objects.get(id))
        .filter(|object| {
            object.controller == ctx.ai_player
                && matches_target_filter(ctx.state, object.id, &cost.target, &filter_ctx)
        });
    let body = payers.next()?;
    if payers.next().is_some()
        || body.is_token
        || body.owner != ctx.ai_player
        || !body.card_types.core_types.contains(&CoreType::Creature)
        || body.effective_mana_value() < REAL_BODY_MANA_VALUE
        || rewards_a_departure(ctx.state, ctx.ai_player)
    {
        return None;
    }
    Some(GateDecision::Reject)
}

/// The robot controls something that triggers when a permanent leaves the battlefield.
pub(super) fn rewards_a_departure(state: &GameState, player: PlayerId) -> bool {
    battlefield_active_triggers(state).any(|(source, active)| {
        source.controller == player
            && match active.definition.mode {
                TriggerMode::ChangesZone | TriggerMode::ChangesZoneAll => {
                    active.definition.origin == Some(Zone::Battlefield)
                        || active.definition.destination != Some(Zone::Battlefield)
                }
                TriggerMode::LeavesBattlefield
                | TriggerMode::Sacrificed
                | TriggerMode::SacrificedOnce => true,
                _ => false,
            }
    })
}

/// `CastSpell` after the turn's last combat whose effects are only a combat requirement,
/// until-end-of-turn keywords and a Learn with no Lesson to find.
pub(super) fn assess_combat_requirement_after_combat(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    if !cast_on_an_empty_stack(ctx)
        || !matches!(ctx.state.phase, Phase::PostCombatMain | Phase::End)
        || !ctx.state.extra_phases.is_empty()
    {
        return None;
    }
    if !is_only_a_combat_requirement(ctx) || rewards_a_cast_after_combat(ctx.state, ctx.ai_player) {
        return None;
    }
    Some(GateDecision::Reject)
}

/// The spell only makes a creature block, grants until-end-of-turn keywords and learns
/// with no Lesson to find.
pub(super) fn is_only_a_combat_requirement(ctx: &PolicyContext<'_>) -> bool {
    let effects = ctx.effects();
    effects
        .iter()
        .any(|effect| matches!(effect, Effect::ForceBlock { .. }))
        && effects.iter().all(|effect| match effect {
            Effect::ForceBlock { .. } | Effect::Learn => true,
            Effect::GenericEffect { duration, .. } => *duration == Some(Duration::UntilEndOfTurn),
            _ => false,
        })
        && !owns_an_outside_lesson(ctx.state, ctx.ai_player)
}

fn owns_an_outside_lesson(state: &GameState, player: PlayerId) -> bool {
    state
        .deck_pools
        .iter()
        .filter(|pool| pool.player == player)
        .flat_map(|pool| pool.current_sideboard.iter())
        .any(|entry| {
            entry
                .card
                .card_type
                .subtypes
                .iter()
                .any(|subtype| subtype == "Lesson")
        })
}

/// A "whenever you cast" trigger that is not a plain pump: prowess pays nothing once
/// combat is over (CR 702.108a, "until end of turn").
fn rewards_a_cast_after_combat(state: &GameState, player: PlayerId) -> bool {
    battlefield_active_triggers(state).any(|(source, active)| {
        source.controller == player
            && matches!(
                active.definition.mode,
                TriggerMode::SpellCast
                    | TriggerMode::SpellCastOrCopy
                    | TriggerMode::SpellAbilityCast
            )
            && !(source.has_keyword_kind(KeywordKind::Prowess)
                && active.definition.execute.as_ref().is_some_and(|execute| {
                    matches!(*execute.effect, Effect::Pump { .. }) && execute.sub_ability.is_none()
                }))
    })
}
