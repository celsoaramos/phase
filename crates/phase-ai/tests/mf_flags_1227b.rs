//! MagicFinder "jogada ruim do robô" 28c65a3d, 27/12/2026: Flawless Maneuver ("Creatures you
//! control gain indestructible until end of turn.") after blocks, with the robot's only creature
//! out of combat (`tactical_gate/mf_flags_1126b.rs`).

use engine::ai_support::legal_actions;
use engine::game::combat::{AttackerInfo, CombatState};
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const MANEUVER: &str = "Creatures you control gain indestructible until end of turn.";

/// Whether the robot still considers casting `spell`, which must be legal.
fn casts(state: &GameState, player: PlayerId, spell: ObjectId) -> bool {
    let wanted = |action: &GameAction| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell);
    assert!(legal_actions(state).iter().any(wanted), "it is legal");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

#[test]
fn flag_28c65a3d_flawless_maneuver_waits_when_no_creature_of_the_robot_is_in_combat() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-28c65a3d-flawless-maneuver.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(!casts(&state, P1, ObjectId(105)));
}

/// P1 attacks P0 (the robot) with a 3/3; `blocks` puts the robot's 2/2 in front of it.
fn after_blocks(blocks: bool, declared: bool) -> bool {
    let mut scenario = GameScenario::new();
    let bear = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let giant = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Flawless Maneuver", true, MANEUVER)
        .id();
    let mut state = scenario.build().state().clone();
    state.phase = Phase::DeclareBlockers;
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    let mut combat = CombatState {
        attackers: vec![AttackerInfo::attacking_player(giant, P0)],
        ..CombatState::default()
    };
    if declared {
        combat.blockers_declared_by.push(P0);
    }
    if blocks {
        combat.blocker_assignments.insert(giant, vec![bear]);
        combat.blocker_to_attacker.insert(bear, vec![giant]);
    }
    state.combat = Some(combat);
    casts(&state, P0, spell)
}

#[test]
fn protection_after_blocks_needs_a_creature_of_the_robot_in_combat() {
    assert!(
        !after_blocks(false, true),
        "unblocked attack: nothing to save"
    );
    assert!(after_blocks(true, true), "the blocker can still be saved");
    assert!(
        after_blocks(false, false),
        "blocks not declared yet: no proof"
    );
}
