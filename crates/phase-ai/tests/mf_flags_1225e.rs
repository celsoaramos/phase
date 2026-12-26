//! MagicFinder "jogada ruim do robô" 506b1fc3, 25/12/2026
//! (`tactical_gate/mf_flags_1126b.rs`): Lazotep Plating cast in the robot's own turn with
//! nothing to protect against. In the recorded position the robot is seat 1;
//! `spells_cast_last_turn` is cleared, which saves of that build cannot carry over.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

fn casts(state: &GameState, player: PlayerId, spell: ObjectId) -> bool {
    let wanted = |action: &GameAction| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell);
    assert!(
        engine::ai_support::legal_actions(state).iter().any(wanted),
        "the cast is legal"
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

#[test]
fn flag_506b1fc3_lazotep_plating_waits_for_a_threat() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-506b1fc3-lazotep-plating.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(!casts(&state, P1, ObjectId(188)));
}

/// `amass` in hand with four Islands and a creature to protect, in its controller's end step.
fn plating(amass: u32) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    scenario.add_creature(P0, "Knight", 3, 3);
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Test Plating",
            true,
            &format!("Amass Zombies {amass}.\nYou and permanents you control gain hexproof until end of turn."),
        )
        .with_mana_cost(ManaCost::generic(2))
        .id();
    casts(scenario.build().state(), P0, spell)
}

#[test]
fn a_one_counter_army_does_not_justify_the_protection() {
    assert!(!plating(1));
}

#[test]
fn a_bigger_army_still_does() {
    assert!(plating(4));
}
