//! MagicFinder flags 53bbe788 and 41d56898 (29/12/2026), each on the recorded
//! position: `tactical_gate::mf_flags_1229d`.

use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);

fn position(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

/// Whether the robot still weighs casting or activating `id`.
fn considers(state: &GameState, id: ObjectId) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && match action {
                    GameAction::CastSpell { object_id, .. } => object_id == id,
                    GameAction::ActivateAbility { source_id, .. } => source_id == id,
                    _ => false,
                }
        })
}

fn set_life(state: &mut GameState, player: PlayerId, life: i32) {
    state
        .players
        .iter_mut()
        .find(|p| p.id == player)
        .expect("a player")
        .life = life;
}

#[test]
fn flag_53bbe788_a_sweep_does_not_kill_its_caster() {
    const NOVA: ObjectId = ObjectId(149);
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-53bbe788-cleansing-nova.json.gz"
    ));
    assert_eq!(state.objects[&NOVA].name, "Cleansing Nova");
    assert!(!considers(&state, NOVA));
    set_life(&mut state, ROBOT, 60);
    assert!(considers(&state, NOVA), "with the life to spare it sweeps");
}

#[test]
fn flag_41d56898_the_best_blocker_stays_up() {
    const FALCONER: ObjectId = ObjectId(146);
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-41d56898-abzan-falconer.json.gz"
    ));
    assert_eq!(state.objects[&FALCONER].name, "Abzan Falconer");
    assert!(!considers(&state, FALCONER));
    set_life(&mut state, ROBOT, 40);
    assert!(considers(&state, FALCONER), "out of danger it may outlast");
}
