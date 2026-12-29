//! `tactical_gate/mf_flags_1229b.rs` (MagicFinder flags a6503fed and e7c81014, 29/12/2026):
//! Dispatch without metalcraft on a summoning-sick creature, and Drown in the Loch on a
//! tapped token in the robot's own turn. Each marked position, plus the boards where the
//! same card has work to do.

use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::{choose_action, score_candidates};
use std::io::Read;

const HUMAN: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);
const DISPATCH: ObjectId = ObjectId(161);
const TCHALLA: ObjectId = ObjectId(199);
const DROWN: ObjectId = ObjectId(198);
const APE: ObjectId = ObjectId(202);

fn position(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert_eq!(state.phase, Phase::PreCombatMain);
    assert_eq!(state.priority_player, ROBOT);
    state
}

fn dispatch() -> GameState {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-a6503fed-dispatch.json.gz"
    ));
    assert_eq!(state.objects[&DISPATCH].name, "Dispatch");
    assert_eq!(state.active_player, HUMAN);
    assert!(state.objects[&TCHALLA].summoning_sick);
    state
}

fn drown() -> GameState {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-e7c81014-drown-in-the-loch.json.gz"
    ));
    assert_eq!(state.objects[&DROWN].name, "Drown in the Loch");
    assert_eq!(state.active_player, ROBOT);
    assert!(state.objects[&APE].tapped && state.objects[&APE].is_token);
    state
}

/// Whether the cast survives the gate, whatever its score.
fn considers_casting(state: &GameState, spell: ObjectId) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == spell)
        })
}

fn never_casts(state: &GameState, spell: ObjectId) -> bool {
    [AiDifficulty::Easy, AiDifficulty::VeryHard]
        .into_iter()
        .all(|difficulty| {
            let config = create_config(difficulty, Platform::Native);
            let mut rng = <rand::rngs::SmallRng as rand::SeedableRng>::seed_from_u64(7);
            !matches!(
                choose_action(state, ROBOT, &config, &mut rng),
                Some(GameAction::CastSpell { object_id, .. }) if object_id == spell
            )
        })
}

#[test]
fn flag_a6503fed_no_dispatch_on_a_creature_that_cannot_act() {
    let state = dispatch();
    assert!(!considers_casting(&state, DISPATCH));
    assert!(never_casts(&state, DISPATCH));
}

/// Reach guard: a creature that can attack is worth tapping, and with metalcraft the same
/// card exiles even the one that just came in.
#[test]
fn a_dispatch_with_work_to_do_is_still_considered() {
    let mut state = dispatch();
    let tchalla = state.objects.get_mut(&TCHALLA).expect("the commander");
    tchalla.summoning_sick = false;
    assert!(considers_casting(&state, DISPATCH), "an attacker to stop");

    let mut state = dispatch();
    let robot_permanents: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].controller == ROBOT)
        .collect();
    assert!(robot_permanents.len() >= 3);
    for id in robot_permanents {
        let object = state.objects.get_mut(&id).expect("a permanent");
        for types in [&mut object.card_types, &mut object.base_card_types] {
            if !types.core_types.contains(&CoreType::Artifact) {
                types.core_types.push(CoreType::Artifact);
            }
        }
    }
    assert!(considers_casting(&state, DISPATCH), "metalcraft exiles it");
}

#[test]
fn flag_e7c81014_no_drown_on_a_tapped_token_in_its_own_turn() {
    let state = drown();
    assert!(!considers_casting(&state, DROWN));
    assert!(never_casts(&state, DROWN));
}

/// Reach guard: the untapped token can block the robot's attack, and on the opponent's
/// turn the answer is there to be used.
#[test]
fn a_drown_with_a_reason_now_is_still_considered() {
    let mut state = drown();
    state.objects.get_mut(&APE).expect("the token").tapped = false;
    assert!(considers_casting(&state, DROWN), "a blocker to remove");

    let mut state = drown();
    state.active_player = HUMAN;
    assert!(considers_casting(&state, DROWN), "the opponent's turn");
}
