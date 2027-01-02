//! CR 608.2c + CR 608.2d + CR 110.2a: Dubious Challenge — "Look at the top ten
//! cards of your library, exile up to two creature cards from among them, then
//! shuffle. Target opponent may choose one of the exiled cards and put it onto
//! the battlefield under their control. Put the rest onto the battlefield under
//! your control."

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const DUBIOUS: &str = "Look at the top ten cards of your library, exile up to two creature cards from among them, then shuffle. Target opponent may choose one of the exiled cards and put it onto the battlefield under their control. Put the rest onto the battlefield under your control.";

const THIRD: PlayerId = PlayerId(2);

struct Outcome {
    runner: GameRunner,
    bears: [ObjectId; 2],
    /// The opponent's offer: who was asked and which cards.
    offer: Option<(PlayerId, Vec<ObjectId>)>,
}

/// P0's top ten cards hold two creature cards. P0 exiles `exile` of them
/// (indexes into the bears), targets the third player, who picks `pick`
/// (an index into the bears, or none to decline).
fn dubious(exile: &[usize], pick: Option<usize>) -> Outcome {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..10 {
        scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let bear_b = scenario
        .add_creature_to_library_top(P0, "Bear B", 2, 2)
        .id();
    let bear_a = scenario
        .add_creature_to_library_top(P0, "Bear A", 3, 3)
        .id();
    let bears = [bear_a, bear_b];
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dubious Challenge", false, DUBIOUS)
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
    let mut offer = None;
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
            WaitingFor::DigChoice { player, cards, .. } => {
                assert_eq!(*player, P0);
                assert!(cards.contains(&bear_a) && cards.contains(&bear_b));
                GameAction::SelectCards {
                    cards: exile.iter().map(|&i| bears[i]).collect(),
                }
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                offer = Some((*player, cards.clone()));
                GameAction::SelectCards {
                    cards: pick.map(|i| bears[i]).into_iter().collect(),
                }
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
        bears,
        offer,
    }
}

fn placed(outcome: &Outcome, index: usize) -> (Zone, PlayerId) {
    let object = &outcome.runner.state().objects[&outcome.bears[index]];
    (object.zone, object.controller)
}

/// The targeted opponent takes one exiled creature under their control; the
/// other enters under yours.
#[test]
fn dubious_challenge_splits_the_exiled_creatures_between_the_players() {
    let outcome = dubious(&[0, 1], Some(1));
    let (chooser, offered) = outcome.offer.clone().expect("the opponent was offered");
    assert_eq!(chooser, THIRD, "the targeted opponent chooses");
    assert_eq!(offered.len(), 2);
    assert_eq!(placed(&outcome, 1), (Zone::Battlefield, THIRD));
    assert_eq!(placed(&outcome, 0), (Zone::Battlefield, P0));
    assert!(
        outcome
            .runner
            .state()
            .battlefield
            .iter()
            .all(|id| outcome.runner.state().objects[id].controller != P1),
        "the untargeted opponent gets nothing"
    );
}

/// CR 608.2d: the opponent may decline; then both enter under your control.
#[test]
fn dubious_challenge_gives_you_both_when_the_opponent_declines() {
    let outcome = dubious(&[0, 1], None);
    assert_eq!(outcome.offer.as_ref().map(|(p, _)| *p), Some(THIRD));
    assert_eq!(placed(&outcome, 0), (Zone::Battlefield, P0));
    assert_eq!(placed(&outcome, 1), (Zone::Battlefield, P0));
}

/// With one card exiled and taken by the opponent, nothing is left for you.
#[test]
fn dubious_challenge_with_one_exiled_card_taken_leaves_you_nothing() {
    let outcome = dubious(&[0], Some(0));
    assert_eq!(placed(&outcome, 0), (Zone::Battlefield, THIRD));
    assert_eq!(
        placed(&outcome, 1).0,
        Zone::Library,
        "the unexiled card stays"
    );
}

/// Control: exiling nothing offers nothing and puts nothing onto the battlefield.
#[test]
fn dubious_challenge_exiling_nothing_puts_nothing_onto_the_battlefield() {
    let outcome = dubious(&[], None);
    assert_eq!(placed(&outcome, 0).0, Zone::Library);
    assert_eq!(placed(&outcome, 1).0, Zone::Library);
    assert!(outcome.runner.state().battlefield.is_empty());
}
