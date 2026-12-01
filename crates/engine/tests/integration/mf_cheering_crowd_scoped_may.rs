//! Cheering Crowd (relato da mesa de 01/12/2026): "At the beginning of each player's first
//! main phase, that player may put a +1/+1 counter on this creature. If they do, they add
//! {C} for each counter on it." The may belongs to the player whose main phase it is
//! (CR 608.2d), not to Cheering Crowd's controller.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

const CHEERING_CROWD_ORACLE: &str = "At the beginning of each player's first main phase, that \
     player may put a +1/+1 counter on this creature. If they do, they add {C} for each counter \
     on it.";

fn advance_to_optional(runner: &mut GameRunner) {
    for _ in 0..240 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).ok();
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .ok();
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .ok();
            }
            _ => return,
        }
    }
}

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner
        .state()
        .objects
        .get(&id)
        .and_then(|o| o.counters.get(&CounterType::Plus1Plus1).copied())
        .unwrap_or(0)
}

#[test]
fn cheering_crowd_asks_the_player_whose_main_phase_it_is() {
    let mut scenario = GameScenario::new_n_player(2, 42);
    scenario.at_phase(Phase::Untap);
    for &pid in &[P0, P1] {
        scenario.with_library_top(pid, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E", "Lib F"]);
    }
    let crowd = scenario
        .add_creature_from_oracle(P0, "Cheering Crowd", 2, 2, CHEERING_CROWD_ORACLE)
        .id();
    let mut runner = scenario.build();

    // The controller's own main phase asks the controller.
    advance_to_optional(&mut runner);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    match runner.state().waiting_for.clone() {
        WaitingFor::OptionalEffectChoice { player, .. } => assert_eq!(player, P0),
        other => panic!("expected OptionalEffectChoice on P0's main phase, got {other:?}"),
    }
    runner
        .act(GameAction::DecideOptionalEffect { accept: true })
        .expect("P0 accepts");
    assert_eq!(counters(&runner, crowd), 1);

    // The OTHER player's main phase asks that player, and declining adds nothing.
    advance_to_optional(&mut runner);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    match runner.state().waiting_for.clone() {
        WaitingFor::OptionalEffectChoice { player, .. } => assert_eq!(
            player, P1,
            "CR 608.2d: \"that player may\" is answered by the player whose main phase it is"
        ),
        other => panic!("expected OptionalEffectChoice on P1's main phase, got {other:?}"),
    }
    runner
        .act(GameAction::DecideOptionalEffect { accept: false })
        .expect("P1 declines");
    assert_eq!(counters(&runner, crowd), 1, "declined: no counter");
    assert_eq!(runner.state().players[1].mana_pool.total(), 0);

    // Next P0 turn, then P1 accepts: counter added and P1 (not P0) gets {C} per counter.
    advance_to_optional(&mut runner);
    runner
        .act(GameAction::DecideOptionalEffect { accept: false })
        .expect("P0 declines");
    advance_to_optional(&mut runner);
    match runner.state().waiting_for.clone() {
        WaitingFor::OptionalEffectChoice { player, .. } => assert_eq!(player, P1),
        other => panic!("expected P1's prompt, got {other:?}"),
    }
    runner
        .act(GameAction::DecideOptionalEffect { accept: true })
        .expect("P1 accepts");
    assert_eq!(counters(&runner, crowd), 2);
    assert_eq!(runner.state().players[1].mana_pool.total(), 2);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
}
