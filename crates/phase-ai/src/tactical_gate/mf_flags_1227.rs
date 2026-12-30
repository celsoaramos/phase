//! Shrink spell that kills nothing (MagicFinder "jogada ruim do robô" f2e26a6d, handled
//! 27/12/2026). At the beginning of its own combat the robot cast Moment of Craving ("Target
//! creature gets -2/-2 until end of turn. You gain 2 life.") with a 2/3 as the opponent's only
//! creature: a removal spell spent for 2 life.
//!
//! The shrink ends at cleanup (CR 514.2), so off combat it matters only if it takes a creature
//! to 0 toughness (CR 704.5f) or below its marked damage (CR 704.5g). Rejects only on proof,
//! and keeps the action otherwise (fail open):
//! - the spell does nothing but lower toughness by a fixed amount and gain life;
//! - no legal creature of an opponent dies to it;
//! - nothing is on the stack and no attack is under way. An instant can still be cast once
//!   attackers are declared; a sorcery is held back only after combat, because before it the
//!   shrink may open the way for the robot's attack;
//! - the robot has no mana for a second harmful spell that could finish the creature, no
//!   trigger that rewards the cast or the life, and no full hand to discard from.

use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::types::ability::{Effect, PtValue};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::triggers::TriggerMode;

use super::{caster_has_cast_payoff, deals_damage, has_toughness_shrink, GateDecision};
use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::{extract_target_filter, targets_creatures_only};
use crate::zone_eval::available_mana;

/// CR 402.2: past this many cards the robot discards at cleanup, and the card is free.
const HAND_LIMIT: usize = 7;

/// The total toughness the spell takes away, when that and life are all it does.
fn pure_shrink(effects: &[&Effect]) -> Option<i32> {
    let mut shrink = 0;
    for effect in effects {
        match effect {
            Effect::Pump {
                power: PtValue::Fixed(power),
                toughness: PtValue::Fixed(toughness),
                ..
            } if *power <= 0 && *toughness < 0 && targets_creatures_only(effect) => {
                shrink -= toughness;
            }
            Effect::GainLife { .. } => {}
            _ => return None,
        }
    }
    (shrink > 0).then_some(shrink)
}

fn is_harmful_to_creatures(card: &GameObject) -> bool {
    let effects: Vec<&Effect> = card
        .abilities
        .iter()
        .map(|ability| ability.effect.as_ref())
        .collect();
    deals_damage(&effects) || has_toughness_shrink(&effects)
}

/// `CastSpell` of a pure shrink that kills nothing, outside combat.
pub(super) fn assess_shrink_that_kills_nothing(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !ctx.state.stack.is_empty()
        || ctx
            .state
            .combat
            .as_ref()
            .is_some_and(|combat| !combat.attackers.is_empty())
    {
        return None;
    }
    let spell = ctx.state.objects.get(object_id)?;
    let types = &spell.card_types.core_types;
    if !types.contains(&CoreType::Instant)
        && !(types.contains(&CoreType::Sorcery) && ctx.state.phase == Phase::PostCombatMain)
    {
        return None;
    }
    let effects = ctx.effects();
    let shrink = pure_shrink(&effects)?;
    let dies = |object: &GameObject| {
        object.toughness.is_none_or(|toughness| {
            toughness - shrink <= i32::try_from(object.damage_marked).unwrap_or(i32::MAX)
        })
    };
    let kills = effects
        .iter()
        .filter(|effect| matches!(effect, Effect::Pump { .. }))
        .filter_map(|effect| extract_target_filter(effect))
        .any(|filter| {
            ctx.has_legal_opponent_creature_target(filter, *object_id, |id| {
                ctx.state.objects.get(&id).is_none_or(dies)
            })
        });
    if kills {
        return None;
    }
    let robot = ctx
        .state
        .players
        .iter()
        .find(|player| player.id == ctx.ai_player)?;
    let mana_left =
        available_mana(ctx.state, ctx.ai_player).saturating_sub(spell.mana_cost.mana_value());
    let follow_up = robot
        .hand
        .iter()
        .filter(|id| *id != object_id)
        .filter_map(|id| ctx.state.objects.get(id))
        .any(|card| card.mana_cost.mana_value() <= mana_left && is_harmful_to_creatures(card));
    // CR 119.9: "whenever you gain life" is a reason of its own.
    let rewards_life = battlefield_active_triggers(ctx.state).any(|(source, active)| {
        source.controller == ctx.ai_player
            && matches!(active.definition.mode, TriggerMode::LifeGained)
    });
    if follow_up
        || rewards_life
        || robot.hand.len() > HAND_LIMIT
        || caster_has_cast_payoff(ctx.state, *object_id)
    {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1227 reject {:?}: -{shrink} toughness kills nothing",
            spell.name
        );
    }
    Some(GateDecision::Reject)
}
