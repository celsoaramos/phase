//! Coverage block jog18 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Psychotic Episode {1}{B}{B} Sorcery, verbatim Scryfall Oracle text (the
/// madness reminder text is left out).
const PSYCHOTIC_EPISODE: &str = "Target player reveals their hand and the top card of their \
library. You choose a card revealed this way. That player puts the chosen card on the bottom \
of their library.\nMadness {1}{B}";

struct Episode {
    runner: GameRunner,
    episode: ObjectId,
    /// P1's hand.
    hand_bolt: ObjectId,
    hand_bear: ObjectId,
    /// P1's library, top first: the top card, then a card below it.
    library_top: ObjectId,
    library_second: ObjectId,
    /// P0's own hand and library top: never offered.
    own_hand: ObjectId,
    own_top: ObjectId,
}

fn episode() -> Episode {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let library_second = sc.add_card_to_library_top(P1, "Their Second");
    let library_top = sc.add_card_to_library_top(P1, "Their Top");
    let hand_bolt = sc.add_card_to_hand(P1, "Their Bolt");
    let hand_bear = sc.add_card_to_hand(P1, "Their Bear");
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    let own_top = sc.add_card_to_library_top(P0, "My Top");
    let own_hand = sc.add_card_to_hand(P0, "My Card");
    let episode = sc
        .add_spell_to_hand_from_oracle(P0, "Psychotic Episode", true, PSYCHOTIC_EPISODE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Episode {
        runner: sc.build(),
        episode,
        hand_bolt,
        hand_bear,
        library_top,
        library_second,
        own_hand,
        own_top,
    }
}

/// Casts Psychotic Episode targeting P1, picks `pick` at the choice, and plays
/// the spell out. Returns the cards the choice offered.
fn cast_episode(e: &mut Episode, pick: ObjectId) -> Vec<ObjectId> {
    let card_id = e.runner.state().objects[&e.episode].card_id;
    act(
        &mut e.runner,
        GameAction::CastSpell {
            object_id: e.episode,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = None;
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut e.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                count,
                up_to,
                ..
            } => {
                assert_eq!(player, P0, "the caster chooses the card");
                assert_eq!(count, 1, "one card is chosen");
                assert!(!up_to, "the choice is mandatory");
                offered = Some(cards);
                act(&mut e.runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if e.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut e.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    assert!(e.runner.state().stack.is_empty(), "the spell resolved");
    offered.expect("the spell asked which revealed card to choose")
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort();
    ids
}

fn library_bottom(runner: &GameRunner, player: usize) -> ObjectId {
    *runner.state().players[player]
        .library
        .last()
        .expect("the library is not empty")
}

/// CR 701.20a + CR 608.2d: the target player reveals their hand and their
/// library's top card; the caster chooses among exactly those cards, and the
/// chosen hand card goes to the bottom of that player's library.
#[test]
fn psychotic_episode_puts_a_chosen_hand_card_on_the_bottom() {
    let mut e = episode();
    let pick = e.hand_bear;
    let offered = cast_episode(&mut e, pick);
    assert_eq!(
        sorted(offered),
        sorted(vec![e.hand_bolt, e.hand_bear, e.library_top]),
        "the choice offers P1's hand and P1's library top only"
    );
    let runner = &e.runner;
    assert_eq!(runner.state().objects[&e.hand_bear].zone, Zone::Library);
    assert_eq!(library_bottom(runner, 1), e.hand_bear);
    assert_eq!(runner.state().objects[&e.hand_bolt].zone, Zone::Hand);
    assert_eq!(
        runner.state().players[1].library.front(),
        Some(&e.library_top),
        "the revealed top card stays on top"
    );
    // P0's own cards are untouched.
    assert_eq!(runner.state().objects[&e.own_hand].zone, Zone::Hand);
    assert_eq!(runner.state().players[0].library.front(), Some(&e.own_top));
}

/// CR 701.20a + CR 401.2: choosing the revealed top card moves it to the
/// bottom of the same library; the card below it becomes the new top.
#[test]
fn psychotic_episode_moves_the_chosen_top_card_to_the_bottom() {
    let mut e = episode();
    let pick = e.library_top;
    cast_episode(&mut e, pick);
    let runner = &e.runner;
    assert_eq!(library_bottom(runner, 1), e.library_top);
    assert_eq!(
        runner.state().players[1].library.front(),
        Some(&e.library_second)
    );
    assert_eq!(runner.state().objects[&e.hand_bolt].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&e.hand_bear].zone, Zone::Hand);
}

/// Control: a card below the top was never revealed, and the caster's own
/// cards were never revealed, so none can be chosen.
#[test]
fn psychotic_episode_refuses_unrevealed_cards() {
    let mut e = episode();
    let card_id = e.runner.state().objects[&e.episode].card_id;
    act(
        &mut e.runner,
        GameAction::CastSpell {
            object_id: e.episode,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut e.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseFromZoneChoice { .. } => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut e.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    for unrevealed in [e.library_second, e.own_hand, e.own_top] {
        let result = e.runner.act(GameAction::SelectCards {
            cards: vec![unrevealed],
        });
        assert!(
            result.is_err()
                || matches!(
                    e.runner.state().waiting_for,
                    WaitingFor::ChooseFromZoneChoice { .. }
                ),
            "an unrevealed card cannot be chosen"
        );
    }
    assert_eq!(
        e.runner.state().players[1].library.get(1),
        Some(&e.library_second),
        "the unrevealed card did not move"
    );
}
