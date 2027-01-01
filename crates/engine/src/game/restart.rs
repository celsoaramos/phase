//! CR 727: restarting the game (Karn Liberated).
//!
//! A restarting effect ends the game (`effects::restart_game`); the match
//! transition then builds the new game here: every card of the restarted game
//! goes back to its owner's deck (CR 727.2), the exempt cards stay in exile
//! (CR 727.5), the restarting effect's controller takes the first turn
//! (CR 727.1a), and the effect's remaining instructions wait for the moment
//! just before the first untap step (CR 727.4).

use crate::database::card_db::CardDatabase;
use crate::game::deck_loading::{DeckEntry, DeckPayload, PlayerDeckPayload};
use crate::game::game_object::GameObject;
use crate::types::card::CardFace;
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, PendingGameRestart, RestartContinuation, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::zones::Zone;

/// What the restarted game takes from the game it replaces, beyond its decks.
pub(crate) struct RestartCarry {
    /// CR 727.5: the faces of the exempt cards, with their owners and whether
    /// each is its deck's commander (CR 727.5a).
    exempt: Vec<ExemptCard>,
    /// CR 727.1: the players no longer in the restarted game; they are not
    /// in the new one either.
    departed: Vec<PlayerId>,
    continuation: Option<Box<crate::types::ability::ResolvedAbility>>,
}

struct ExemptCard {
    face: CardFace,
    owner: PlayerId,
    is_commander: bool,
}

/// CR 727.1: replace the ended game with the restarted one. Called by the match
/// transition in place of scoring the game.
pub(crate) fn restart_game(state: &mut GameState, restart: PendingGameRestart) {
    let db = state.card_db.as_ref().map(|handle| handle.arc().clone());
    let Some(db) = db else {
        // The new game's cards are built from their printed faces; a game
        // without a card database has none to build them from.
        tracing::error!("restart requested without a card database");
        return;
    };
    let exempt: Vec<ObjectId> = restart.exempt;
    let departed: Vec<PlayerId> = state
        .players
        .iter()
        .filter(|player| player.is_eliminated)
        .map(|player| player.id)
        .collect();
    let payload = restart_deck_payload(state, &db, &exempt, &departed);
    let exempt_cards = exempt
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter_map(|obj| {
            card_face_of(&db, obj).map(|face| ExemptCard {
                face,
                owner: obj.owner,
                is_commander: obj.is_commander,
            })
        })
        .collect();
    let seed = state
        .rng_seed
        .wrapping_add(u64::from(state.turn_number))
        .wrapping_add(state.next_object_id);
    let controller = restart.controller;
    let mut events: Vec<GameEvent> = Vec::new();
    let chooser = state.next_game_chooser.unwrap_or(controller);
    super::match_flow::rebuild_game(
        state,
        &payload,
        super::match_flow::GameRebuild {
            seed,
            chooser,
            // CR 727.1a: the restarting effect's controller starts the new game.
            starting_player: controller,
            restart: Some(RestartCarry {
                exempt: exempt_cards,
                departed,
                continuation: restart.continuation,
            }),
        },
        &mut events,
    );
}

/// CR 727.2 + CR 727.5: each player's new deck: every card of the restarted
/// game they own, wherever it is, except the exempt cards. Commanders begin in
/// the command zone; sideboards and the nontraditional decks are the registered
/// ones.
fn restart_deck_payload(
    state: &GameState,
    db: &CardDatabase,
    exempt: &[ObjectId],
    departed: &[PlayerId],
) -> DeckPayload {
    let seat = |player: PlayerId| -> PlayerDeckPayload {
        let mut deck = state
            .deck_pools
            .iter()
            .find(|pool| pool.player == player)
            .map(|pool| PlayerDeckPayload {
                sideboard: (*pool.current_sideboard).clone(),
                attraction_deck: (*pool.registered_attraction_deck).clone(),
                contraption_deck: (*pool.registered_contraption_deck).clone(),
                planar_deck: (*pool.registered_planar_deck).clone(),
                scheme_deck: (*pool.registered_scheme_deck).clone(),
                bracket_tier: pool.bracket_tier,
                estimated_bracket_tier: pool.estimated_bracket_tier,
                ..Default::default()
            })
            .unwrap_or_default();
        if departed.contains(&player) {
            return deck;
        }
        let mut cards: Vec<&GameObject> = state
            .objects
            .values()
            .filter(|obj| {
                obj.owner == player && !exempt.contains(&obj.id) && is_restarted_card(obj)
            })
            .collect();
        cards.sort_by_key(|obj| obj.id);
        for obj in cards {
            let Some(face) = card_face_of(db, obj) else {
                continue;
            };
            let entries = if obj.is_commander {
                &mut deck.commander
            } else {
                &mut deck.main_deck
            };
            add_card(entries, db, &face);
        }
        deck
    };
    let mut seats = state.players.iter().map(|player| seat(player.id));
    DeckPayload {
        player: seats.next().unwrap_or_default(),
        opponent: seats.next().unwrap_or_default(),
        ai_decks: seats.collect(),
        booster_pack_pool: state.booster_pack_pool.as_deref().cloned(),
        ..Default::default()
    }
}

