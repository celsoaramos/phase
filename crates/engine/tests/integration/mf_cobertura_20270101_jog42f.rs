//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: um oponente-alvo
//! adivinha se há carta com o nome escolhido na sua mão; se você revelar e ele
//! errar, você compra, jogado pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const LIARS_PENDULUM: &str = "{2}, {T}: Choose a card name. Target opponent guesses whether a card with that name is in your hand. You may reveal your hand. If you do and your opponent guessed wrong, draw a card.";

struct Table {
    runner: GameRunner,
    pendulum: ObjectId,
}

/// Three players. P0 controls Liar's Pendulum with two mana floating, holds "Spark
/// Card", and has a three-card library.
fn table() -> Table {
    let mut sc = GameScenario::new_n_player(3, 13);
    sc.at_phase(Phase::PreCombatMain);
    let pendulum = sc
        .add_artifact_from_oracle(P0, "Liar's Pendulum", LIARS_PENDULUM)
        .id();
    sc.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    sc.add_card_to_hand(P0, "Spark Card");
    for name in ["Lib A", "Lib B", "Lib C"] {
        sc.add_card_to_library_top(P0, name);
    }
    let mut runner = sc.build();
    // CR 201.4: a chosen name must name a card in the Oracle reference; the
    // test's names stand in for that reference here.
    runner.state_mut().all_card_names = ["Spark Card", "Absent Card", "Lib A"]
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .into();
    Table { runner, pendulum }
}

/// What the activation asked and did.
#[derive(Debug)]
struct Outcome {
    guesser: Option<PlayerId>,
    options: Vec<String>,
    drew: bool,
}

/// Activates the Pendulum targeting `opponent`, names `name`, lets the guesser
/// answer `guess` (an index into the offered answers) and reveals or not.
fn play(t: &mut Table, opponent: PlayerId, name: &str, guess: usize, reveal: bool) -> Outcome {
    let library = hand_or_library(t, Zone::Library);
    t.runner
        .act(GameAction::ActivateAbility {
            source_id: t.pendulum,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Pendulum can be activated");
    let mut guesser = None;
    let mut options = Vec::new();
    for _ in 0..40 {
        let action = match t.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(opponent)),
                }
            }
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(player, P0);
                GameAction::ChooseOption {
                    choice: name.to_string(),
                }
            }
            WaitingFor::OpponentGuess {
                player,
                options: offered,
                ..
            } => {
                guesser = Some(player);
                options = offered.clone();
                GameAction::ChooseOption {
                    choice: offered[guess].clone(),
                }
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0);
                GameAction::DecideOptionalEffect { accept: reveal }
            }
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                GameAction::PassPriority
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        t.runner.act(action).expect("a legal answer");
    }
    Outcome {
        guesser,
        options,
        drew: hand_or_library(t, Zone::Library) + 1 == library,
    }
}

fn hand_or_library(t: &Table, zone: Zone) -> usize {
    t.runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == zone)
        .count()
}

/// CR 608.2d + CR 608.2c: the card is in P0's hand, the opponent guesses it
/// is not, and P0 reveals — the guess was wrong, so P0 draws.
#[test]
fn liars_pendulum_draws_when_the_opponent_guessed_wrong_and_you_reveal() {
    let mut t = table();
    let out = play(&mut t, P1, "Spark Card", 1, true);
    assert_eq!(out.guesser, Some(P1), "{out:?}");
    assert_eq!(out.options.len(), 2);
    assert!(out.drew, "{out:?}");
}

/// CR 608.2d: a right guess draws nothing, even after the reveal.
#[test]
fn liars_pendulum_draws_nothing_after_a_right_guess() {
    let mut t = table();
    let out = play(&mut t, P1, "Spark Card", 0, true);
    assert!(!out.drew, "{out:?}");
    // The name is absent from P0's hand: guessing "not there" is right.
    let mut t = table();
    let out = play(&mut t, P1, "Absent Card", 1, true);
    assert!(!out.drew, "{out:?}");
}

/// CR 608.2c: "If you do" — without the reveal a wrong guess draws nothing.
#[test]
fn liars_pendulum_draws_nothing_without_the_reveal() {
    let mut t = table();
    let out = play(&mut t, P1, "Spark Card", 1, false);
    assert!(!out.drew, "{out:?}");
}

/// CR 115.1: the targeted opponent guesses, not the other one; a wrong guess
/// that the card is there draws as well.
#[test]
fn liars_pendulum_asks_only_the_targeted_opponent() {
    let mut t = table();
    let out = play(&mut t, P2, "Absent Card", 0, true);
    assert_eq!(out.guesser, Some(P2));
    assert!(out.drew, "{out:?}");
}
