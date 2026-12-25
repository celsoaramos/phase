//! MagicFinder flag c1b7648a (24/12/2026): the robot swept a board that had lethal on the
//! attack (Vanquish the Horde, 28 attackers against 6 blockers and 30 life).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

/// The marked position, rewound to before Vanquish the Horde (object 172) was cast.
fn before_vanquish() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-c1b7648a-vanquish.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn casts_vanquish(state: &GameState) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, P1, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == ObjectId(172))
        })
}

#[test]
fn the_robot_does_not_cast_vanquish_the_horde_over_its_winning_attack() {
    let mut state = before_vanquish();
    assert!(!casts_vanquish(&state));
    state.players[0].life = 200;
    assert!(casts_vanquish(&state), "reach: the sweep is castable");
}

struct Board {
    phase: Phase,
    opponent_life: i32,
    text: &'static str,
    propaganda: bool,
}

const WINNING: Board = Board {
    phase: Phase::PreCombatMain,
    opponent_life: 8,
    text: "Destroy all creatures.",
    propaganda: false,
};

/// Six 2/2 attackers against two 6/6 blockers: 8 damage gets through the best blocks.
fn casts_the_sweep(board: Board) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(board.phase);
    scenario.with_life(P1, board.opponent_life);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::White);
    }
    for _ in 0..6 {
        scenario.add_creature(P0, "Monk", 2, 2);
    }
    for _ in 0..2 {
        scenario.add_creature(P1, "Construct", 6, 6);
    }
    if board.propaganda {
        scenario.add_enchantment_from_oracle(
            P1,
            "Propaganda",
            "Creatures can't attack you unless their controller pays {2} for each creature they control that's attacking you.",
        );
    }
    let sweep = scenario
        .add_spell_to_hand_from_oracle(P0, "Sweep", false, board.text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 3,
        })
        .id();
    let state = scenario.build().state().clone();
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(&state, P0, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == sweep)
        })
}

#[test]
fn a_sweep_waits_when_the_attack_already_wins() {
    assert!(!casts_the_sweep(WINNING));
}

#[test]
fn the_sweep_stays_available_when_the_attack_does_not_win() {
    assert!(casts_the_sweep(Board {
        opponent_life: 9,
        ..WINNING
    }));
    assert!(casts_the_sweep(Board {
        phase: Phase::PostCombatMain,
        ..WINNING
    }));
    assert!(casts_the_sweep(Board {
        propaganda: true,
        ..WINNING
    }));
}

#[test]
fn a_one_sided_sweep_is_not_held() {
    assert!(casts_the_sweep(Board {
        text: "Destroy all creatures you don't control.",
        ..WINNING
    }));
}

/// Flags 5377375d and 3aaea67a: whether the robot may cast `text`, holding one more card,
/// with `creatures` ("name", mana value) on its side.
fn casts(phase: Phase, text: &str, creatures: &[(&str, u32)]) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Black);
    }
    for (name, mana_value) in creatures {
        scenario
            .add_creature(P0, name, 3, 3)
            .with_mana_cost(ManaCost::generic(*mana_value));
    }
    scenario.add_creature(P1, "Bear", 2, 2);
    scenario.add_card_to_hand(P0, "Spare");
    scenario.with_library_top(P0, &["Swamp"; 5]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dispute", true, text)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let state = scenario.build().state().clone();
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(&state, P0, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == spell)
        })
}

const DEADLY_DISPUTE: &str = "As an additional cost to cast this spell, sacrifice an artifact or creature.\nDraw two cards and create a Treasure token.";
const ACADEMIC_DISPUTE: &str =
    "Target creature blocks this turn if able. You may have it gain reach until end of turn.\nLearn.";

#[test]
fn two_cards_do_not_buy_the_only_real_creature() {
    let main = Phase::PreCombatMain;
    assert!(!casts(main, DEADLY_DISPUTE, &[("Emeritus", 5)]));
    assert!(casts(main, DEADLY_DISPUTE, &[("Small", 1)]), "cheap body");
    assert!(
        casts(main, DEADLY_DISPUTE, &[("Emeritus", 5), ("Small", 1)]),
        "something else can pay"
    );
}

#[test]
fn a_block_requirement_is_not_cast_after_combat() {
    assert!(!casts(Phase::End, ACADEMIC_DISPUTE, &[("Attacker", 2)]));
    assert!(casts(
        Phase::BeginCombat,
        ACADEMIC_DISPUTE,
        &[("Attacker", 2)]
    ));
}
