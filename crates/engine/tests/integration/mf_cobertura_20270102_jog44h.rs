//! CR 701.20e + CR 401.4: Stunted Growth — "Target player chooses three cards
//! from their hand and puts them on top of their library in any order." The
//! targeted player picks which three of their own cards move, and those three
//! become the top of that player's library.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use std::collections::BTreeSet;

const P2: PlayerId = PlayerId(2);

const STUNTED_GROWTH: &str =
    "Target player chooses three cards from their hand and puts them on top of their library in any order.";

/// Three players. P2 holds `p2_hand` cards over a two-card library; P1 holds
/// two cards. P0 casts Stunted Growth at P2, and P2 picks the first three of
/// their hand cards (or all of them, when fewer). Returns the runner, P2's
/// hand before the spell, the cards P2 picked and whether a pick was asked of
/// P2.
fn stunted_growth(p2_hand: usize) -> (GameRunner, Vec<ObjectId>, Vec<ObjectId>, bool) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P2, &["Old Top", "Old Second"]);
    let hand: Vec<ObjectId> = (0..p2_hand)
        .map(|i| {
            sc.add_spell_to_hand_from_oracle(P2, &format!("Card {i}"), false, "Draw a card.")
                .id()
        })
        .collect();
    sc.add_spell_to_hand_from_oracle(P1, "Bystander A", false, "Draw a card.");
    sc.add_spell_to_hand_from_oracle(P1, "Bystander B", false, "Draw a card.");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Stunted Growth", true, STUNTED_GROWTH)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_player(P2).commit();
    let mut picked = Vec::new();
    let mut asked = false;
    for _ in 0..30 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P2, "the targeted player chooses");
                assert!(
                    cards.iter().all(|c| hand.contains(c)),
                    "only P2's hand cards are offered"
                );
                assert_eq!(count, p2_hand.min(3));
                asked = true;
                picked = hand.iter().copied().take(count).collect();
                runner
                    .act(GameAction::SelectCards {
                        cards: picked.clone(),
                    })
                    .expect("select");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "Stunted Growth resolved");
    (runner, hand, picked, asked)
}

fn hand_size(runner: &GameRunner, seat: PlayerId) -> usize {
    runner.state().players[seat.0 as usize].hand.len()
}

/// P2 picks three of five cards: those three are the top of P2's library over
/// the old top, the other two stay in hand, and P1's hand is untouched.
#[test]
fn stunted_growth_puts_the_targeted_players_three_chosen_cards_on_top() {
    let (runner, hand, picked, asked) = stunted_growth(5);
    assert!(asked, "P2 is asked which cards");
    let library = runner.state().library_of(P2);
    let top: BTreeSet<ObjectId> = library.iter().copied().take(3).collect();
    assert_eq!(top, picked.iter().copied().collect::<BTreeSet<_>>());
    assert_eq!(library.len(), 5);
    assert_eq!(hand_size(&runner, P2), 2);
    for kept in &hand[3..] {
        assert!(runner.state().players[P2.0 as usize].hand.contains(kept));
    }
    assert_eq!(hand_size(&runner, P1), 2);
    assert_eq!(runner.state().library_of(P1).len(), 0);
}

/// Control: with only two cards in hand, P2 puts both on top and nothing else
/// moves.
#[test]
fn stunted_growth_with_two_cards_in_hand_puts_both_on_top() {
    let (runner, hand, _, _) = stunted_growth(2);
    let library = runner.state().library_of(P2);
    let top: BTreeSet<ObjectId> = library.iter().copied().take(2).collect();
    assert_eq!(top, hand.iter().copied().collect::<BTreeSet<_>>());
    assert_eq!(library.len(), 4);
    assert_eq!(hand_size(&runner, P2), 0);
    assert_eq!(hand_size(&runner, P1), 2);
}
