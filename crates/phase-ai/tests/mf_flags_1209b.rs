//! MagicFinder flag of 09/12/2026 (`tactical_gate/mf_flags_1209b.rs`).
//!
//! - d20f82f0: in its own declare blockers step the robot (seat 1, Mono-Green
//!   Landfall) exiled Sapling Nursery ("{1}{G}, Exile this enchantment: Treefolk
//!   and Forests you control gain indestructible until end of turn.") only to
//!   keep an animated 2/2 Forest, blocked by a 4/4 Luminarch Aspirant, alive.

use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn engine_actions(state: &GameState) -> Vec<GameAction> {
    engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect()
}

fn inflate(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn activates(actions: &[GameAction], source: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

#[test]
fn flag_d20f82f0_sapling_nursery_is_not_exiled_to_save_a_2_2_forest() {
    let state =
        inflate(&include_bytes!("fixtures/scenarios/mf-flag-d20f82f0-sapling-nursery.json.gz")[..]);
    assert!(matches!(state.waiting_for, WaitingFor::Priority { .. }));
    let nursery = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == "Sapling Nursery")
        .expect("Sapling Nursery on the battlefield");
    assert!(
        activates(&engine_actions(&state), nursery),
        "o motor oferece a habilidade da Sapling Nursery"
    );
    let actions = scored(&state, ROBOT);
    assert!(
        !activates(&actions, nursery),
        "a Sapling Nursery não é exilada para salvar um Forest 2/2: {actions:?}"
    );
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, GameAction::PassPriority)),
        "passar segue possível: {actions:?}"
    );
}
