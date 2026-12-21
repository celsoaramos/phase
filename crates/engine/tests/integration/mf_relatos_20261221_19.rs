//! Relatos da mesa de 21/12/2026 (rodada das 19h).

use engine::game::combat::{build_declare_attackers_waiting_for, AttackTarget};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::triggers::drain_order_triggers_with_identity;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

const RIPPER: &str = "Whenever this creature or equipped creature attacks, you get {E} (an energy counter), then it gets +X/+X until end of turn, where X is the amount of {E} you have.";

fn attack_and_resolve(runner: &mut GameRunner, attacker: ObjectId) {
    runner.state_mut().waiting_for = build_declare_attackers_waiting_for(runner.state());
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(attacker, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("the creature attacks P1");
    for _ in 0..40 {
        let waiting = runner.state().waiting_for.clone();
        let stack_empty = runner.state().stack.is_empty();
        match waiting {
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } if !stack_empty => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("the trigger resolves");
            }
            _ => return,
        }
    }
    panic!(
        "the attack trigger did not resolve: {:?}",
        runner.state().waiting_for
    );
}

/// Razorfield Ripper: "Whenever this creature or equipped creature attacks, you get {E},
/// then it gets +X/+X until end of turn, where X is the amount of {E} you have."
/// CR 107.14 + CR 122.1: X reads the controller's energy AFTER the {E} is gained — with
/// two energy before attacking, the 2/2 Ripper becomes 5/5 (relato de 21/12: it stayed 2/2).
#[test]
fn razorfield_ripper_gets_plus_x_equal_to_energy_you_have() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::DeclareAttackers);
    let ripper = scenario
        .add_creature_from_oracle(P0, "Razorfield Ripper", 2, 2, RIPPER)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].energy = 2;

    attack_and_resolve(&mut runner, ripper);

    let state = runner.state();
    assert_eq!(state.players[0].energy, 3, "the trigger gives one energy");
    let obj = &state.objects[&ripper];
    assert_eq!(
        (obj.power, obj.toughness),
        (Some(5), Some(5)),
        "the Ripper gets +X/+X for the 3 energy P0 has"
    );
}
