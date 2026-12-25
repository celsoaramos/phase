//! MagicFinder flags of 24/12/2026, robot = seat 1.
//!
//! - 5e5c2c06: Tamiyo's Safekeeping in its own beginning of combat, nothing on the stack.
//! - ed23cf40: Heroic Intervention in answer to "create a 1/1 Pest".
//! - 7c07a296: Braids, Arisen Nightmare declined with eleven spare 1/1 tokens.
//!
//! And report 18b2ec4d: with Inspiring Statuary and a mana rock the robot cancelled every
//! cast (`ai_support/payment_continuation.rs`).

use engine::game::engine::apply_as_current;
use engine::game::scenario::{GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::{choose_action, score_candidates};
use rand::SeedableRng;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const SAFEKEEPING: ObjectId = ObjectId(107);
const INTERVENTION: ObjectId = ObjectId(132);

fn restore(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn safekeeping() -> GameState {
    restore(include_bytes!(
        "fixtures/scenarios/mf-flag-5e5c2c06-safekeeping.json.gz"
    ))
}

fn scored(state: &GameState) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .map(|(action, _)| action)
        .collect()
}

fn casts(state: &GameState, spell: ObjectId) -> bool {
    scored(state).iter().any(
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell),
    )
}

#[test]
fn protection_that_also_gains_life_waits_for_a_threat() {
    assert!(!casts(&safekeeping(), SAFEKEEPING));
}

#[test]
fn at_a_low_life_total_the_life_still_counts() {
    let mut state = safekeeping();
    state.players[1].life = 4;
    assert!(casts(&state, SAFEKEEPING));
}

#[test]
fn protection_does_not_answer_a_token_maker() {
    let state = restore(include_bytes!(
        "fixtures/scenarios/mf-flag-ed23cf40-heroic-pest.json.gz"
    ));
    assert_eq!(state.stack.len(), 1, "reach");
    assert!(!casts(&state, INTERVENTION));
}

#[test]
fn braids_takes_a_spare_token() {
    let mut state = restore(include_bytes!(
        "fixtures/scenarios/mf-flag-7c07a296-braids.json.gz"
    ));
    assert_eq!(
        scored(&state),
        [GameAction::DecideOptionalEffect { accept: true }]
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(1);
    for _ in 0..3 {
        if state.waiting_for.acting_player() != Some(ROBOT) {
            break;
        }
        let action = choose_action(&state, ROBOT, &config, &mut rng).expect("an answer");
        apply_as_current(&mut state, action).expect("legal");
    }
    let lost: Vec<_> = state
        .objects
        .values()
        .filter(|o| o.owner == ROBOT && !o.is_token && o.zone == Zone::Graveyard)
        .filter(|o| ["Braids, Arisen Nightmare", "Mycoloth"].contains(&o.name.as_str()))
        .collect();
    assert!(lost.is_empty(), "a token pays, not {lost:?}");
}

/// Plays P0's main phase and says whether the {1}{U}{R}{W} enchantment resolved.
fn casts_with_statuary(difficulty: AiDifficulty) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for color in [
        ManaColor::Blue,
        ManaColor::Blue,
        ManaColor::Blue,
        ManaColor::White,
    ] {
        scenario.add_basic_land(P0, color);
    }
    scenario.add_artifact_from_oracle(
        P0,
        "Talisman of Creativity",
        "{T}: Add {C}.\n{T}: Add {U} or {R}. This artifact deals 1 damage to you.",
    );
    scenario.add_artifact_from_oracle(
        P0,
        "Inspiring Statuary",
        "Nonartifact spells you cast have improvise.",
    );
    let spell = scenario
        .add_enchantment_to_hand_from_oracle(
            P0,
            "Whirlwind of Thought",
            "Whenever you cast a noncreature spell, draw a card.",
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Blue,
                ManaCostShard::Red,
                ManaCostShard::White,
            ],
            generic: 1,
        })
        .id();
    scenario.with_library_top(P0, &["Island"; 10]);
    let mut state = scenario.build().state().clone();
    let config = create_config(difficulty, Platform::Native);
    let mut rng = rand::rngs::SmallRng::seed_from_u64(1);
    let mut announced = false;
    for _ in 0..12 {
        if state.stack.iter().any(|entry| entry.source_id == spell)
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return true;
        }
        let action = choose_action(&state, P0, &config, &mut rng).expect("an action");
        announced |= matches!(action, GameAction::CastSpell { .. });
        if announced && action == GameAction::CancelCast {
            return false;
        }
        apply_as_current(&mut state, action).expect("legal");
    }
    false
}

#[test]
fn a_statuary_board_with_a_mana_rock_finishes_the_cast() {
    for difficulty in [AiDifficulty::Easy, AiDifficulty::VeryHard] {
        assert!(casts_with_statuary(difficulty), "{difficulty:?}");
    }
}
