//! Relatos da mesa, rodada de 28/12/2026 05h.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;

/// Inferno of the Star Mounts, name in the pump sentence normalized as printed.
const INFERNO: &str = "This spell can't be countered.\nFlying, haste\n{R}: Inferno of the Star Mounts gets +1/+0 until end of turn. When its power becomes 20 this way, it deals 20 damage to any target.";

fn inferno(power: i32) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    let id = scenario
        .add_creature_from_oracle(P0, "Inferno of the Star Mounts", power, 6, INFERNO)
        .id();
    (scenario.build(), id)
}

fn activate(runner: &mut GameRunner, source: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability is activated");
    // The rulings: no target is chosen on activation.
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "activating asks nothing: {:?}",
        runner.state().waiting_for
    );
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            || !matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never empties");
}

fn life(runner: &GameRunner) -> i32 {
    runner.state().players[1].life
}

/// Relato 8f7e162d: one activation of a 6/6 dealt 20 damage.
#[test]
fn inferno_deals_nothing_until_its_power_becomes_twenty() {
    for power in [6, 20] {
        let (mut runner, id) = inferno(power);
        let before = life(&runner);
        activate(&mut runner, id);
        settle(&mut runner);
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::Priority { .. }
        ));
        assert_eq!(life(&runner), before, "power {power} + 1 is not 20");
        assert_eq!(runner.state().objects[&id].power, Some(power + 1));
    }
}

/// The activation that makes it exactly 20 triggers, and the target is chosen then. The
/// next one (21) does not.
#[test]
fn inferno_triggers_once_when_its_power_becomes_twenty() {
    let (mut runner, id) = inferno(18);
    let before = life(&runner);
    activate(&mut runner, id);
    settle(&mut runner);
    assert_eq!(life(&runner), before);

    activate(&mut runner, id);
    settle(&mut runner);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::TriggerTargetSelection { player, .. } if player == P0
        ),
        "the trigger asks for its target: {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Player(P1)),
        })
        .expect("the opponent is a legal target");
    // Pumped again in response: the event already happened, the damage stays.
    activate(&mut runner, id);
    settle(&mut runner);
    assert_eq!(runner.state().objects[&id].power, Some(21));
    assert_eq!(life(&runner), before - 20, "20 damage, once");
}

/// Relato c5625399, motor certo: a Human taken by Opportunistic Dragon "loses all
/// abilities", so the stolen Goldnight Commander gives its new controller nothing.
#[test]
fn a_creature_stolen_by_opportunistic_dragon_has_no_abilities() {
    const DRAGON: &str = "Flying\nWhen this creature enters, choose target Human or artifact an opponent controls. For as long as this creature remains on the battlefield, gain control of that permanent, it loses all abilities, and it can't attack or block.";
    const COMMANDER: &str = "Whenever another creature you control enters, creatures you control get +1/+1 until end of turn.";
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let stolen = scenario
        .add_creature_from_oracle(P1, "Goldnight Commander", 2, 2, COMMANDER)
        .with_subtypes(vec!["Human", "Cleric", "Soldier"])
        .id();
    let dragon = scenario
        .add_creature_to_hand_from_oracle(P0, "Opportunistic Dragon", 4, 3, DRAGON)
        .id();
    let bear = scenario
        .add_creature_to_hand_from_oracle(P0, "Bear", 2, 2, "")
        .id();
    let mut runner = scenario.build();
    for spell in [dragon, bear] {
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        settle(&mut runner);
        if let WaitingFor::TriggerTargetSelection { .. } = runner.state().waiting_for {
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(stolen)),
                })
                .expect("the Human is a legal target");
            settle(&mut runner);
        }
        assert_eq!(runner.state().objects[&stolen].controller, P0);
    }
    assert_eq!(runner.state().objects[&bear].power, Some(2));
    assert_eq!(runner.state().objects[&dragon].power, Some(4));
}
