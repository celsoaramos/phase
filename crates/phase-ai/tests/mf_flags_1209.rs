//! MagicFinder flag of 08/12/2026 (`tactical_gate/mf_flags_1209.rs`).
//!
//! - 2e46b33e: the robot (seat 1, Mono-Red Prowess) copied its own Wild Ride
//!   ("Target creature gets +3/+0 and gains haste until end of turn") and, at
//!   the copy's keep-or-retarget prompt, moved the copy from its Slickshot
//!   Show-Off onto the human's Kinscaer Sentry.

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

fn named_of(state: &GameState, name: &str, controller: PlayerId) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].name == name && state.objects[id].controller == controller)
        .collect()
}

fn chooses(actions: &[GameAction], id: ObjectId) -> bool {
    actions.iter().any(|a| {
        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(t)) } if *t == id)
    })
}

#[test]
#[ignore = "the position was saved mid-resolution before v0.145 recorded resolution \
            metadata on the stack entry; v0.145 refuses to restore it by rule, so the \
            flag must be recaptured from a new game before this test can run again"]
fn flag_2e46b33e_copied_wild_ride_stays_on_the_robots_side() {
    let state =
        inflate(&include_bytes!("fixtures/scenarios/mf-flag-2e46b33e-wild-ride-copy.json.gz")[..]);
    assert!(matches!(state.waiting_for, WaitingFor::CopyRetarget { .. }));
    let sentry = named_of(&state, "Kinscaer Sentry", PlayerId(0))[0];
    let veteran = named_of(&state, "Valiant Veteran", PlayerId(0))[0];
    let swiftspears = named_of(&state, "Monastery Swiftspear", ROBOT);
    let offered = engine_actions(&state);
    assert!(chooses(&offered, sentry) && chooses(&offered, veteran));
    let actions = scored(&state, ROBOT);
    assert!(
        !chooses(&actions, sentry) && !chooses(&actions, veteran),
        "a cópia do Wild Ride não vai para a criatura do jogador: {actions:?}"
    );
    assert!(
        swiftspears.iter().any(|id| chooses(&actions, *id))
            || actions.iter().any(|a| matches!(
                a,
                GameAction::KeepAllCopyTargets | GameAction::ChooseTarget { target: None }
            )),
        "manter o alvo ou outra criatura do robô segue possível: {actions:?}"
    );
}
