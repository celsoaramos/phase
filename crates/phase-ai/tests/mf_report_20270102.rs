//! MagicFinder report dbd44224, 02/01/2027 (`tactical_gate/mf_flags_1126b.rs`): in a
//! four-player Commander game the robot sacrificed Loran of the Third Path for Flare of
//! Fortitude while one opponent attacked another.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const FLARE: &str = "Until end of turn, your life total can't change, and permanents you control gain hexproof and indestructible.";
const HEROIC: &str = "Permanents you control gain hexproof and indestructible until end of turn.";
const ROBOT: PlayerId = PlayerId(2);

/// P0 attacks `defender` with two creatures; does the robot (seat 2, one creature) consider
/// answering with the protection spell?
fn answers_the_attack_on(defender: PlayerId, text: &str) -> bool {
    let mut scenario = GameScenario::new_n_player(4, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let attackers = [
        scenario.add_creature(P0, "Goblin Anarchomancer", 2, 2).id(),
        scenario.add_creature(P0, "Wonder", 2, 2).id(),
    ];
    scenario.add_creature(ROBOT, "Loran of the Third Path", 2, 1);
    for _ in 0..4 {
        scenario.add_basic_land(ROBOT, ManaColor::White);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(ROBOT, "Protection", true, text)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(
            &attackers
                .iter()
                .map(|id| (*id, AttackTarget::Player(defender)))
                .collect::<Vec<_>>(),
        )
        .expect("the attack is legal");
    while runner.state().priority_player != ROBOT {
        runner.act(GameAction::PassPriority).expect("a legal pass");
    }
    let state = runner.state().clone();
    let wanted = |action: &GameAction| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell);
    assert!(
        engine::ai_support::legal_actions(&state).iter().any(wanted),
        "the cast is legal"
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(&state, ROBOT, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

#[test]
fn an_attack_on_somebody_else_is_no_reason_for_the_protection() {
    assert!(!answers_the_attack_on(P1, FLARE));
    assert!(!answers_the_attack_on(P1, HEROIC));
}

#[test]
fn an_attack_on_the_robot_still_is() {
    assert!(answers_the_attack_on(ROBOT, FLARE));
    assert!(answers_the_attack_on(ROBOT, HEROIC));
}
