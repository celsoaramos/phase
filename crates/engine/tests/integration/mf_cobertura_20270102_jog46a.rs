//! CR 608.2c + CR 404.3: Reviving Vapors — "Reveal the top three cards of
//! your library and put one of them into your hand. You gain life equal to that
//! card's mana value. Put all other cards revealed this way into your
//! graveyard."
//!
//! The remainder is its own instruction after the life gain. Two or more cards
//! that go into the same graveyard at once are arranged by their owner, the
//! caster here, in a three-player game; a lone card has no order to announce.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const REVIVING_VAPORS: &str = "Reveal the top three cards of your library and put one of them into your hand. You gain life equal to that card's mana value. Put all other cards revealed this way into your graveyard.";

const THIRD: PlayerId = PlayerId(2);

struct Table {
    runner: GameRunner,
    kept: ObjectId,
    others: Vec<ObjectId>,
}

/// P0 casts Reviving Vapors over a library whose top cards have the given mana
/// values (the first is the card kept), then keeps that card. Fewer than three
/// values make the library exactly that short.
fn cast_and_keep(mana_values: &[u32]) -> Table {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    // A card under the revealed ones, and cards in the opponents' libraries,
    // that must not move. With fewer than three revealed cards the library
    // holds only them, so "the top three" reveals exactly those.
    if mana_values.len() >= 3 {
        scenario.add_land_to_library_top(P0, "Forest");
    }
    scenario.add_land_to_library_top(P1, "Island");
    scenario.add_land_to_library_top(THIRD, "Swamp");
    let revealed: Vec<ObjectId> = mana_values
        .iter()
        .enumerate()
        .map(|(index, &value)| {
            scenario
                .add_creature_to_library_top(P0, &format!("Revealed {index}"), 1, 1)
                .with_mana_cost(ManaCost::generic(value))
                .id()
        })
        .collect();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Reviving Vapors", false, REVIVING_VAPORS)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let WaitingFor::DigChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "the reveal must offer its keep choice, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(
        cards.len(),
        revealed.len(),
        "every revealed card is offered"
    );
    let kept = revealed[0];
    runner
        .act(GameAction::SelectCards { cards: vec![kept] })
        .expect("keeping one revealed card is legal");
    Table {
        runner,
        kept,
        others: revealed[1..].to_vec(),
    }
}

fn graveyard(runner: &GameRunner, player: PlayerId) -> Vec<ObjectId> {
    runner.state().players[player.0 as usize]
        .graveyard
        .iter()
        .copied()
        .collect()
}

/// Answers the owner's arrangement prompt with `order` and checks the pile.
fn arrange(table: &mut Table, order: Vec<ObjectId>) {
    let WaitingFor::RevealUntilBottomOrder {
        player,
        cards,
        destination,
        ..
    } = table.runner.state().waiting_for.clone()
    else {
        panic!(
            "two cards going to the graveyard together are arranged by their owner, got {:?}",
            table.runner.state().waiting_for
        );
    };
    assert_eq!(player, P0, "the owner of the revealed cards arranges them");
    assert_eq!(destination, Zone::Graveyard);
    let mut offered = cards.clone();
    offered.sort();
    let mut expected = table.others.clone();
    expected.sort();
    assert_eq!(offered, expected, "exactly the unkept revealed cards");
    table
        .runner
        .act(GameAction::SelectCards { cards: order })
        .expect("a permutation of the pile is legal");
}

fn finished(table: &Table) {
    assert!(
        matches!(
            table.runner.state().waiting_for,
            WaitingFor::Priority { .. }
        ),
        "the spell finished resolving, got {:?}",
        table.runner.state().waiting_for
    );
    assert!(
        table.runner.state().stack.is_empty(),
        "the spell left the stack"
    );
    assert_eq!(
        table.runner.state().objects[&table.kept].zone,
        Zone::Hand,
        "the kept card is in its owner's hand"
    );
    for player in [P1, THIRD] {
        assert!(
            graveyard(&table.runner, player).is_empty(),
            "an opponent's graveyard is untouched"
        );
        assert_eq!(
            table.runner.state().players[player.0 as usize]
                .library
                .len(),
            1,
            "an opponent's library is untouched"
        );
    }
}

/// The life gain reads the kept card before the remainder moves; the owner's
/// announced order is the order the cards lie in the graveyard.
#[test]
fn reviving_vapors_owner_arranges_the_remainder_in_the_graveyard() {
    let mut table = cast_and_keep(&[4, 2, 1]);
    let life = table.runner.state().players[P0.0 as usize].life;
    assert_eq!(life, 24, "life rises by the kept card's mana value first");
    let (first, second) = (table.others[0], table.others[1]);
    arrange(&mut table, vec![first, second]);
    finished(&table);
    let pile = graveyard(&table.runner, P0);
    let position = |id| pile.iter().position(|&other| other == id).unwrap();
    assert!(
        position(second) < position(first),
        "the card announced first lies on top: {pile:?}"
    );
    assert_eq!(table.runner.state().players[P0.0 as usize].life, 24);
}

/// The opposite announcement gives the opposite order.
#[test]
fn reviving_vapors_honors_the_reverse_order() {
    let mut table = cast_and_keep(&[3, 2, 1]);
    let (first, second) = (table.others[0], table.others[1]);
    arrange(&mut table, vec![second, first]);
    finished(&table);
    let pile = graveyard(&table.runner, P0);
    let position = |id| pile.iter().position(|&other| other == id).unwrap();
    assert!(
        position(first) < position(second),
        "the card announced first lies on top: {pile:?}"
    );
    assert_eq!(table.runner.state().players[P0.0 as usize].life, 23);
}

/// An order that is not a permutation of the pile is refused.
#[test]
fn reviving_vapors_refuses_an_order_outside_the_pile() {
    let mut table = cast_and_keep(&[2, 2, 1]);
    let kept = table.kept;
    let first = table.others[0];
    let refused = table.runner.act(GameAction::SelectCards {
        cards: vec![first, kept],
    });
    assert!(refused.is_err(), "the kept card is not part of the pile");
}

/// Control: with two cards revealed, the lone other card goes straight into
/// the graveyard without an order to announce.
#[test]
fn reviving_vapors_puts_a_lone_remainder_card_away_without_a_prompt() {
    let table = cast_and_keep(&[5, 3]);
    finished(&table);
    assert_eq!(
        table.runner.state().objects[&table.others[0]].zone,
        Zone::Graveyard,
        "the other revealed card is put into the graveyard"
    );
    assert_eq!(table.runner.state().players[P0.0 as usize].life, 25);
}
