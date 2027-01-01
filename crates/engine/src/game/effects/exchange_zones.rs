//! CR 701.12f: Resolver for `Effect::ExchangeZones` — "Exchange your graveyard and
//! library" (Morality Shift), "Exchange your hand and graveyard" (Harness
//! Infinity). Every card of each zone is put into the other as one event, so a card
//! that arrives is never sent back, and a zone that is empty is exchanged all the
//! same.

use crate::game::zone_pipeline::{self, SimultaneousMoveResult, ZoneMoveRequest};
use crate::types::ability::{Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::zones::Zone;

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::ExchangeZones { first, second } = &ability.effect else {
        return Err(EffectError::MissingParam("ExchangeZones".to_string()));
    };
    let (first, second) = (*first, *second);
    let player = ability.controller;
    let requests: Vec<ZoneMoveRequest> = [(first, second), (second, first)]
        .into_iter()
        .flat_map(|(from, to)| {
            cards_in(state, player, from)
                .into_iter()
                .map(move |card| ZoneMoveRequest::effect(card, to, ability.source_id))
        })
        .collect();
    // CR 616.1: a replacement effect on one of the cards may ask a choice; the
    // pipeline finishes the batch once it is answered.
    if matches!(
        zone_pipeline::move_objects_simultaneously(state, requests, events),
        SimultaneousMoveResult::NeedsChoice(_)
    ) {
        return Ok(());
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::ExchangeZones,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// CR 701.12d: only cards the exchanging player owns take part; those are the ones
/// their own hand, library and graveyard hold (CR 400.3).
fn cards_in(state: &GameState, player: PlayerId, zone: Zone) -> Vec<ObjectId> {
    let Some(player) = state.players.iter().find(|entry| entry.id == player) else {
        return Vec::new();
    };
    match zone {
        Zone::Hand => player.hand.iter().copied().collect(),
        Zone::Library => player.library.iter().copied().collect(),
        Zone::Graveyard => player.graveyard.iter().copied().collect(),
        _ => Vec::new(),
    }
}
