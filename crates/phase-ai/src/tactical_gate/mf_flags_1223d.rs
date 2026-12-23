//! Sacrifice paid with a lasting creature while one that is gone at the end step anyway
//! was available (MagicFinder "jogada ruim do robô" 3ec9b8c0, 30/10/2026: Goblin
//! Bombardment ate Dalkovan Packbeasts instead of one of the three Mobilize Warriors it
//! had just made).
//!
//! Proof: both are legal payments of the same single sacrifice, and the token is
//! sacrificed at the beginning of the next end step (CR 603.7), so paying with it gives
//! up at most the damage it still deals this turn. Fails open when that damage is worth
//! something (an attacker of power 3 or more, or an attack that adds up to the
//! defender's life), when the lasting creature reads its own departure, and when both
//! are doomed.

use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;

use super::mf_flags_1116::reads_leaving;
use crate::combat_sim::doomed_at_end_step;
use crate::policies::context::PolicyContext;

/// The most damage a doomed attacker may still represent.
const SPARE_POWER: i32 = 2;

pub(super) fn reject_payment(ctx: &PolicyContext<'_>, cards: &[ObjectId]) -> bool {
    let WaitingFor::PayCost {
        player,
        kind: PayCostKind::Sacrifice,
        choices,
        count: 1,
        ..
    } = &ctx.decision.waiting_for
    else {
        return false;
    };
    let ([paid], true) = (cards, *player == ctx.ai_player) else {
        return false;
    };
    let state = ctx.state;
    let Some(lasting) = state.objects.get(paid) else {
        return false;
    };
    lasting.card_types.core_types.contains(&CoreType::Creature)
        && !doomed_at_end_step(state, *paid)
        && !lasting
            .trigger_definitions
            .iter_unchecked()
            .any(|entry| reads_leaving(&entry.definition.mode))
        && choices
            .iter()
            .any(|other| other != paid && is_spare(state, *other))
}

/// A token that leaves at the end step and whose remaining attack is not missed.
fn is_spare(state: &GameState, id: ObjectId) -> bool {
    let Some(token) = state.objects.get(&id).filter(|object| object.is_token) else {
        return false;
    };
    if !doomed_at_end_step(state, id) {
        return false;
    }
    let Some(combat) = state.combat.as_ref() else {
        return true;
    };
    let Some(attack) = combat.attackers.iter().find(|a| a.object_id == id) else {
        return true;
    };
    let power = |id: ObjectId| {
        state
            .objects
            .get(&id)
            .and_then(|object| object.power)
            .unwrap_or(0)
            .max(0)
    };
    let incoming: i32 = combat
        .attackers
        .iter()
        .filter(|a| a.defending_player == attack.defending_player)
        .map(|a| power(a.object_id))
        .sum();
    token.power.unwrap_or(0) <= SPARE_POWER
        && state.players[attack.defending_player.0 as usize].life > incoming
}
