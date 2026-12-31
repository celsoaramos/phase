//! MagicFinder flags of 30/12/2026 (evening), robot = seat 1, from the recorded positions.

use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const PLAYER: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);

fn restore(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

macro_rules! position {
    ($name:literal) => {
        restore(include_bytes!(concat!(
            "fixtures/scenarios/mf-flag-",
            $name,
            ".json.gz"
        )))
    };
}

fn scored(state: &GameState) -> Vec<(GameAction, f64)> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .collect()
}

/// The robot keeps an action of the card called `name` (a cast or an activation).
fn plays(state: &GameState, name: &str) -> bool {
    scored(state).iter().any(|(action, _)| {
        let id = match action {
            GameAction::CastSpell { object_id, .. } => object_id,
            GameAction::ActivateAbility { source_id, .. } => source_id,
            _ => return false,
        };
        state.objects[id].name == name
    })
}

fn named(state: &GameState, controller: PlayerId, name: &str) -> ObjectId {
    state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == name && state.objects[id].controller == controller)
        .unwrap_or_else(|| panic!("{name} is on the battlefield"))
}

/// f37a2fec: Waterbender Ascension with every creature of the opponent tapped.
#[test]
fn unblockable_needs_a_possible_blocker() {
    let mut state = position!("f37a2fec-waterbender-ascension");
    assert!(!plays(&state, "Waterbender Ascension"));
    let blocker = named(&state, PLAYER, "Satya, Aetherflux Genius");
    state.objects.get_mut(&blocker).unwrap().tapped = false;
    assert!(plays(&state, "Waterbender Ascension"));
}
