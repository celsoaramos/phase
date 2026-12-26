//! A flash creature spent before the opponent's combat, with the counterspell mana (MagicFinder
//! "jogada ruim do robô" 712d596d, 14/11/2026).
//!
//! In the opponent's precombat main phase, in response to a Skullclamp draw trigger, the robot
//! cast Night Nurse, Healer of Heroes (2/1 flash; its enters trigger returns a permanent card
//! put into the graveyard this turn, and there was none) with the mana that paid for Spell
//! Snare, No More Lies, Mana Tithe or Reprieve. The same creature can block when cast after
//! attackers are declared (CR 508, CR 509), or come in at the end step.
//!
//! `mf_flags_1107` already holds a flash creature in the upkeep and draw step. The main phase
//! is only held when a counterspell is in hand. Fails open on anything the creature could do
//! right now.

use engine::game::targeting::find_legal_targets;
use engine::game::turn_control::turn_decision_maker;
use engine::types::ability::{extract_target_filter_from_effect, Effect, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, StackEntryKind, WaitingFor};
use engine::types::phase::Phase;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;
use crate::policies::strategy_helpers::count_counterspells_in_hand;

pub(super) fn assess_flash_creature_before_combat(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    if !ctx.at_root()
        || !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || state.phase != Phase::PreCombatMain
        || state.active_player == ctx.ai_player
        || turn_decision_maker(state) == ctx.ai_player
        || !stack_ignores_a_new_creature(state)
        || count_counterspells_in_hand(state, ctx.ai_player) == 0
    {
        return None;
    }
    let object = ctx.cast_facts()?.object;
    let types = &object.card_types.core_types;
    if object.zone != Zone::Hand
        || !types.contains(&CoreType::Creature)
        || types.contains(&CoreType::Instant)
        || object.back_face.is_some()
        || object.modal.is_some()
        || !object.abilities.is_empty()
        || object.static_definitions.iter_unchecked().next().is_some()
        || object
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_some()
    {
        return None;
    }
    // Its triggers: only "when ~ enters" with a mandatory target and none legal now.
    for entry in object.trigger_definitions.iter_unchecked() {
        let trigger = entry.definition();
        if trigger.mode != TriggerMode::ChangesZone
            || trigger.destination != Some(Zone::Battlefield)
            || !matches!(trigger.valid_card, Some(TargetFilter::SelfRef))
        {
            return None;
        }
        let execute = trigger.execute.as_deref()?;
        if execute.optional_targeting || execute.multi_target.is_some() {
            return None;
        }
        let filter = extract_target_filter_from_effect(&execute.effect)?;
        if !find_legal_targets(state, filter, ctx.ai_player, object.id).is_empty() {
            return None;
        }
    }
    if super::mf_flags_1226d::board_pays_for_it(state, ctx.ai_player) {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1226e reject {:?}: waits for attackers or the end step",
            object.name
        );
    }
    Some(GateDecision::Reject)
}

/// Nothing on the stack cares about one more creature: it is empty, or every entry is an
/// ability that only draws cards or gains life. A spell or a sacrifice effect fails open.
fn stack_ignores_a_new_creature(state: &GameState) -> bool {
    state.stack.iter().all(|entry| match &entry.kind {
        StackEntryKind::ActivatedAbility { ability, .. }
        | StackEntryKind::TriggeredAbility { ability, .. } => {
            ability.sub_ability.is_none()
                && matches!(
                    ability.effect,
                    Effect::Draw { .. } | Effect::GainLife { .. }
                )
        }
        _ => false,
    })
}
