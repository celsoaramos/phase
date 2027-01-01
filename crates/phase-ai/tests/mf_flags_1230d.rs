//! MagicFinder flags of 30/12/2026, robot = seat 1, from the recorded positions.
//!
//! - 5f0b6b1a: Genesis Hydra cast with X = 0. It entered as a 0/0 and died.
//! - 70d52239: Inspiring Call with no creature on its side.
//! - 67713d22: Savage Summoning on turn 1, with no creature spell to follow.
//! - aaeb95cd: Bow of Nylea in its own upkeep at 1 life, tapped for the opponent's turn.
//! - 73498fe8: Phyrexian Arena paid by sacrificing Edgar Markov to Ashnod's Altar.
//! - 56cd2b8f: Chaos Warp on Orzhov Signet, with Drivnod and Bolas's Citadel legal.

use engine::game::engine::apply_as_current;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const PLAYER: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);

fn restore(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

macro_rules! position {
    ($name:literal) => {
        restore(include_bytes!(concat!(
            "fixtures/scenarios/mf-flag-",
            $name,
            ".json.gz"
        )))
    };
}

fn scored(state: &GameState) -> Vec<(GameAction, f64)> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .collect()
}

/// The robot keeps an action of the card called `name` (a cast or an activation).
fn plays(state: &GameState, name: &str) -> bool {
    scored(state).iter().any(|(action, _)| {
        let id = match action {
            GameAction::CastSpell { object_id, .. } => object_id,
            GameAction::ActivateAbility { source_id, .. } => source_id,
            _ => return false,
        };
        state.objects[id].name == name
    })
}

fn named(state: &GameState, name: &str) -> ObjectId {
    state
        .objects
        .values()
        .find(|o| o.name == name)
        .unwrap_or_else(|| panic!("{name} is in the position"))
        .id
}

fn float(state: &mut GameState, color: ManaType, amount: usize) {
    for _ in 0..amount {
        let _ = state.add_mana_to_pool(ROBOT, ManaUnit::new(color, ObjectId(0), false, vec![]));
    }
}

#[test]
fn genesis_hydra_waits_for_a_positive_x() {
    let mut state = position!("5f0b6b1a-genesis-hydra");
    assert!(!plays(&state, "Genesis Hydra"));
    float(&mut state, ManaType::Green, 3);
    assert!(
        plays(&state, "Genesis Hydra"),
        "with X = 3 it is a fine play"
    );
}

#[test]
fn inspiring_call_needs_a_creature_with_a_counter() {
    let mut state = position!("70d52239-inspiring-call");
    assert!(!plays(&state, "Inspiring Call"));
    // The opponent's Disowned Ancestor has a +1/+1 counter: on the robot's side it counts.
    let ancestor = named(&state, "Disowned Ancestor");
    let object = state.objects.get_mut(&ancestor).unwrap();
    object.controller = ROBOT;
    object.base_controller = Some(ROBOT);
    assert!(plays(&state, "Inspiring Call"));
}

#[test]
fn savage_summoning_needs_a_creature_spell_to_follow() {
    let mut state = position!("67713d22-savage-summoning");
    assert!(!plays(&state, "Savage Summoning"));
    float(&mut state, ManaType::Green, 3);
    assert!(plays(&state, "Savage Summoning"), "Chlorophant can follow");
}

#[test]
fn bow_of_nylea_is_kept_for_the_opponents_turn() {
    let mut state = position!("aaeb95cd-bow-of-nylea");
    assert!(!plays(&state, "Bow of Nylea"));
    state.active_player = PLAYER;
    state.phase = Phase::End;
    assert!(
        plays(&state, "Bow of Nylea"),
        "the opponent's turn is its window"
    );
}

#[test]
fn the_commander_does_not_pay_for_phyrexian_arena() {
    let mut state = position!("73498fe8-phyrexian-arena");
    assert_eq!(
        state.objects[&named(&state, "Edgar Markov")].zone,
        Zone::Battlefield
    );
    assert!(!plays(&state, "Phyrexian Arena"));
    float(&mut state, ManaType::Colorless, 1);
    assert!(
        plays(&state, "Phyrexian Arena"),
        "with real mana it is cast"
    );
}

#[test]
fn chaos_warp_leaves_the_mana_rock_alone() {
    let mut state = position!("56cd2b8f-chaos-warp");
    // Recorded in the robot's draw step, where the spell now waits for the main phase (there
    // it is a Dragon's mana). What is under test is the target, so the cast is the engine's.
    let warp = engine::ai_support::legal_actions(&state)
        .into_iter()
        .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if state.objects[object_id].name == "Chaos Warp"))
        .expect("the robot may cast it");
    apply_as_current(&mut state, warp).expect("legal");
    assert!(
        matches!(state.waiting_for, WaitingFor::TargetSelection { .. }),
        "{:?}",
        state.waiting_for
    );
    let mut targets: Vec<(String, f64)> = scored(&state)
        .into_iter()
        .filter_map(|(action, score)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some((state.objects[&id].name.clone(), score)),
            _ => None,
        })
        .collect();
    targets.sort_by(|a, b| b.1.total_cmp(&a.1));
    for rock in ["Orzhov Signet", "Orzhov Basilica", "Swamp", "Plains"] {
        assert!(
            targets.iter().all(|(name, _)| name != rock),
            "{rock}: {targets:?}"
        );
    }
    // Drivnod 8/3 and Eirdu 5/5 are the big bodies.
    assert!(
        [
            "Drivnod, Carnage Dominus",
            "Eirdu, Carrier of Dawn",
            "Bolas's Citadel"
        ]
        .contains(&targets[0].0.as_str()),
        "{targets:?}"
    );
}
