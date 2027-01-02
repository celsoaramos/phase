//! Cobertura 02/01, faixa C, bloco mec61: Chisei, Heart of Oceans — o custo
//! "unless you remove a counter from a permanent you control" pago escolhendo
//! uma permanente sua com marcador. Texto Oracle verbatim, mesa de 3.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const CHISEI: &str = "Flying\nAt the beginning of your upkeep, sacrifice Chisei unless you remove a counter from a permanent you control.";

fn charge() -> CounterType {
    CounterType::Generic("charge".to_string())
}

struct Table {
    runner: GameRunner,
    chisei: ObjectId,
    battery: ObjectId,
    empty_relic: ObjectId,
    their_battery: ObjectId,
}

/// P0 controls Chisei, an artifact with `charges` charge counters and one with
/// none; P1 controls an artifact with counters (never P0's to spend). The game
/// runs from P2's end step to the Chisei trigger's unless prompt.
fn table(charges: u32) -> Table {
    let mut s = GameScenario::new_n_player(3, 31);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D"]);
    }
    let chisei = s
        .add_creature_from_oracle(P0, "Chisei, Heart of Oceans", 4, 4, CHISEI)
        .id();
    let battery = s.add_artifact_from_oracle(P0, "Charge Battery", "").id();
    s.with_counter(battery, charge(), charges);
    let empty_relic = s.add_artifact_from_oracle(P0, "Empty Relic", "").id();
    let their_battery = s.add_artifact_from_oracle(P1, "Their Battery", "").id();
    s.with_counter(their_battery, charge(), 3);
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P2;
        state.phase = Phase::End;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    for _ in 0..80 {
        match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { .. } => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt before the unless payment: {other:?}"),
        }
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { player, .. } if player == P0),
        "P0 is asked to pay: {:?}",
        runner.state().waiting_for
    );
    Table {
        runner,
        chisei,
        battery,
        empty_relic,
        their_battery,
    }
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&charge())
        .copied()
        .unwrap_or(0)
}

/// CR 118.12 + CR 122.1: paying offers only P0's permanents with a counter;
/// removing one counter keeps Chisei.
#[test]
fn chisei_stays_when_a_counter_is_removed_from_a_chosen_permanent() {
    let mut t = table(2);
    let runner = &mut t.runner;
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("choose to pay");
    let WaitingFor::PayCost {
        player,
        kind: PayCostKind::RemoveCounter { .. },
        choices,
        ..
    } = &runner.state().waiting_for
    else {
        panic!(
            "expected the permanent choice: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(*player, P0);
    assert_eq!(
        choices,
        &vec![t.battery],
        "only P0's permanent with a counter"
    );
    assert!(!choices.contains(&t.empty_relic));
    assert!(!choices.contains(&t.their_battery));
    runner
        .act(GameAction::SelectCards {
            cards: vec![t.battery],
        })
        .expect("remove the counter");
    assert_eq!(counters(runner, t.battery), 1, "one counter removed");
    assert_eq!(counters(runner, t.their_battery), 3);
    assert_eq!(zone(runner, t.chisei), Zone::Battlefield, "Chisei stays");
}

/// CR 118.12: declining the payment sacrifices Chisei and removes nothing.
#[test]
fn chisei_is_sacrificed_when_the_payment_is_declined() {
    let mut t = table(2);
    let runner = &mut t.runner;
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    runner.advance_until_stack_empty();
    assert_eq!(zone(runner, t.chisei), Zone::Graveyard);
    assert_eq!(counters(runner, t.battery), 2);
}

/// CR 118.3: with no counter on any permanent P0 controls (P1's counters don't
/// count) the cost can't be paid, so Chisei is sacrificed even when P0 tries.
#[test]
fn chisei_is_sacrificed_when_no_permanent_of_yours_has_a_counter() {
    let mut t = table(0);
    let runner = &mut t.runner;
    let _ = runner.act(GameAction::PayUnlessCost { pay: true });
    runner.advance_until_stack_empty();
    assert_eq!(zone(runner, t.chisei), Zone::Graveyard);
    assert_eq!(counters(runner, t.their_battery), 3);
}
