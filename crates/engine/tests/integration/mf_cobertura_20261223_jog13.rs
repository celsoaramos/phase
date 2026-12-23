//! Cobertura, faixa A (jog13): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, AbilityKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

// ---------------------------------------------------------------------------
// A target restriction on "the number of counters removed this way" reads the
// count the removal cost announced (CR 601.2b + CR 601.2c + CR 122.1):
// Simic Manipulator
// ---------------------------------------------------------------------------

const SIMIC_MANIPULATOR: &str = "Evolve (Whenever a creature you control enters, if that creature has greater power or toughness than this creature, put a +1/+1 counter on this creature.)\n{T}, Remove one or more +1/+1 counters from this creature: Gain control of target creature with power less than or equal to the number of +1/+1 counters removed this way.";

struct Manipulation {
    runner: GameRunner,
    manipulator: ObjectId,
    two_two: ObjectId,
    three_three: ObjectId,
}

/// P0's Simic Manipulator (0/1) carries three +1/+1 counters; P1 controls a
/// 1/1, a 2/2 and a 3/3.
fn manipulation() -> Manipulation {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let manipulator = scenario
        .add_creature_from_oracle(P0, "Simic Manipulator", 0, 1, SIMIC_MANIPULATOR)
        .id();
    scenario.with_counter(manipulator, CounterType::Plus1Plus1, 3);
    scenario.add_creature(P1, "One One", 1, 1);
    let two_two = scenario.add_creature(P1, "Two Two", 2, 2).id();
    let three_three = scenario.add_creature(P1, "Three Three", 3, 3).id();
    Manipulation {
        runner: scenario.build(),
        manipulator,
        two_two,
        three_three,
    }
}

/// Activate the steal ability removing `removed` counters; answer the target
/// prompt with `target` after checking which creatures it offers. Returns the
/// offered creature targets.
fn activate(m: &mut Manipulation, removed: u32, target: ObjectId) -> Vec<ObjectId> {
    let index = m.runner.state().objects[&m.manipulator]
        .abilities
        .iter()
        .position(|ability| {
            ability.kind == AbilityKind::Activated
                && matches!(ability.cost, Some(AbilityCost::Composite { .. }))
        })
        .expect("the steal ability");
    m.runner
        .act(GameAction::ActivateAbility {
            source_id: m.manipulator,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability activates");
    let mut offered = Vec::new();
    for _ in 0..16 {
        let action = match &m.runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: removed },
            WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots[0]
                    .legal_targets
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
            WaitingFor::Priority { .. } if m.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                GameAction::PassPriority
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        };
        m.runner.act(action).expect("the engine accepts the action");
    }
    offered
}

fn controller(m: &Manipulation, id: ObjectId) -> PlayerId {
    m.runner.state().objects[&id].controller
}

fn counters(m: &Manipulation) -> u32 {
    m.runner.state().objects[&m.manipulator]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Removing all three counters reaches the 3/3, and P0 gains control of it.
#[test]
fn simic_manipulator_removing_three_counters_steals_the_three_three() {
    let mut m = manipulation();
    let target = m.three_three;
    let offered = activate(&mut m, 3, target);
    assert!(offered.contains(&m.three_three), "offered: {offered:?}");
    assert!(offered.contains(&m.two_two), "offered: {offered:?}");
    assert_eq!(controller(&m, m.three_three), P0);
    assert_eq!(counters(&m), 0);
}

/// Control: removing two counters leaves the 3/3 out of reach (power 3 > 2);
/// only the 2/2 can be chosen, and P0 gains control of it, keeping one counter.
#[test]
fn simic_manipulator_removing_two_counters_cannot_reach_the_three_three() {
    let mut m = manipulation();
    let target = m.two_two;
    let offered = activate(&mut m, 2, target);
    assert!(!offered.contains(&m.three_three), "offered: {offered:?}");
    assert!(offered.contains(&m.two_two), "offered: {offered:?}");
    assert_eq!(controller(&m, m.two_two), P0);
    assert_eq!(controller(&m, m.three_three), P1);
    assert_eq!(counters(&m), 1);
}
