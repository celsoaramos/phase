//! Cobertura, faixa A (jog14): engine tests that play each fixed card, with a
//! control case.

use engine::game::combat::AttackTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

// ---------------------------------------------------------------------------
// "that player chooses an attacking creature. It gets +2/+0" is a choice made
// by the attacking player while the trigger resolves (CR 115.10 + CR 608.2d),
// gated on that player not attacking you, the player (CR 506.2 + CR 506.3):
// Mirkwood Trapper
// ---------------------------------------------------------------------------

const MIRKWOOD_TRAPPER: &str = "Whenever a player attacks you, target attacking creature gets -2/-0 until end of turn.\nWhenever a player attacks, if they aren't attacking you, that player chooses an attacking creature. It gets +2/+0 until end of turn.";

struct Ambush {
    runner: GameRunner,
    two_two: ObjectId,
    three_three: ObjectId,
    planeswalker: ObjectId,
}

/// P1 controls Mirkwood Trapper and a planeswalker; P0, the active player,
/// controls a 2/2 and a 3/3 ready to attack.
fn ambush() -> Ambush {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    scenario.add_creature_from_oracle(P1, "Mirkwood Trapper", 2, 2, MIRKWOOD_TRAPPER);
    let planeswalker = scenario
        .add_planeswalker_from_oracle(P1, "Test Walker", "Jace", 5, "+1: You gain 1 life.")
        .id();
    let two_two = scenario.add_creature(P0, "Two Two", 2, 2).id();
    let three_three = scenario.add_creature(P0, "Three Three", 3, 3).id();
    Ambush {
        runner: scenario.build(),
        two_two,
        three_three,
        planeswalker,
    }
}

/// Declare `attacks`, then resolve every trigger. The attacking player's
/// creature choice picks `pick`; returns who was asked and what was offered.
fn attack(
    a: &mut Ambush,
    attacks: &[(ObjectId, AttackTarget)],
    pick: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    a.runner.advance_to_combat();
    a.runner
        .declare_attackers(attacks)
        .expect("declare attackers");
    let mut asked = None;
    for _ in 0..40 {
        match a.runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                let offered = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                asked = Some((player, offered));
                a.runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    })
                    .expect("choose the attacking creature");
            }
            _ => {
                a.runner.advance_until_stack_empty();
                if a.runner.state().stack.is_empty()
                    && !matches!(
                        a.runner.state().waiting_for,
                        WaitingFor::ChooseObjectsSelection { .. }
                    )
                {
                    break;
                }
            }
        }
    }
    evaluate_layers(a.runner.state_mut());
    asked
}

fn power(a: &Ambush, id: ObjectId) -> i32 {
    a.runner.state().objects[&id].power.expect("a creature")
}

#[test]
fn mirkwood_trapper_attacking_only_its_planeswalker_lets_the_attacker_pump_a_chosen_attacker() {
    let mut a = ambush();
    let walker = AttackTarget::Planeswalker(a.planeswalker);
    let (two_two, three_three) = (a.two_two, a.three_three);
    let asked = attack(
        &mut a,
        &[(two_two, walker), (three_three, walker)],
        three_three,
    );

    let (chooser, offered) = asked.expect("the attacking player chooses an attacking creature");
    assert_eq!(chooser, P0, "the attacking player makes the choice");
    assert!(offered.contains(&two_two) && offered.contains(&three_three));
    assert_eq!(power(&a, three_three), 5, "the chosen attacker gets +2/+0");
    assert_eq!(power(&a, two_two), 2, "the other attacker is untouched");
}

#[test]
fn mirkwood_trapper_attacking_its_controller_shrinks_an_attacker_and_grants_no_bonus() {
    let mut a = ambush();
    let two_two = a.two_two;
    let asked = attack(&mut a, &[(two_two, AttackTarget::Player(P1))], two_two);

    assert!(asked.is_none(), "an attack on you grants no choice");
    assert_eq!(power(&a, two_two), 0, "the attacker gets -2/-0");
}
