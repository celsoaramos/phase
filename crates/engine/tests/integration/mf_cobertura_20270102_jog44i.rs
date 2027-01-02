//! CR 608.2d + CR 701.20a: Scrying Glass — "{3}, {T}: Choose a number greater
//! than 0 and a color. Target opponent reveals their hand. If that opponent
//! reveals exactly the chosen number of cards of the chosen color, you draw a
//! card." The activator makes both choices, then draws only when the count of
//! revealed cards of that color is exactly the number.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, ChoiceType, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const SCRYING_GLASS: &str = "{3}, {T}: Choose a number greater than 0 and a color. Target opponent reveals their hand. If that opponent reveals exactly the chosen number of cards of the chosen color, you draw a card.";

/// Three players. P2 holds two red cards and one green card; P1 holds one red
/// card. P0 activates Scrying Glass at P2, choosing `number` and `color`.
/// Returns the runner and P0's hand size before activating.
fn scrying_glass(number: &str, color: &str) -> (GameRunner, usize) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Lib A", "Lib B"]);
    let glass = sc
        .add_artifact_from_oracle(P0, "Scrying Glass", SCRYING_GLASS)
        .id();
    for (name, seat, card_color) in [
        ("Red One", P2, ManaColor::Red),
        ("Red Two", P2, ManaColor::Red),
        ("Green One", P2, ManaColor::Green),
        ("Red Bystander", P1, ManaColor::Red),
    ] {
        sc.add_spell_to_hand_from_oracle(seat, name, false, "Draw a card.")
            .with_color(vec![card_color]);
    }
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let hand_before = runner.state().players[0].hand.len();
    let index = runner.state().objects[&glass]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("Scrying Glass has an activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: glass,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate");
    let mut number_asked = false;
    let mut color_asked = false;
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && number_asked
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P2)),
                    })
                    .expect("target P2");
            }
            WaitingFor::ManaPayment { .. } | WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::NamedChoice {
                player,
                choice_type,
                ..
            } => {
                assert_eq!(player, P0, "the activator makes both choices");
                let choice = match choice_type {
                    ChoiceType::NumberRange { min, .. } => {
                        assert_eq!(min, 1, "a number greater than 0");
                        assert!(!color_asked, "the number is chosen first");
                        number_asked = true;
                        number
                    }
                    ChoiceType::Color { .. } => {
                        color_asked = true;
                        color
                    }
                    other => panic!("unexpected choice {other:?}"),
                };
                runner
                    .act(GameAction::ChooseOption {
                        choice: choice.to_string(),
                    })
                    .expect("answer the choice");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(number_asked && color_asked, "both choices were asked");
    assert!(runner.state().stack.is_empty(), "the ability resolved");
    (runner, hand_before)
}

/// Two red cards in P2's hand and the choice is two and red: P0 draws a card.
/// P1's red card is not counted.
#[test]
fn scrying_glass_draws_when_the_revealed_count_matches_exactly() {
    let (runner, before) = scrying_glass("2", "Red");
    assert_eq!(runner.state().players[0].hand.len(), before + 1);
}

/// Control: three is not exactly two red cards, so P0 draws nothing.
#[test]
fn scrying_glass_draws_nothing_when_the_count_is_not_exact() {
    let (runner, before) = scrying_glass("3", "Red");
    assert_eq!(runner.state().players[0].hand.len(), before);
}

/// Control: one green card and the choice is one and green: P0 draws. P2's red
/// cards do not count toward green.
#[test]
fn scrying_glass_counts_only_the_chosen_color() {
    let (runner, before) = scrying_glass("1", "Green");
    assert_eq!(runner.state().players[0].hand.len(), before + 1);
}
