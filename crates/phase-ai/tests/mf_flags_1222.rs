//! `tactical_gate/mf_flags_1222.rs` (MagicFinder flags 3eb59981, 230a6cb7, cf46fb35):
//! an until-end-of-turn trick in the robot's own draw step, and Savage Beating with
//! no creature. The engine offers each cast; the gate removes it only there.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const TURN_INSIDE_OUT: &str =
    "Target creature gets +3/+0 until end of turn. When it dies this turn, manifest dread.";
const SAVAGE_BEATING: &str = "Cast this spell only during combat on your turn.\nChoose one —\n• Creatures you control gain double strike until end of turn.\n• Untap all creatures you control. After this phase, there is an additional combat phase.\nEntwine {1}{R}";

fn board(phase: Phase, spell: (&str, &str), creature: bool) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    if creature {
        scenario.add_creature_from_oracle(P0, "Emberheart Challenger", 3, 2, "Haste\nProwess");
    }
    let card = scenario
        .add_spell_to_hand_from_oracle(P0, spell.0, true, spell.1)
        .id();
    scenario.add_creature(P1, "Blocker", 2, 2);
    let mut state = scenario.build().state().clone();
    state.phase = phase;
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (state, card)
}

fn casts(actions: impl IntoIterator<Item = GameAction>, card: ObjectId) -> bool {
    actions
        .into_iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if object_id == card))
}

/// Whether the AI keeps the cast the engine offers.
fn keeps_cast(state: &GameState, card: ObjectId) -> bool {
    let offered = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect::<Vec<_>>();
    assert!(casts(offered, card), "precondition: the engine offers it");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    casts(
        score_candidates(state, P0, &config)
            .into_iter()
            .map(|(action, _)| action),
        card,
    )
}

#[test]
fn trick_in_own_upkeep_or_draw_step_is_not_cast() {
    for phase in [Phase::Upkeep, Phase::Draw] {
        let (state, card) = board(phase, ("Turn Inside Out", TURN_INSIDE_OUT), true);
        assert!(!keeps_cast(&state, card), "{phase:?}");
    }
}

#[test]
fn the_same_trick_stays_available_from_the_main_phase_on() {
    let (state, card) = board(
        Phase::PreCombatMain,
        ("Turn Inside Out", TURN_INSIDE_OUT),
        true,
    );
    assert!(keeps_cast(&state, card));
}

#[test]
fn savage_beating_needs_a_creature_of_your_own() {
    let spell = ("Savage Beating", SAVAGE_BEATING);
    let (state, card) = board(Phase::BeginCombat, spell, false);
    assert!(!keeps_cast(&state, card));
    let (state, card) = board(Phase::BeginCombat, spell, true);
    assert!(keeps_cast(&state, card));
}
