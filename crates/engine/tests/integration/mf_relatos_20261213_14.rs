//! Relatos da mesa de 13/12/2026 (rodada das 14h).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::game::triggers::process_triggers;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use crate::support::shared_card_db;

fn drain(runner: &mut GameRunner) -> Vec<usize> {
    let mut order_sizes = Vec::new();
    for _ in 0..256 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return order_sizes,
            WaitingFor::OrderTriggers { triggers, .. } => {
                let n = triggers.len();
                order_sizes.push(n);
                runner
                    .act(GameAction::OrderTriggers {
                        order: (0..n).collect(),
                    })
                    .expect("order");
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                runner.choose_first_legal_target().expect("target");
            }
            _ => {
                if runner.act(GameAction::PassPriority).is_err() {
                    panic!("stuck at {:?}", runner.state().waiting_for);
                }
            }
        }
    }
    panic!("drain bound");
}

fn kill(runner: &mut GameRunner, id: ObjectId) -> Vec<usize> {
    runner
        .state_mut()
        .objects
        .get_mut(&id)
        .unwrap()
        .damage_marked = 99;
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    process_triggers(runner.state_mut(), &events);
    drain(runner)
}

fn p1p1(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn joel_triggers_when_a_creature_token_dies_beside_blood_artist_and_plunderer() {
    let Some(db) = shared_card_db() else { return };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let joel = scenario.add_real_card(P0, "Joel, Resolute Survivor", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Blood Artist", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Pitiless Plunderer", Zone::Battlefield, db);
    let token = scenario.add_creature(P0, "Saproling", 1, 1).id();
    scenario.add_creature(P1, "Bear", 2, 2);
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    let hand0 = runner.state().players[0].hand.len();

    let orders = kill(&mut runner, token);
    assert_eq!(
        orders,
        vec![3],
        "Joel, Blood Artist e Plunderer disparam juntos"
    );
    assert_eq!(p1p1(&runner, joel), 1, "Joel ganha o marcador");
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand0 + 1,
        "Joel compra"
    );
}

#[test]
fn joel_triggers_alone_when_a_creature_token_dies() {
    let Some(db) = shared_card_db() else { return };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let joel = scenario.add_real_card(P0, "Joel, Resolute Survivor", Zone::Battlefield, db);
    let token = scenario.add_creature(P0, "Saproling", 1, 1).id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    kill(&mut runner, token);
    assert_eq!(p1p1(&runner, joel), 1);
}

const AURA_SHARDS: &str =
    "Whenever a creature you control enters, you may destroy target artifact or enchantment.";

/// Aura Shards: "Whenever a creature you control enters, you may destroy target
/// artifact or enchantment." The target is chosen when the trigger goes on the stack
/// (CR 603.3d) — with only the controller's own enchantments it must name one — and
/// the "you may" is decided on resolution (CR 608.2d), so declining destroys nothing.
#[test]
fn aura_shards_with_only_own_enchantments_can_be_declined() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let shards = scenario
        .add_enchantment_from_oracle(P0, "Aura Shards", AURA_SHARDS)
        .id();
    let shield = scenario
        .add_enchantment_from_oracle(P0, "Shield", "Creatures you control get +0/+1.")
        .id();
    let bear = scenario.add_creature_to_hand(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();

    let _ = runner.cast(bear).commit();
    let mut targeted = false;
    let mut offered = false;
    for _ in 0..64 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::TriggerTargetSelection { .. } => {
                targeted = true;
                runner.choose_first_legal_target().expect("target");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: false })
                    .expect("decline");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    assert!(
        targeted,
        "two own enchantments: the target is asked when it triggers"
    );
    assert!(offered, "the 'you may' is offered on resolution");
    assert_eq!(runner.state().objects[&shards].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&shield].zone, Zone::Battlefield);
}

#[test]
fn joel_triggers_when_an_attacking_token_dies_in_combat() {
    use engine::game::combat::AttackTarget;
    let Some(db) = shared_card_db() else { return };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let joel = scenario.add_real_card(P0, "Joel, Resolute Survivor", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Blood Artist", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Pitiless Plunderer", Zone::Battlefield, db);
    let token = scenario.add_creature(P0, "Saproling", 3, 1).id();
    let blocker = scenario.add_creature(P1, "Abby", 4, 4).id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    if let Some(o) = runner.state_mut().objects.get_mut(&token) {
        o.summoning_sick = false;
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(token, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    runner.declare_blockers(&[(blocker, token)]).expect("block");
    let mut orders = Vec::new();
    for _ in 0..64 {
        match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { triggers, .. } => {
                let n = triggers.len();
                orders.push(n);
                runner
                    .act(GameAction::OrderTriggers {
                        order: (0..n).collect(),
                    })
                    .expect("order");
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                runner.choose_first_legal_target().expect("target");
            }
            _ if runner.state().objects.get(&joel).is_some_and(|o| {
                o.counters
                    .get(&CounterType::Plus1Plus1)
                    .copied()
                    .unwrap_or(0)
                    > 0
            }) && runner.state().stack.is_empty() =>
            {
                break
            }
            _ => {
                if runner.act(GameAction::PassPriority).is_err() {
                    break;
                }
            }
        }
    }
    assert_eq!(
        orders.first().copied(),
        Some(3),
        "Joel, Blood Artist e Plunderer: {orders:?}"
    );
    assert_eq!(p1p1(&runner, joel), 1, "Joel ganha o marcador");
}
