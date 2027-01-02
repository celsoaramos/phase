//! CR 608.2d + CR 701.20a: Covenant of Minds — "Reveal the top three cards of
//! your library. Target opponent may choose to put those cards into your hand.
//! If they don't, put those cards into your graveyard and draw five cards."

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const COVENANT: &str = "Reveal the top three cards of your library. Target opponent may choose to put those cards into your hand. If they don't, put those cards into your graveyard and draw five cards.";

const THIRD: PlayerId = PlayerId(2);

struct Outcome {
    runner: GameRunner,
    revealed: Vec<ObjectId>,
    /// The players asked the optional choice.
    deciders: Vec<PlayerId>,
    hand_before: usize,
}

/// P0 casts Covenant of Minds targeting the third player, who accepts or not.
fn covenant(accept: bool) -> Outcome {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..8 {
        scenario.add_card_to_library_top(P0, &format!("Deep {i}"));
    }
    let revealed: Vec<ObjectId> = (0..3)
        .map(|i| scenario.add_card_to_library_top(P0, &format!("Top {i}")))
        .collect();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Covenant of Minds", false, COVENANT)
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len() - 1;
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    let mut deciders = Vec::new();
    for _ in 0..60 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { selection, .. } => {
                assert_eq!(
                    selection.current_legal_targets,
                    [TargetRef::Player(P1), TargetRef::Player(THIRD)],
                    "only opponents can be targeted"
                );
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(THIRD)),
                }
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                deciders.push(*player);
                GameAction::DecideOptionalEffect { accept }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    assert!(runner.state().stack.is_empty(), "the spell resolved");
    Outcome {
        runner,
        revealed,
        deciders,
        hand_before,
    }
}

fn zones(outcome: &Outcome) -> Vec<Zone> {
    outcome
        .revealed
        .iter()
        .map(|id| outcome.runner.state().objects[id].zone)
        .collect()
}

/// The targeted opponent accepts: the three revealed cards go to your hand
/// and you draw nothing.
#[test]
fn covenant_of_minds_accepted_puts_the_revealed_cards_into_your_hand() {
    let outcome = covenant(true);
    assert_eq!(
        outcome.deciders,
        vec![THIRD],
        "only the targeted opponent decides"
    );
    assert_eq!(zones(&outcome), vec![Zone::Hand; 3]);
    assert!(outcome
        .revealed
        .iter()
        .all(|id| outcome.runner.state().objects[id].owner == P0));
    assert_eq!(
        outcome.runner.state().players[0].hand.len(),
        outcome.hand_before + 3,
        "no extra cards were drawn"
    );
}

/// Control: the opponent declines: the revealed cards go to your graveyard
/// and you draw five other cards.
#[test]
fn covenant_of_minds_declined_mills_the_revealed_cards_and_draws_five() {
    let outcome = covenant(false);
    assert_eq!(outcome.deciders, vec![THIRD]);
    assert_eq!(zones(&outcome), vec![Zone::Graveyard; 3]);
    assert_eq!(
        outcome.runner.state().players[0].hand.len(),
        outcome.hand_before + 5
    );
    assert_eq!(outcome.runner.state().players[0].library.len(), 3);
    assert_eq!(
        outcome.runner.state().players[2].hand.len(),
        outcome.runner.state().players[1].hand.len(),
        "the opponents' hands are untouched"
    );
}
