//! Cobertura 20/12/2026 (mec12): cards played through production entry points.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::mana::ManaType;
use engine::types::phase::Phase;

const CONDUIT_OF_STORMS: &str = "Whenever this creature attacks, add {R} at the beginning of your next main phase this turn.\n{3}{R}{R}: Transform this creature.";

fn red(runner: &GameRunner) -> usize {
    runner
        .state()
        .players
        .iter()
        .find(|p| p.id == P0)
        .map(|p| p.mana_pool.count_color(ManaType::Red))
        .unwrap_or(0)
}

fn pass_until_stack_empty(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    panic!("stack did not empty");
}

fn pass_until_phase(runner: &mut GameRunner, phase: Phase) {
    for _ in 0..16 {
        if runner.state().phase == phase {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    panic!("never reached {phase:?}");
}

/// Runs a turn with Conduit of Storms, attacking with it or not. Returns the
/// red mana in P0's pool at end of combat and in the postcombat main phase.
fn conduit_turn(attack: bool) -> (usize, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let conduit = sc
        .add_creature(P0, "Conduit of Storms", 2, 3)
        .from_oracle_text(CONDUIT_OF_STORMS)
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&conduit)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    let attacks = if attack {
        vec![(conduit, AttackTarget::Player(P1))]
    } else {
        vec![]
    };
    runner
        .declare_attackers(&attacks)
        .expect("declare attackers");
    pass_until_stack_empty(&mut runner);
    pass_until_phase(&mut runner, Phase::EndCombat);
    let in_combat = red(&runner);
    pass_until_phase(&mut runner, Phase::PostCombatMain);
    pass_until_stack_empty(&mut runner);
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    (in_combat, red(&runner))
}

/// The attack trigger's {R} arrives at the beginning of the postcombat main
/// phase, not during combat.
#[test]
fn conduit_of_storms_adds_red_at_the_next_main_phase() {
    assert_eq!(conduit_turn(true), (0, 1));
}

/// Control: no attack, no mana.
#[test]
fn conduit_of_storms_adds_nothing_without_attacking() {
    assert_eq!(conduit_turn(false), (0, 0));
}
