//! MagicFinder flag of 19/12/2026 (`tactical_gate/mf_flags_1126c.rs`).
//!
//! - 126909be: the robot (seat 1) stationed Hearthhull, the Worldseed with 14
//!   charge counters (last threshold STATION 8+). The Station gate failed open
//!   because the robot also controlled Summon: Titan, a Saga whose chapter
//!   triggers are "CounterAdded" filtered to LORE counters. The position is the
//!   one recorded by the table with the wait set back to the robot's priority
//!   (the flagged decision was the creature to tap, taken after announcing).

use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const P1: PlayerId = PlayerId(1);

fn position() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-126909be-station.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn object_named(state: &GameState, name: &str) -> ObjectId {
    state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == name)
        .unwrap_or_else(|| panic!("{name} on the battlefield"))
}

fn stations(actions: impl IntoIterator<Item = GameAction>) -> Vec<ObjectId> {
    actions
        .into_iter()
        .filter_map(|a| match a {
            GameAction::ActivateStation { spacecraft_id, .. } => Some(spacecraft_id),
            _ => None,
        })
        .collect()
}

fn engine_stations(state: &GameState) -> Vec<ObjectId> {
    stations(
        engine::ai_support::build_decision_context(state)
            .candidates
            .iter()
            .map(|c| c.action.clone()),
    )
}

fn scored_stations(state: &GameState) -> Vec<ObjectId> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    stations(
        score_candidates(state, P1, &config)
            .into_iter()
            .map(|(action, _)| action),
    )
}

#[test]
fn flag_126909be_saga_lore_trigger_does_not_keep_station_open() {
    let state = position();
    let hearthhull = object_named(&state, "Hearthhull, the Worldseed");
    object_named(&state, "Summon: Titan");
    assert!(
        engine_stations(&state).contains(&hearthhull),
        "o motor oferece o Station da Hearthhull"
    );
    assert!(
        !scored_stations(&state).contains(&hearthhull),
        "14 marcadores e STATION 8+: o capítulo da saga só lê marcador de saga"
    );
}

#[test]
fn hearthhull_below_station_eight_stays_open() {
    let mut state = position();
    let hearthhull = object_named(&state, "Hearthhull, the Worldseed");
    state
        .objects
        .get_mut(&hearthhull)
        .unwrap()
        .counters
        .insert(CounterType::Generic("charge".to_string()), 5);
    assert!(
        scored_stations(&state).contains(&hearthhull),
        "com 5 marcadores o limiar 8+ ainda não foi atingido"
    );
}
