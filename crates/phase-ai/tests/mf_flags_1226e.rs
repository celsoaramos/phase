//! MagicFinder "jogada ruim do robô" 712d596d: Night Nurse, Healer of Heroes flashed in during
//! the opponent's precombat main phase, with nothing to return and with the mana of the
//! counterspells in hand.
//!
//! The recorded position is from v0.125.0, which dropped "put there from anywhere this turn"
//! from the trigger and let it return any permanent card. The fixture carries today's reading
//! of that trigger; per-turn activation counters in the old key format were removed.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

fn considers(state: &GameState, robot: PlayerId, name: &str) -> (bool, bool) {
    let is_cast = |a: &GameAction| {
        matches!(a, GameAction::CastSpell { object_id, .. }
            if state.objects.get(object_id).is_some_and(|o| o.name == name))
    };
    let offered = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .any(|c| is_cast(&c.action));
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let considered = score_candidates(state, robot, &config)
        .iter()
        .any(|(a, _)| is_cast(a));
    (offered, considered)
}

#[test]
fn flag_712d596d_night_nurse_waits_for_combat() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-712d596d-night-nurse.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert_eq!(
        considers(&state, PlayerId(1), "Night Nurse, Healer of Heroes"),
        (true, false)
    );
}

struct Setup {
    phase: Phase,
    counterspell: bool,
    text: &'static str,
}

fn flash_creature(setup: &Setup) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(setup.phase);
    let library = ["Island"; 30];
    scenario.with_library_top(P0, &library);
    scenario.with_library_top(P1, &library);
    scenario
        .add_creature_to_hand_from_oracle(P0, "Flash Test", 2, 1, setup.text)
        .flash()
        .with_mana_cost(ManaCost::generic(2));
    if setup.counterspell {
        scenario
            .add_spell_to_hand_from_oracle(P0, "Counterspell", true, "Counter target spell.")
            .with_mana_cost(ManaCost::generic(2));
    }
    let pool: Vec<ManaUnit> = (0..2)
        .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(9_999), false, vec![]))
        .collect();
    scenario.with_mana_pool(P0, pool);
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.phase = setup.phase;
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    considers(state, P0, "Flash Test")
}

const REPORT: Setup = Setup {
    phase: Phase::PreCombatMain,
    counterspell: true,
    text: "",
};

#[test]
fn a_flash_body_is_held_in_the_opposing_main_phase_with_a_counterspell_in_hand() {
    assert_eq!(flash_creature(&REPORT), (true, false));
}

#[test]
fn a_flash_body_is_still_cast_when_waiting_is_not_free() {
    let cases = [
        (
            "end step",
            Setup {
                phase: Phase::End,
                ..REPORT
            },
        ),
        (
            "no counterspell to hold up",
            Setup {
                counterspell: false,
                ..REPORT
            },
        ),
        (
            "enters trigger that works now",
            Setup {
                text: "When this creature enters, draw a card.",
                ..REPORT
            },
        ),
        (
            "static ability that matters now",
            Setup {
                text: "Spells your opponents cast cost {1} more to cast.",
                ..REPORT
            },
        ),
    ];
    for (name, setup) in &cases {
        assert_eq!(flash_creature(setup), (true, true), "{name}");
    }
}
