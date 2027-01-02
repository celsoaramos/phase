//! CR 701.9a + CR 608.2c: Nebuchadnezzar — "{X}, {T}: Choose a card name.
//! Target opponent reveals X cards at random from their hand. Then that player
//! discards all cards with that name revealed this way. Activate only during
//! your turn."
//!
//! Only revealed cards with the chosen name are discarded: an unrevealed copy
//! of that name, and a revealed card with another name, stay in the hand. The
//! third player in the game is untouched.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const NEBUCHADNEZZAR: &str = "{X}, {T}: Choose a card name. Target opponent reveals X cards at random from their hand. Then that player discards all cards with that name revealed this way. Activate only during your turn.";

const THIRD: PlayerId = PlayerId(2);
const BOLT: &str = "Lightning Bolt";
const GROWTH: &str = "Giant Growth";

struct Table {
    runner: GameRunner,
    hand: Vec<ObjectId>,
    third_hand: Vec<ObjectId>,
}

/// P0 activates Nebuchadnezzar for `x` at P1, whose hand holds `names`, and
/// names `named`.
fn activate(x: u32, names: &[&str], named: &str) -> Table {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let source = scenario
        .add_creature_from_oracle(P0, "Nebuchadnezzar", 3, 3, NEBUCHADNEZZAR)
        .as_legendary()
        .id();
    for _ in 0..x {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    let hand: Vec<ObjectId> = names
        .iter()
        .map(|name| scenario.add_card_to_hand(P1, name))
        .collect();
    let third_hand = vec![scenario.add_card_to_hand(THIRD, BOLT)];
    let mut runner = scenario.build();
    runner.state_mut().all_card_names =
        std::sync::Arc::from([BOLT.to_string(), GROWTH.to_string()]);
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability can be activated on its controller's turn");
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(P1)),
            },
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(*player, P0, "the controller names the card");
                GameAction::ChooseOption {
                    choice: named.to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    assert!(runner.state().stack.is_empty(), "the ability resolved");
    Table {
        runner,
        hand,
        third_hand,
    }
}

fn zone(table: &Table, id: ObjectId) -> Zone {
    table.runner.state().objects[&id].zone
}

fn third_untouched(table: &Table) {
    for &id in &table.third_hand {
        assert_eq!(
            zone(table, id),
            Zone::Hand,
            "the third player keeps their hand"
        );
    }
}

/// The whole hand is revealed: both cards with the chosen name are
/// discarded, the card with another name stays.
#[test]
fn nebuchadnezzar_discards_every_revealed_card_with_the_chosen_name() {
    let table = activate(3, &[BOLT, BOLT, GROWTH], BOLT);
    assert_eq!(zone(&table, table.hand[0]), Zone::Graveyard);
    assert_eq!(zone(&table, table.hand[1]), Zone::Graveyard);
    assert_eq!(
        zone(&table, table.hand[2]),
        Zone::Hand,
        "a revealed card with another name stays"
    );
    third_untouched(&table);
}

/// Only one of two copies is revealed: the unrevealed copy stays.
#[test]
fn nebuchadnezzar_keeps_an_unrevealed_copy_of_the_name() {
    let table = activate(1, &[BOLT, BOLT], BOLT);
    let discarded = table
        .hand
        .iter()
        .filter(|&&id| zone(&table, id) == Zone::Graveyard)
        .count();
    assert_eq!(discarded, 1, "exactly the one revealed copy is discarded");
    third_untouched(&table);
}

/// Control: a name no revealed card has discards nothing.
#[test]
fn nebuchadnezzar_discards_nothing_for_an_unrevealed_name() {
    let table = activate(2, &[GROWTH, GROWTH], BOLT);
    for &id in &table.hand {
        assert_eq!(zone(&table, id), Zone::Hand, "nothing matches the name");
    }
    third_untouched(&table);
}