/// CR 727.2: a card of the restarted game that goes back into its owner's
/// deck: a traditional Magic card (not a token, a copy or an emblem) in a game
/// zone. A command-zone card that is not a commander (a plane, a scheme, a
/// conspiracy) comes back with its own registered deck instead.
fn is_restarted_card(obj: &GameObject) -> bool {
    if !obj.is_represented_by_a_card() || obj.is_emblem || !obj.is_card_population_member() {
        return false;
    }
    match obj.zone {
        Zone::Command => obj.is_commander,
        Zone::Library
        | Zone::Hand
        | Zone::Battlefield
        | Zone::Graveyard
        | Zone::Stack
        | Zone::Exile => true,
    }
}

/// The card's front face as printed: the face a deck holds.
fn card_face_of(db: &CardDatabase, obj: &GameObject) -> Option<CardFace> {
    obj.printed_ref
        .as_ref()
        .or(obj.base_printed_ref.as_ref())
        .and_then(|printed| db.get_face_by_oracle_id(&printed.oracle_id))
        .or_else(|| db.get_face_by_name(&obj.base_name))
        .or_else(|| db.get_face_by_name(&obj.name))
        .cloned()
}

fn add_card(entries: &mut Vec<DeckEntry>, db: &CardDatabase, face: &CardFace) {
    match entries
        .iter_mut()
        .find(|entry| entry.card.name == face.name)
    {
        Some(entry) => entry.count += 1,
        None => entries.push(DeckEntry::from_resolved_face(db, face, 1)),
    }
}

/// CR 727.1 + CR 727.4 + CR 727.5: set up what the restarted game takes from
/// the old one once its decks are loaded and before its pregame procedure: the
/// departed players stay out, the exempt cards begin in exile, and the
/// remaining instructions wait for the first untap step.
pub(super) fn prepare_restarted_game(next: &mut GameState, _old: &GameState, carry: RestartCarry) {
    for player in next.players.iter_mut() {
        if carry.departed.contains(&player.id) {
            player.is_eliminated = true;
        }
    }
    next.seat_order
        .retain(|player| !carry.departed.contains(player));
    let mut events = Vec::new();
    let mut exempt = Vec::with_capacity(carry.exempt.len());
    for card in &carry.exempt {
        let id = super::deck_loading::create_object_from_card_face(next, &card.face, card.owner);
        super::zones::move_to_zone(next, id, Zone::Exile, &mut events);
        if let Some(obj) = next.objects.get_mut(&id) {
            // CR 727.5a: an exempt commander is still its deck's commander.
            obj.is_commander = card.is_commander;
        }
        exempt.push(id);
    }
    next.restart_continuation = carry.continuation.map(|ability| {
        Box::new(RestartContinuation {
            ability: *ability,
            exempt,
        })
    });
}

/// CR 727.4: follow the restarting effect's remaining instructions, just before
/// the first turn's untap step, once the pregame procedure is over. "Those
/// cards" names the exempt cards. No player has priority; abilities that
/// trigger wait for the next time a player would receive priority.
pub(super) fn follow_restart_continuation(state: &mut GameState, events: &mut Vec<GameEvent>) {
    let Some(continuation) = state.restart_continuation.take() else {
        return;
    };
    let RestartContinuation { ability, exempt } = *continuation;
    super::effects::publish_tracked_set(state, exempt);
    state.waiting_for = WaitingFor::Priority {
        player: ability.controller,
    };
    let _ = super::effects::resolve_ability_chain(state, &ability, events, 0);
}
