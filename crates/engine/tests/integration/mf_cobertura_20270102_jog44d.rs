//! CR 120.3 + CR 107.1b: Superior Numbers — "Superior Numbers deals damage to
//! target creature equal to the number of creatures you control in excess of the
//! number of creatures target opponent controls." The excess is the caster's
//! creature count minus the targeted opponent's; it is zero, never negative,
//! when the opponent controls at least as many.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const SUPERIOR_NUMBERS: &str = "Superior Numbers deals damage to target creature equal to the number of creatures you control in excess of the number of creatures target opponent controls.";

/// Three players. P0 controls `mine` creatures, P1 controls `p1` creatures and
/// P2 controls four. P0 casts Superior Numbers at a 10/10 of P2's, naming
/// `opponent` as the target opponent. Returns the 10/10's marked damage.
fn superior_numbers(mine: usize, p1: usize, opponent: PlayerId) -> u32 {
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::PreCombatMain);
    for i in 0..mine {
        sc.add_creature(P0, &format!("Mine {i}"), 1, 1);
    }
    for i in 0..p1 {
        sc.add_creature(P1, &format!("Theirs {i}"), 1, 1);
    }
    let big = sc.add_creature(P2, "Big", 10, 10).id();
    for i in 0..3 {
        sc.add_creature(P2, &format!("Other {i}"), 1, 1);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Superior Numbers", false, SUPERIOR_NUMBERS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner
        .cast(spell)
        .target_object(big)
        .target_player(opponent)
        .commit();
    resolve_stack(&mut runner);
    damage(&runner, big)
}

fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            return;
        }
        assert!(
            matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
            "unexpected prompt {:?}",
            runner.state().waiting_for
        );
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    panic!("stack did not resolve");
}

fn damage(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// Six creatures against the targeted opponent's two: 4 damage.
#[test]
fn superior_numbers_deals_the_excess_over_the_target_opponent() {
    assert_eq!(superior_numbers(6, 2, P1), 4);
}

/// The count reads the TARGETED opponent, not the creature's controller: the
/// same board aimed at P2 (four creatures) deals only 2.
#[test]
fn superior_numbers_counts_the_chosen_opponents_creatures() {
    assert_eq!(superior_numbers(6, 2, P2), 2);
}

/// Control: the targeted opponent controls more creatures, so there is no
/// excess and no damage (CR 107.1b).
#[test]
fn superior_numbers_deals_nothing_without_an_excess() {
    assert_eq!(superior_numbers(2, 5, P1), 0);
}
