//! MagicFinder (28/12/2026): time `legal_actions_full` on a restored table state,
//! the call behind every snapshot the browser asks for (issue #650 of the app).
//!
//!   cargo run --profile tool -p phase-ai --example viewer_time -- <state.json> [reps] [print]
use engine::ai_support::legal_actions_full;
use phase_ai::saved_state::load_saved_game_state;
use std::time::Instant;
fn main() {
    let raw = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    let n: usize = std::env::args().nth(2).map_or(1, |v| v.parse().unwrap());
    let state = load_saved_game_state(&raw).unwrap();
    println!("T{} {:?} bf {}", state.turn_number, state.phase, state.battlefield.len());
    for _ in 0..n {
        let t = Instant::now();
        let full = legal_actions_full(&state);
        println!("legal_actions_full {:?} · {} ações", t.elapsed(), full.0.len());
    }
    if std::env::args().nth(3).is_some() {
        println!("{:#?}", legal_actions_full(&state).0);
    }
}
