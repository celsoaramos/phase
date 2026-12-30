//! MagicFinder flags ce484387 and 66fdb20f (29/12/2026), each on the recorded
//! position: `tactical_gate::mf_flags_1230`.

use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const HUMAN: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);

fn position(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

/// Whether the robot still weighs activating `id`.
fn considers(state: &GameState, id: ObjectId) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::ActivateAbility { source_id, .. } if source_id == id)
        })
}

#[test]
fn flag_ce484387_hex_parasite_needs_a_counter_and_mana() {
    const PARASITE: ObjectId = ObjectId(69);
    const KRAKEN: ObjectId = ObjectId(207);
    const TOM: ObjectId = ObjectId(199);
    const SANCTUM: ObjectId = ObjectId(173);
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-ce484387-hex-parasite.json.gz"
    ));
    assert_eq!(state.objects[&PARASITE].name, "Hex Parasite");
    assert_eq!(state.objects[&KRAKEN].controller, HUMAN);
    assert!(!considers(&state, PARASITE));

    let grow = |state: &mut GameState, id: ObjectId| {
        let object = state.objects.get_mut(&id).unwrap();
        object.counters.insert(CounterType::Plus1Plus1, 3);
    };
    // A counter to remove and a single land: the life pays {B/P} and the land pays X = 1.
    grow(&mut state, TOM);
    let untap = |state: &mut GameState, tapped: bool| {
        state.objects.get_mut(&SANCTUM).unwrap().tapped = tapped;
    };
    untap(&mut state, false);
    assert!(considers(&state, PARASITE), "with X = 1 it shrinks Tom");
    // The same counter with no mana: X = 0 again.
    untap(&mut state, true);
    state.players[1].mana_pool = Default::default();
    assert!(!considers(&state, PARASITE));
}

#[test]
fn flag_66fdb20f_the_last_creature_is_not_a_ping() {
    const BOMBARDMENT: ObjectId = ObjectId(183);
    const KRENKO: ObjectId = ObjectId(173);
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-66fdb20f-goblin-bombardment.json.gz"
    ));
    assert_eq!(state.objects[&BOMBARDMENT].name, "Goblin Bombardment");
    assert_eq!(state.objects[&KRENKO].controller, ROBOT);
    assert!(!considers(&state, BOMBARDMENT));
    state.objects.get_mut(&KRENKO).unwrap().is_token = true;
    assert!(considers(&state, BOMBARDMENT), "a token may still be spent");
    state.objects.get_mut(&KRENKO).unwrap().is_token = false;
    state.players[0].life = 1;
    assert!(considers(&state, BOMBARDMENT), "the ping that wins stays");
}
