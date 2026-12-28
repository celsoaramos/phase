//! `tactical_gate/mf_flags_1228c.rs` (MagicFinder flag 62112580, 28/12/2026): a 1/1 Voja
//! sent to fight an indestructible 7/7 when "up to one target creature" let it stay home.

use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::{choose_action, score_candidates};
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const VOJA: ObjectId = ObjectId(220);
const HELIOD: ObjectId = ObjectId(8);
const VERDURAN: ObjectId = ObjectId(92);

/// The marked position: Tolsimir's trigger choosing whom the new Voja token fights.
fn position() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-62112580-tolsimir-fight.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(matches!(
        state.waiting_for,
        WaitingFor::TriggerTargetSelection { .. }
    ));
    assert_eq!(state.objects[&VOJA].name, "Voja, Friend to Elves");
    assert_eq!(state.objects[&VOJA].toughness, Some(1));
    assert_eq!(state.objects[&HELIOD].name, "Heliod, Sun-Crowned");
    state
}

/// The creatures the robot still considers as opponents for Voja.
fn considered(state: &GameState) -> Vec<ObjectId> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter_map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some(id),
            _ => None,
        })
        .collect()
}

#[test]
fn flag_62112580_a_one_one_does_not_fight_what_it_cannot_hurt() {
    let state = position();
    assert!(considered(&state).is_empty(), "every fight only loses Voja");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut rng = <rand::rngs::SmallRng as rand::SeedableRng>::seed_from_u64(7);
    assert_eq!(
        choose_action(&state, ROBOT, &config, &mut rng),
        Some(GameAction::ChooseTarget { target: None }),
        "up to one: it chooses nobody"
    );
}

/// Reach guard: a creature Voja does kill stays on the list, and so does everything once
/// Voja survives the fight.
#[test]
fn a_fight_that_trades_or_is_survived_is_still_considered() {
    let mut state = position();
    state
        .objects
        .get_mut(&VERDURAN)
        .expect("Verduran Enchantress")
        .damage_marked = 3;
    assert_eq!(considered(&state), [VERDURAN], "a trade");

    let mut state = position();
    let voja = state.objects.get_mut(&VOJA).expect("Voja");
    voja.toughness = Some(9);
    assert!(!considered(&state).is_empty(), "Voja lives");
}
