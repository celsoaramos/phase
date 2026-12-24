//! Coverage block jog16 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Eladamri, Korvecdal {1}{G}{G} Legendary Creature — Elf Warrior, verbatim
/// Scryfall Oracle text.
const ELADAMRI: &str = "You may look at the top card of your library any time.\nYou may cast \
creature spells from the top of your library.\n{G}, {T}, Tap two untapped creatures you \
control: Reveal a card from your hand or the top card of your library. If you reveal a \
creature card this way, put it onto the battlefield. Activate only during your turn.";

struct Eladamri {
    runner: GameRunner,
    eladamri: ObjectId,
    helpers: [ObjectId; 2],
    /// Top card of P0's library: a creature.
    top_wolf: ObjectId,
    /// Second card of P0's library: a creature that is not on top.
    second_bear: ObjectId,
    /// P0's hand: a creature and a land.
    hand_elf: ObjectId,
    hand_forest: ObjectId,
}

fn eladamri() -> Eladamri {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Card"; 4]);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    let second_bear = sc
        .add_creature_to_library_top(P0, "Library Bear", 2, 2)
        .id();
    let top_wolf = sc
        .add_creature_to_library_top(P0, "Library Wolf", 3, 3)
        .id();
    let hand_elf = sc.add_creature_to_hand(P0, "Hand Elf", 1, 1).id();
    let hand_forest = sc.add_land_to_hand(P0, "Forest").id();
    let eladamri = sc
        .add_creature(P0, "Eladamri, Korvecdal", 3, 2)
        .from_oracle_text(ELADAMRI)
        .id();
    let helpers = [
        sc.add_creature(P0, "Helper One", 1, 1).id(),
        sc.add_creature(P0, "Helper Two", 1, 1).id(),
    ];
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![])],
    );
    Eladamri {
        runner: sc.build(),
        eladamri,
        helpers,
        top_wolf,
        second_bear,
        hand_elf,
        hand_forest,
    }
}

/// Activates Eladamri, pays the tap-two-creatures cost with the helpers, and
/// plays the ability out, picking `pick` at the reveal choice. Returns the cards
/// that choice offered.
fn activate_and_reveal(e: &mut Eladamri, pick: ObjectId) -> Vec<ObjectId> {
    act(
        &mut e.runner,
        GameAction::ActivateAbility {
            source_id: e.eladamri,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let mut offered = None;
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "Eladamri's controller picks the card");
                offered = Some(cards);
                act(&mut e.runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if e.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut e.runner, GameAction::PassPriority),
            other => {
                let name = other.variant_name();
                e.runner
                    .act(GameAction::SelectCards {
                        cards: e.helpers.to_vec(),
                    })
                    .unwrap_or_else(|err| panic!("tap the helpers at {name}: {err:?}"));
            }
        }
    }
    let offered = offered.expect("the ability asked which card to reveal");
    assert!(e.runner.state().stack.is_empty(), "the ability resolved");
    offered
}

/// CR 701.20a + CR 401.2 + CR 608.2d: the choice offers every card in hand and
/// the library's top card, never a card below it; the creature on top is
/// revealed and put onto the battlefield, and the cost tapped both helpers.
#[test]
fn eladamri_puts_the_revealed_top_creature_onto_the_battlefield() {
    let mut e = eladamri();
    let pick = e.top_wolf;
    let offered = activate_and_reveal(&mut e, pick);
    let mut sorted = offered.clone();
    sorted.sort();
    let mut expected = vec![e.top_wolf, e.hand_elf, e.hand_forest];
    expected.sort();
    assert_eq!(sorted, expected, "hand cards and the top card only");
    assert!(
        !offered.contains(&e.second_bear),
        "the second card is not offered"
    );
    let state = e.runner.state();
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Battlefield);
    assert_eq!(state.objects[&e.second_bear].zone, Zone::Library);
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Hand);
    assert!(e.helpers.iter().all(|id| state.objects[id].tapped));
    assert!(state.objects[&e.eladamri].tapped);
}

/// CR 701.20a: a creature card from hand is revealed and put onto the
/// battlefield; the library is untouched.
#[test]
fn eladamri_puts_a_revealed_hand_creature_onto_the_battlefield() {
    let mut e = eladamri();
    let pick = e.hand_elf;
    activate_and_reveal(&mut e, pick);
    let state = e.runner.state();
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Battlefield);
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Library);
    assert_eq!(state.library_of(P0).front(), Some(&e.top_wolf));
}

/// Control (CR 608.2c): revealing a land puts nothing onto the battlefield;
/// the land stays in hand and the top creature stays on top.
#[test]
fn eladamri_revealing_a_noncreature_moves_nothing() {
    let mut e = eladamri();
    let pick = e.hand_forest;
    activate_and_reveal(&mut e, pick);
    let state = e.runner.state();
    assert_eq!(state.objects[&e.hand_forest].zone, Zone::Hand);
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Library);
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Hand);
}

/// Control (CR 401.2): the creature below the top card is not a legal pick.
#[test]
fn eladamri_refuses_a_card_below_the_top() {
    let mut e = eladamri();
    act(
        &mut e.runner,
        GameAction::ActivateAbility {
            source_id: e.eladamri,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { .. } => break,
            WaitingFor::Priority { .. } => act(&mut e.runner, GameAction::PassPriority),
            _ => act(
                &mut e.runner,
                GameAction::SelectCards {
                    cards: e.helpers.to_vec(),
                },
            ),
        }
    }
    assert!(
        matches!(
            e.runner.state().waiting_for,
            WaitingFor::ChooseFromZoneChoice { .. }
        ),
        "the reveal choice is pending"
    );
    let refused = e
        .runner
        .act(GameAction::SelectCards {
            cards: vec![e.second_bear],
        })
        .is_err();
    assert!(refused, "the second card of the library cannot be revealed");
    assert_eq!(e.runner.state().objects[&e.second_bear].zone, Zone::Library);
    let _ = P1;
}
