//! CR 701.20a + CR 120.3 + CR 202.3: Friendly Fire — "Target creature's
//! controller reveals a card at random from their hand. Friendly Fire deals
//! damage to that creature and that player equal to the revealed card's mana
//! value." Both the creature and its controller take damage equal to the
//! revealed card's mana value.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const FRIENDLY_FIRE: &str = "Target creature's controller reveals a card at random from their hand. Friendly Fire deals damage to that creature and that player equal to the revealed card's mana value.";

/// Three players. P1 controls a 1/6 and holds one card of mana value
/// `revealed_mv`; P0 casts Friendly Fire at the 1/6. Returns the runner and the
/// creature's id.
fn friendly_fire(revealed_mv: u32) -> (GameRunner, engine::types::identifiers::ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let wall = sc.add_creature(P1, "Tall Wall", 1, 6).id();
    sc.add_spell_to_hand_from_oracle(P1, "Hand Card", false, "Draw a card.")
        .with_mana_cost(ManaCost::generic(revealed_mv));
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Friendly Fire", true, FRIENDLY_FIRE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_object(wall).commit();
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            break;
        }
        assert!(
            matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
            "unexpected prompt {:?}",
            runner.state().waiting_for
        );
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert!(runner.state().stack.is_empty(), "Friendly Fire resolved");
    (runner, wall)
}

/// A revealed three-drop: 3 damage to the creature and 3 to its controller;
/// the caster and the other opponent are untouched.
#[test]
fn friendly_fire_damages_the_creature_and_its_controller() {
    let (runner, wall) = friendly_fire(3);
    assert_eq!(runner.state().objects[&wall].damage_marked, 3);
    assert_eq!(runner.life(P1), 17);
    assert_eq!(runner.life(P0), 20);
    assert_eq!(runner.life(P2), 20);
}

/// Control: a revealed card with mana value 0 deals no damage to either.
#[test]
fn friendly_fire_with_a_zero_mana_value_reveal_deals_nothing() {
    let (runner, wall) = friendly_fire(0);
    assert_eq!(runner.state().objects[&wall].damage_marked, 0);
    assert_eq!(runner.life(P1), 20);
}
