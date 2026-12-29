//! Two instants spent where they did little or nothing (MagicFinder "jogada ruim do robô",
//! 29/12/2026).
//!
//! - a6503fed: Dispatch ("Tap target creature. Metalcraft — If you control three or more
//!   artifacts, exile that creature.") without metalcraft, in the opponent's main phase, on
//!   a commander that had just come in. A summoning-sick creature neither attacks nor pays
//!   {T} this turn (CR 302.6), so tapping it changes nothing.
//! - e7c81014: Drown in the Loch ("Counter target spell … / Destroy target creature …") in
//!   the robot's own main phase, on a tapped Ape token. The token could not block, and the
//!   card is also a counterspell: the same mana does either job on the opponent's turn.
//!
//! Both reject only on proof; anything unrecognized keeps the action (fail open).

use engine::game::ability_utils::build_resolved_from_def_with_targets;
use engine::game::combat::has_summoning_sickness;
use engine::game::effects::evaluate_condition;
use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{
    AbilityDefinition, AbilityKind, Effect, EffectScope, TapStateChange, TargetFilter, TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;

use super::{caster_has_cast_payoff, GateDecision};
use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::targets_creatures_only;

/// The instant being cast from priority in a two-player game, with its spell abilities.
fn instant_in_a_duel<'a>(
    ctx: &PolicyContext<'a>,
) -> Option<(&'a GameObject, Vec<&'a AbilityDefinition>)> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || state.players.iter().filter(|p| !p.is_eliminated).count() != 2
    {
        return None;
    }
    let spell = state.objects.get(object_id)?;
    if spell.card_types.core_types != [CoreType::Instant] || caster_has_cast_payoff(state, spell.id)
    {
        return None;
    }
    let abilities = spell
        .abilities
        .iter()
        .filter(|ability| ability.kind == AbilityKind::Spell)
        .collect();
    Some((spell, abilities))
}

/// Every legal target is a creature, and `is_pointless` holds for each of an opponent's.
/// `false` without a target of an opponent's: nothing is proven about the cast.
fn every_opposing_target<'a>(
    ctx: &PolicyContext<'a>,
    filter: &TargetFilter,
    spell: &GameObject,
    is_pointless: impl Fn(&'a GameObject) -> bool,
) -> bool {
    let mut opposing = 0;
    for target in find_legal_targets(ctx.state, filter, ctx.ai_player, spell.id) {
        let TargetRef::Object(id) = target else {
            return false;
        };
        let Some(object) = ctx.state.objects.get(&id) else {
            return false;
        };
        if !is_opponent(ctx.state, ctx.ai_player, object.controller) {
            continue;
        }
        if !is_pointless(object) {
            return false;
        }
        opposing += 1;
    }
    opposing > 0
}

/// `CastSpell` that would only tap a creature with nothing left to do this turn.
pub(super) fn assess_tap_on_an_idle_creature(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let (spell, abilities) = instant_in_a_duel(ctx)?;
    if spell.modal.is_some() || ctx.state.active_player == ctx.ai_player {
        return None;
    }
    let (tap, riders) = abilities.split_first()?;
    let Effect::SetTapState {
        target: filter,
        scope: EffectScope::Single,
        state: TapStateChange::Tap,
    } = tap.effect.as_ref()
    else {
        return None;
    };
    if tap.sub_ability.is_some()
        || tap.condition.is_some()
        || !targets_creatures_only(&tap.effect)
        || riders
            .iter()
            .any(|rider| rider.condition.is_none() || rider.else_ability.is_some())
    {
        return None;
    }
    // Metalcraft and the like: read by the engine exactly as resolution would now.
    let rider_applies = |object: &GameObject| {
        riders.iter().any(|rider| {
            let resolved = build_resolved_from_def_with_targets(
                rider,
                spell.id,
                spell.controller,
                vec![TargetRef::Object(object.id)],
            );
            rider
                .condition
                .as_ref()
                .is_none_or(|condition| evaluate_condition(condition, ctx.state, &resolved))
        })
    };
    let idle = |object: &GameObject| {
        (object.tapped || has_summoning_sickness(object)) && !rider_applies(object)
    };
    every_opposing_target(ctx, filter, spell, idle).then_some(GateDecision::Reject)
}

/// `CastSpell` of a "counter target spell / destroy target creature" instant in the robot's
/// own turn, outside combat, when nothing of an opponent's is on the stack to counter and
/// every creature it could destroy is tapped, so none is in the way of an attack.
pub(super) fn assess_flexible_answer_in_own_turn(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let (spell, modes) = instant_in_a_duel(ctx)?;
    let modal = spell.modal.as_ref()?;
    let state = ctx.state;
    if modal.max_choices != 1
        || modes.len() != modal.mode_count
        || state.active_player != ctx.ai_player
        || !matches!(state.phase, Phase::PreCombatMain | Phase::PostCombatMain)
        || state
            .stack
            .iter()
            .any(|entry| is_opponent(state, ctx.ai_player, entry.controller))
    {
        return None;
    }
    let mut counters = false;
    let mut destroys = None;
    for mode in modes {
        if mode.sub_ability.is_some() || mode.else_ability.is_some() {
            return None;
        }
        match mode.effect.as_ref() {
            Effect::Counter { .. } => counters = true,
            Effect::Destroy { target, .. }
                if destroys.is_none() && targets_creatures_only(&mode.effect) =>
            {
                destroys = Some(target);
            }
            _ => return None,
        }
    }
    (counters && every_opposing_target(ctx, destroys?, spell, |object| object.tapped))
        .then_some(GateDecision::Reject)
}
