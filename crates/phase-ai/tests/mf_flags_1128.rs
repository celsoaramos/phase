//! MagicFinder flag of 28/11/2026 (`tactical_gate/mf_flags_1128.rs`).
//!
//! - aff87b62: Hobgoblin Bandit Lord ("{R}, {T}: ~ deals damage equal to the
//!   number of Goblins that entered the battlefield under your control this turn
//!   to any target") dealt 1 damage to the player's Vigor (275/275) with the
//!   player at 37 life as a legal target. Robot = seat 1 (Krenko challenger).

use engine::game::engine::apply_as_current_for_simulation;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const PLAYER: PlayerId = PlayerId(0);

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

fn load() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-aff87b62-hobgoblin-bandit-lord.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn named(state: &GameState, name: &str) -> ObjectId {
    state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == name)
        .expect("permanent on the battlefield")
}

fn targets_object(action: &GameAction, wanted: ObjectId) -> bool {
    match action {
        GameAction::ChooseTarget {
            target: Some(TargetRef::Object(id)),
        } => *id == wanted,
        GameAction::SelectTargets { targets } => targets
            .iter()
            .any(|t| matches!(t, TargetRef::Object(id) if *id == wanted)),
        _ => false,
    }
}

fn targets_player(action: &GameAction, wanted: PlayerId) -> bool {
    match action {
        GameAction::ChooseTarget {
            target: Some(TargetRef::Player(p)),
        } => *p == wanted,
        GameAction::SelectTargets { targets } => targets
            .iter()
            .any(|t| matches!(t, TargetRef::Player(p) if *p == wanted)),
        _ => false,
    }
}

#[test]
fn flag_aff87b62_nonlethal_burn_goes_to_the_face() {
    let mut state = load();
    let lord = named(&state, "Hobgoblin Bandit Lord");
    let vigor = named(&state, "Vigor");
    let activate = engine_actions(&state)
        .into_iter()
        .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == lord))
        .expect("o motor oferece a habilidade do Lord");
    apply_as_current_for_simulation(&mut state, activate).expect("a ativação é legal");
    assert!(
        matches!(state.waiting_for, WaitingFor::TargetSelection { .. }),
        "a habilidade pede o alvo: {:?}",
        state.waiting_for
    );
    let legal = engine_actions(&state);
    assert!(
        legal.iter().any(|a| targets_object(a, vigor)),
        "o motor oferece a Vigor como alvo"
    );
    assert!(
        legal.iter().any(|a| targets_player(a, PLAYER)),
        "o motor oferece o jogador como alvo"
    );
    let actions = scored(&state, ROBOT);
    assert!(
        !actions.iter().any(|a| targets_object(a, vigor)),
        "1 de dano numa 275/275 não muda nada: {actions:?}"
    );
    assert!(
        actions.iter().any(|a| targets_player(a, PLAYER)),
        "o dano vai no jogador"
    );
}
