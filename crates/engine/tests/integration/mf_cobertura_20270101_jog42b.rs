//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: escolher
//! objetos um de cada vez, em ordem, e o bônus que depende de quantos foram
//! escolhidos antes, jogados pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const STARLIGHT_SPECTACULAR: &str = "Parade! — At the beginning of combat on your turn, choose creatures you control one at a time until each creature you control has been chosen. Each of those creatures gets +1/+1 until end of turn for each creature chosen before it. (Places everyone! The first creature in line gets +0/+0.)";

fn pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let object = &runner.state().objects[&id];
    (object.power, object.toughness)
}

struct Parade {
    runner: GameRunner,
    mine: [ObjectId; 3],
    theirs: ObjectId,
}

/// Three players. P0 controls Starlight Spectacular and three 2/2 creatures;
/// P1 controls a 2/2. The game stands in P0's first main phase.
fn parade(active: PlayerId) -> Parade {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Starlight Spectacular", STARLIGHT_SPECTACULAR);
    let mine = [
        sc.add_creature(P0, "First", 2, 2).id(),
        sc.add_creature(P0, "Second", 2, 2).id(),
        sc.add_creature(P0, "Third", 2, 2).id(),
    ];
    let theirs = sc.add_creature(P1, "Onlooker", 2, 2).id();
    let mut runner = sc.build();
    if active != P0 {
        runner.state_mut().active_player = active;
        runner.state_mut().priority_player = active;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: active };
    }
    Parade {
        runner,
        mine,
        theirs,
    }
}

/// Answers the choice with the creatures in `order`, the order they are
/// chosen in, and lets the trigger finish. Returns the creatures the choice
/// offered.
fn choose_in_order(runner: &mut GameRunner, order: &[ObjectId]) -> Vec<ObjectId> {
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                min,
                max,
                ..
            } => {
                assert_eq!(player, P0, "the controller makes the choice");
                let count = u32::try_from(order.len()).expect("a few creatures");
                assert_eq!((min, max), (count, Some(count)), "the choice's exact count");
                offered = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                runner
                    .act(GameAction::SelectTargets {
                        targets: order.iter().map(|id| TargetRef::Object(*id)).collect(),
                    })
                    .expect("each creature is chosen once");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    offered
}

/// CR 608.2c + CR 608.2d: at the beginning of combat, P0 chooses each of its
/// creatures, one after another; each creature then gets +1/+1 for each
/// creature chosen before it. The opponent's creature is neither offered nor
/// pumped.
#[test]
fn starlight_spectacular_pumps_each_creature_by_the_ones_chosen_before_it() {
    let mut p = parade(P0);
    let [first, second, third] = p.mine;
    p.runner.advance_to_phase(Phase::BeginCombat);
    let mut offered = choose_in_order(&mut p.runner, &[second, third, first]);
    offered.sort();
    assert_eq!(offered, vec![first, second, third], "only P0's creatures");
    assert_eq!(
        pt(&p.runner, second),
        (Some(2), Some(2)),
        "first in line: +0/+0"
    );
    assert_eq!(
        pt(&p.runner, third),
        (Some(3), Some(3)),
        "one chosen before it"
    );
    assert_eq!(
        pt(&p.runner, first),
        (Some(4), Some(4)),
        "two chosen before it"
    );
    assert_eq!(pt(&p.runner, p.theirs), (Some(2), Some(2)));
}

/// The bonus follows the order chosen: the reverse order gives the reverse
/// bonuses.
#[test]
fn starlight_spectacular_bonus_follows_the_chosen_order() {
    let mut p = parade(P0);
    let [first, second, third] = p.mine;
    p.runner.advance_to_phase(Phase::BeginCombat);
    choose_in_order(&mut p.runner, &[first, second, third]);
    assert_eq!(pt(&p.runner, first), (Some(2), Some(2)));
    assert_eq!(pt(&p.runner, second), (Some(3), Some(3)));
    assert_eq!(pt(&p.runner, third), (Some(4), Some(4)));
}

/// Control: on another player's turn the Parade! trigger doesn't fire, so no
/// creature is chosen or pumped.
#[test]
fn starlight_spectacular_does_nothing_on_an_opponents_turn() {
    let mut p = parade(P2);
    p.runner.advance_to_phase(Phase::BeginCombat);
    assert!(
        !matches!(
            p.runner.state().waiting_for,
            WaitingFor::ChooseObjectsSelection { .. }
        ),
        "no choice on another player's turn"
    );
    for id in p.mine {
        assert_eq!(pt(&p.runner, id), (Some(2), Some(2)));
    }
}

/// CR 608.2c: a following instruction reads the objects a paused choice
/// published — "those creatures" are the two chosen, not the third one.
#[test]
fn creatures_chosen_by_a_triggered_choice_get_the_following_bonus() {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(
        P0,
        "Rally Banner",
        "At the beginning of combat on your turn, choose two creatures you control. Each of those creatures gets +1/+1 until end of turn.",
    );
    let first = sc.add_creature(P0, "First", 2, 2).id();
    let second = sc.add_creature(P0, "Second", 2, 2).id();
    let third = sc.add_creature(P0, "Third", 2, 2).id();
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::BeginCombat);
    choose_in_order(&mut runner, &[first, second]);
    assert_eq!(pt(&runner, first), (Some(3), Some(3)));
    assert_eq!(pt(&runner, second), (Some(3), Some(3)));
    assert_eq!(pt(&runner, third), (Some(2), Some(2)), "not chosen");
}
