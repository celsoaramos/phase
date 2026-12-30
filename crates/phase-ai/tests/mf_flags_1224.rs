//! `tactical_gate/mf_flags_1224.rs` (MagicFinder flag 17c4189b, 23/12/2026). Fling with a
//! 2/3 Kraum as the only creature, against 44 life and no toughness below 3. And flag
//! 51ba56e5 (06/12/2026): a second Monstrous Rage over the first one.

use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const FLING: ObjectId = ObjectId(104);
const KRAUM: ObjectId = ObjectId(108);
const DARETTI: ObjectId = ObjectId(64);

const RAGE: ObjectId = ObjectId(121);

fn restore(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

/// The flagged position, at the robot's beginning of combat.
fn flagged() -> GameState {
    restore(include_bytes!(
        "fixtures/scenarios/mf-flag-17c4189b-fling.json.gz"
    ))
}

/// Blocks declared, the robot's first Rage on the stack and a second one in hand.
fn over_the_first_rage() -> GameState {
    restore(include_bytes!(
        "fixtures/scenarios/mf-flag-51ba56e5-second-rage.json.gz"
    ))
}

fn may_fling(state: &GameState) -> bool {
    may_cast(state, FLING)
}

fn may_cast(state: &GameState, spell: ObjectId) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let scored = score_candidates(state, ROBOT, &config);
    assert!(!scored.is_empty(), "passing is always there");
    scored.iter().any(
        |(action, _)| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell),
    )
}

#[test]
fn a_fling_that_kills_nothing_is_not_cast() {
    let state = flagged();
    assert_eq!(state.objects[&KRAUM].power, Some(2));
    assert!(!may_fling(&state));
}

#[test]
fn a_fling_that_finishes_a_damaged_creature_stays_open() {
    let mut state = flagged();
    state.objects.get_mut(&DARETTI).unwrap().damage_marked = 1;
    assert!(may_fling(&state));
}

#[test]
fn a_fling_at_a_low_life_total_stays_open() {
    let mut state = flagged();
    state.players[0].life = 2;
    assert!(may_fling(&state));
}

#[test]
fn a_second_pump_waits_for_the_first() {
    assert!(!may_cast(&over_the_first_rage(), RAGE));
}

#[test]
fn a_pump_with_an_empty_stack_stays_open() {
    let mut state = over_the_first_rage();
    state.stack.clear();
    assert!(may_cast(&state, RAGE));
}
