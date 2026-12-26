//! MagicFinder "jogada ruim do robô" 30c9c9c0: Sheltered by Ghosts exiled a Map token while
//! Champion of the Parish 5/5 was a legal target.

use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

#[test]
fn flag_30c9c9c0_sheltered_by_ghosts_exiles_a_creature_not_a_map() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-30c9c9c0-sheltered-by-ghosts.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(matches!(
        state.waiting_for,
        WaitingFor::TriggerTargetSelection { .. }
    ));
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let scored = score_candidates(&state, PlayerId(1), &config);
    let (best, score) = scored
        .iter()
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .expect("a target is scored");
    assert!(score.is_finite(), "some target is worth taking");
    let GameAction::ChooseTarget {
        target: Some(TargetRef::Object(id)),
    } = best
    else {
        panic!("a target is chosen, got {best:?}");
    };
    assert_eq!(state.objects[id].name, "Champion of the Parish");
}
