//! Cartas da fila de cobertura do motor (rodada mec11 de 20/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------- Matter Reshaper

const MATTER_RESHAPER: &str = "When this creature dies, reveal the top card of your library. You may put that card onto the battlefield if it's a permanent card with mana value 3 or less. Otherwise, put that card into your hand.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// What sits on top of P0's library when Matter Reshaper dies.
enum RevealedTop {
    Creature { mana_value: u32 },
    Instant,
}

/// P0 controls a 3/2 Matter Reshaper and a free Shock; `top` is P0's top
/// library card. Both players keep spare library cards.
fn reshaper_board(top: RevealedTop) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let revealed = match top {
        RevealedTop::Creature { mana_value } => sc
            .add_creature_to_library_top(P0, "Revealed Creature", 2, 2)
            .with_mana_cost(ManaCost::generic(mana_value))
            .id(),
        RevealedTop::Instant => sc
            .add_spell_to_library_top(P0, "Revealed Instant", true)
            .with_mana_cost(ManaCost::generic(1))
            .id(),
    };
    let reshaper = sc
        .add_creature(P0, "Matter Reshaper", 3, 2)
        .from_oracle_text(MATTER_RESHAPER)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    (sc.build(), reshaper, shock, revealed)
}

/// Shocks the Reshaper and resolves its dies trigger, answering the "you
/// may" with `accept`. Returns how many times the choice was offered.
fn kill_reshaper(
    runner: &mut GameRunner,
    reshaper: ObjectId,
    shock: ObjectId,
    accept: bool,
) -> usize {
    runner.cast(shock).target_object(reshaper).commit();
    let mut offered = 0;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0);
                offered += 1;
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("answer the may");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&reshaper].zone, Zone::Graveyard);
    offered
}

/// CR 608.2c + CR 110.4a: a revealed permanent card with mana value 3 may
/// be put onto the battlefield.
#[test]
fn matter_reshaper_puts_a_cheap_permanent_onto_the_battlefield() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 3 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 1);
    let card = &runner.state().objects[&revealed];
    assert_eq!(card.zone, Zone::Battlefield);
    assert_eq!(card.controller, P0);
}

/// Ruling: a card that isn't put onto the battlefield for any reason goes
/// to the hand, so declining the cheap permanent still draws it.
#[test]
fn matter_reshaper_declined_cheap_permanent_goes_to_hand() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 3 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, false), 1);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}

/// Control: a mana value 4 permanent fails the gate and goes to the hand
/// without being offered.
#[test]
fn matter_reshaper_sends_an_expensive_permanent_to_hand() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 4 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 0);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}

/// Control: an instant is not a permanent card (CR 110.4a), so it goes to
/// the hand even at mana value 1.
#[test]
fn matter_reshaper_sends_a_nonpermanent_card_to_hand() {
    let (mut runner, reshaper, shock, revealed) = reshaper_board(RevealedTop::Instant);
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 0);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}
