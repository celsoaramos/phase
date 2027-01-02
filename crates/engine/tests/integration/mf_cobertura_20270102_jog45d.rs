//! CR 701.9a + CR 701.20a + CR 608.2c: Fall (Rise // Fall) — "Target player
//! reveals two cards at random from their hand, then discards each nonland card
//! revealed this way." Only the revealed cards can be discarded, and of those
//! only the nonland ones.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const FALL: &str = "Target player reveals two cards at random from their hand, then discards each nonland card revealed this way.";

const THIRD: PlayerId = PlayerId(2);

/// The third player's hand holds `lands` land cards and `creatures` creature
/// cards; P1 holds one creature card. P0 casts Fall at the third player.
/// Returns the runner, the third player's cards (lands first) and P1's card.
fn cast_fall(lands: usize, creatures: usize) -> (GameRunner, Vec<ObjectId>, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let mut cards: Vec<ObjectId> = (0..lands)
        .map(|i| scenario.add_land_to_hand(THIRD, &format!("Land {i}")).id())
        .collect();
    cards.extend((0..creatures).map(|i| {
        scenario
            .add_creature_to_hand(THIRD, &format!("Bear {i}"), 2, 2)
            .id()
    }));
    let bystander = scenario.add_creature_to_hand(P1, "Quiet Ox", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Fall", false, FALL)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Player(THIRD)),
            })
            .expect("legal target");
    }
    for _ in 0..40 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => runner.act(GameAction::PassPriority).expect("pass"),
            other => panic!("unexpected prompt: {other:?}"),
        };
    }
    assert!(runner.state().stack.is_empty(), "Fall resolved");
    (runner, cards, bystander)
}

fn zones(runner: &GameRunner, cards: &[ObjectId]) -> Vec<Zone> {
    cards
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect()
}

/// A two-card hand is revealed whole: the nonland card is discarded and the
/// land stays, and the other opponent's hand is untouched.
#[test]
fn fall_discards_the_revealed_nonland_card_and_keeps_the_land() {
    let (runner, cards, bystander) = cast_fall(1, 1);
    assert_eq!(zones(&runner, &cards), [Zone::Hand, Zone::Graveyard]);
    assert_eq!(runner.state().objects[&bystander].zone, Zone::Hand);
}

/// Only two of three cards are revealed, so of three nonland cards exactly
/// two are discarded and the unrevealed one stays.
#[test]
fn fall_never_discards_a_card_it_did_not_reveal() {
    let (runner, cards, bystander) = cast_fall(0, 3);
    let zones = zones(&runner, &cards);
    let discarded = zones.iter().filter(|z| **z == Zone::Graveyard).count();
    let kept = zones.iter().filter(|z| **z == Zone::Hand).count();
    assert_eq!((discarded, kept), (2, 1), "{zones:?}");
    assert_eq!(runner.state().objects[&bystander].zone, Zone::Hand);
}

/// Control: revealed lands are never discarded.
#[test]
fn fall_discards_nothing_when_only_lands_are_revealed() {
    let (runner, cards, _) = cast_fall(3, 0);
    assert_eq!(zones(&runner, &cards), [Zone::Hand; 3]);
}

/// A one-card hand reveals that card, and it is discarded if it is nonland.
#[test]
fn fall_with_a_single_card_hand_discards_that_card() {
    let (runner, cards, _) = cast_fall(0, 1);
    assert_eq!(zones(&runner, &cards), [Zone::Graveyard]);
}
