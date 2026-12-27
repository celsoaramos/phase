//! A creature spell that a static effect on the battlefield kills as it enters (MagicFinder
//! report 534c555f, 26/12/2026).
//!
//! The robot cast Giada, Font of Hope (2/2) from the command zone with the opponent's Elesh
//! Norn, Grand Cenobite on the battlefield ("Creatures your opponents control get -2/-2").
//! Giada entered as a 0/0, was put into the graveyard (CR 704.5f) and went back to the
//! command zone, costing {2} more the next time.
//!
//! The toughness is read from the engine: the creature is put on a copy of the board and the
//! layers are evaluated. Everything that could save the creature, or make its entering or
//! dying worth something, fails open.

use engine::game::functioning_abilities::{
    battlefield_active_statics, battlefield_active_triggers,
};
use engine::game::layers::{evaluate_layers, mark_layers_full};
use engine::types::ability::{ContinuousModification, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::player::PlayerId;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

pub(super) fn assess_creature_dead_on_arrival(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    // Something on the stack may remove the static before the creature enters.
    if !ctx.at_root()
        || !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !state.stack.is_empty()
        || !board_shrinks_toughness(state)
    {
        return None;
    }
    let object = state.objects.get(object_id)?;
    if object.owner != ctx.ai_player
        || !matches!(object.zone, Zone::Hand | Zone::Command)
        || !object.card_types.core_types.contains(&CoreType::Creature)
        || object.toughness.is_none()
        || object.modal.is_some()
        || object.back_face.is_some()
        || matches!(&object.mana_cost, ManaCost::Cost { shards, .. }
            if shards.iter().any(|s| matches!(s, ManaCostShard::X)))
        || !object.keywords.iter().all(keyword_is_inert)
    {
        return None;
    }
    // Its own text: a replacement of its own entry (counters, copy), an enters or dies trigger,
    // a static that also touches other permanents in the same state-based check, or an ability
    // that works from the graveyard.
    let own_text_matters = object
        .replacement_definitions
        .iter_unchecked()
        .any(|r| matches!(r.valid_card, None | Some(TargetFilter::SelfRef)))
        || object
            .trigger_definitions
            .iter_unchecked()
            .any(|entry| sees_the_creature_come_and_go(&entry.definition().mode))
        || object
            .static_definitions
            .iter_unchecked()
            .any(|s| !matches!(s.affected, Some(TargetFilter::SelfRef)))
        || object
            .abilities
            .iter()
            .any(|a| a.activation_zone == Some(Zone::Graveyard));
    if own_text_matters || board_pays_for_it(state, ctx.ai_player) {
        return None;
    }
    if toughness_on_the_battlefield(state, *object_id)? > 0 {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1226d reject {:?}: enters with toughness 0 or less",
            object.name
        );
    }
    Some(GateDecision::Reject)
}

/// Cheap filter before the board copy: some static on the battlefield can lower a toughness.
fn board_shrinks_toughness(state: &GameState) -> bool {
    battlefield_active_statics(state).any(|(_, definition)| {
        definition.modifications.iter().any(|m| match m {
            ContinuousModification::AddToughness { value } => *value < 0,
            ContinuousModification::AddDynamicToughness { .. }
            | ContinuousModification::SetToughness { .. }
            | ContinuousModification::SetToughnessDynamic { .. }
            | ContinuousModification::SwitchPowerToughness => true,
            _ => false,
        })
    })
}

/// The robot controls something that rewards the cast, the entry or the death, or that changes
/// how the creature enters (an additional +1/+1 counter).
pub(super) fn board_pays_for_it(state: &GameState, player: PlayerId) -> bool {
    super::mf_flags_1124::controls_cast_trigger(state, player)
        || battlefield_active_triggers(state).any(|(source, active)| {
            // "When ~ enters" on another permanent is already over.
            source.controller == player
                && !matches!(active.definition.valid_card, Some(TargetFilter::SelfRef))
                && sees_the_creature_come_and_go(&active.definition.mode)
        })
        || state.battlefield.iter().any(|id| {
            state.objects.get(id).is_some_and(|o| {
                o.controller == player
                    && o.replacement_definitions
                        .iter_unchecked()
                        .any(|r| !matches!(r.valid_card, Some(TargetFilter::SelfRef)))
            })
        })
}

fn sees_the_creature_come_and_go(mode: &TriggerMode) -> bool {
    matches!(
        mode,
        TriggerMode::ChangesZone
            | TriggerMode::ChangesZoneAll
            | TriggerMode::LeavesBattlefield
            | TriggerMode::SpellCast
            | TriggerMode::SpellCastOrCopy
            | TriggerMode::SpellAbilityCast
            | TriggerMode::PlayCard
            | TriggerMode::ManaExpend
            | TriggerMode::Evolve
            | TriggerMode::Evolved
            | TriggerMode::Championed
            | TriggerMode::Exploited
    )
}

/// CR 613: the toughness the creature would have on the board as it is now.
fn toughness_on_the_battlefield(state: &GameState, id: ObjectId) -> Option<i32> {
    // A throwaway copy: plain zone membership is enough for the layers to read it. The engine's
    // zone primitives are private to it outside test builds.
    let mut board = state.clone();
    let owner = board.objects.get(&id)?.owner;
    board
        .players
        .iter_mut()
        .find(|p| p.id == owner)?
        .hand
        .retain(|card| *card != id);
    board.command_zone.retain(|card| *card != id);
    board.battlefield.push_back(id);
    board.objects.get_mut(&id)?.zone = Zone::Battlefield;
    mark_layers_full(&mut board);
    evaluate_layers(&mut board);
    let entered = board.objects.get(&id)?;
    (entered.zone == Zone::Battlefield)
        .then_some(entered.toughness)
        .flatten()
}

/// Keywords that cannot matter to a creature that dies before anyone has priority.
fn keyword_is_inert(keyword: &Keyword) -> bool {
    super::mf_flags_1129::keyword_is_inert_at_zero_toughness(keyword)
        || matches!(
            keyword,
            Keyword::Flash | Keyword::Ward(_) | Keyword::Prowess | Keyword::Protection(_)
        )
}
