//! Field reports of 2026-12-20 (MagicFinder mesa, engine v0.145.0):
//!
//! * The Phasing of Zhalfir, chapter III — "Destroy all creatures. For each
//!   creature destroyed this way, its controller creates a 2/2 black Phyrexian
//!   creature token." The Saga's controller got every token.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::triggers::drain_order_triggers_with_identity;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const PHASING_OF_ZHALFIR: &str = "(As this Saga enters and after your draw step, add a lore \
     counter. Sacrifice after III.)\nI, II — Another target nonland permanent phases out. It \
     can't phase in for as long as you control this Saga.\nIII — Destroy all creatures. For \
     each creature destroyed this way, its controller creates a 2/2 black Phyrexian creature \
     token.";

fn settle(runner: &mut GameRunner) {
    for _ in 0..128 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .choose_first_legal_target()
                    .expect("choose the first legal target");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            _ => return,
        }
    }
    panic!("stack did not settle: {:?}", runner.state().waiting_for);
}

/// P0's precombat main of turn 2: CR 714.3c adds the lore counter.
fn advance_saga(runner: &mut GameRunner) {
    {
        let state = runner.state_mut();
        state.turn_number = 2;
        state.active_player = P0;
        state.phase = Phase::Upkeep;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase(Phase::PreCombatMain);
    settle(runner);
}

fn board() -> GameScenario {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..10).map(|i| format!("Card {i}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &names);
    scenario.with_library_top(P1, &names);
    scenario
}

fn phyrexians(runner: &GameRunner, controller: PlayerId) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[*id];
            obj.name == "Phyrexian" && obj.controller == controller
        })
        .count()
}

#[test]
fn phasing_of_zhalfir_tokens_go_to_each_destroyed_creatures_controller() {
    let mut scenario = board();
    let saga: ObjectId = scenario
        .add_enchantment_from_oracle(P0, "The Phasing of Zhalfir", PHASING_OF_ZHALFIR)
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(PHASING_OF_ZHALFIR)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    scenario.add_creature(P0, "Grizzly Bears", 2, 2);
    scenario.add_creature(P1, "Hill Giant", 3, 3);
    scenario.add_creature(P1, "Gray Ogre", 2, 2);
    let mut runner = scenario.build();

    advance_saga(&mut runner);

    assert_eq!(
        phyrexians(&runner, P0),
        1,
        "one token for the Saga controller's creature"
    );
    assert_eq!(
        phyrexians(&runner, P1),
        2,
        "two tokens for the opponent's two creatures"
    );
}

const PRINCESS_TAKES_FLIGHT: &str = "(As this Saga enters and after your draw step, add a lore \
     counter. Sacrifice after III.)\nI — Exile up to one target creature.\nII — Target creature \
     you control gets +2/+2 and gains flying until end of turn.\nIII — Return the exiled card to \
     the battlefield under its owner's control.";

/// * The Princess Takes Flight — chapter III did not return the card chapter I
///   exiled.
#[test]
fn princess_takes_flight_returns_the_card_chapter_one_exiled() {
    let mut scenario = board();
    let saga: ObjectId = scenario
        .add_enchantment_from_oracle(P0, "The Princess Takes Flight", PRINCESS_TAKES_FLIGHT)
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(PRINCESS_TAKES_FLIGHT)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 0);
    let giant = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let mut runner = scenario.build();

    advance_saga(&mut runner);
    let exiled = runner.state().objects[&giant].zone;
    assert_eq!(
        exiled,
        engine::types::zones::Zone::Exile,
        "chapter I exiles the giant"
    );
    advance_saga(&mut runner);
    advance_saga(&mut runner);

    let back = runner.state().battlefield.iter().any(|id| {
        runner.state().objects[id].name == "Hill Giant"
            && runner.state().objects[id].controller == P1
    });
    assert!(back, "chapter III returns the exiled giant to its owner");
}
