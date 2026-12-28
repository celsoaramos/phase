//! MagicFinder (28/12/2026): time `legal_actions_full` on a restored table state,
//! the call behind every snapshot the browser asks for (issue #650 of the app).
//!
//!   cargo run --profile tool -p phase-ai --example viewer_time -- <state.json> [reps] [print]
use engine::ai_support::{legal_actions_full, stuck_decision_diagnostic};
use engine::game::interaction::derive_viewer_interaction_with_actions;
use engine::game::visibility::filter_state_for_viewer;
use phase_ai::saved_state::load_saved_game_state;
use std::time::Instant;
fn main() {
    let raw = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let n: usize = std::env::args().nth(2).map_or(1, |v| v.parse().unwrap());
    let state = load_saved_game_state(&raw).unwrap();
    println!(
        "T{} {:?} bf {}",
        state.turn_number,
        state.phase,
        state.battlefield.len()
    );
    for _ in 0..n {
        let t = Instant::now();
        let full = legal_actions_full(&state);
        println!(
            "legal_actions_full {:?} · {} ações",
            t.elapsed(),
            full.0.len()
        );
        for player in &state.players {
            let filtered = filter_state_for_viewer(&state, player.id);
            let t = Instant::now();
            let interaction =
                derive_viewer_interaction_with_actions(&state, &filtered, player.id, Some(&full.0));
            let elapsed = t.elapsed();
            let digest = serde_json::to_string(&interaction).unwrap();
            println!(
                "  derive_viewer_interaction {:?} {elapsed:?} · {} bytes",
                player.id,
                digest.len()
            );
            if std::env::args().nth(3).is_some() {
                println!("{digest}");
            }
        }
        let t = Instant::now();
        std::hint::black_box(stuck_decision_diagnostic(&state));
        println!("  stuck_decision_diagnostic {:?}", t.elapsed());
    }
    if std::env::args().nth(3).is_some() {
        println!("{:#?}", legal_actions_full(&state).0);
    }
}
