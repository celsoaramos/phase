//! CR 701.9a + CR 608.2d: Rakdos Augermage — "{T}: Reveal your hand and
//! discard a card of target opponent's choice. Then that player reveals their
//! hand and discards a card of your choice. Activate only as a sorcery." The
//! targeted opponent picks the card the activator discards; then that opponent
//! discards the card the activator picks. The other opponent is untouched.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const AUGERMAGE: &str = "{T}: Reveal your hand and discard a card of target opponent's choice. Then that player reveals their hand and discards a card of your choice. Activate only as a sorcery.";

struct Outcome {
    runner: GameRunner,
    /// Who was asked to pick from P0's hand, and who from the target's.
    first_chooser: Option<PlayerId>,
    second_chooser: Option<PlayerId>,
    /// The cards picked at each step.
    first_pick: Option<ObjectId>,
    second_pick: Option<ObjectId>,
}

/// Three players; P0 holds two cards, P1 two and P2 one. P0 activates the
/// Augermage at `target`. Each choice takes the last card offered.
fn augermage(target: PlayerId) -> Outcome {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let mage = sc
        .add_creature_from_oracle(P0, "Rakdos Augermage", 3, 2, AUGERMAGE)
        .id();
    for (seat, name) in [
        (P0, "Mine A"),
        (P0, "Mine B"),
        (P1, "Theirs A"),
        (P1, "Theirs B"),
        (P2, "Other A"),
    ] {
        sc.add_card_to_hand(seat, name);
    }
    let mut runner = sc.build();
    let index = runner.state().objects[&mage]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("Rakdos Augermage has an activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: mage,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate");
    let mut out = Outcome {
        runner,
        first_chooser: None,
        second_chooser: None,
        first_pick: None,
        second_pick: None,
    };
    for _ in 0..40 {
        let r = &mut out.runner;
        if r.state().stack.is_empty()
            && matches!(r.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match r.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                r.act(GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(target)),
                })
                .expect("target the opponent");
            }
            WaitingFor::Priority { .. } => {
                r.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert!(out.first_chooser.is_none(), "one pick from P0's hand");
                out.first_chooser = Some(player);
                let pick = *cards.last().expect("a card is offered");
                out.first_pick = Some(pick);
                r.act(GameAction::SelectCards { cards: vec![pick] })
                    .expect("choose from P0's hand");
            }
            WaitingFor::RevealChoice { player, cards, .. } => {
                assert!(
                    out.second_chooser.is_none(),
                    "one pick from the target's hand"
                );
                out.second_chooser = Some(player);
                let pick = *cards.last().expect("a card is offered");
                out.second_pick = Some(pick);
                r.act(GameAction::SelectCards { cards: vec![pick] })
                    .expect("choose from the target's hand");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(out.runner.state().stack.is_empty(), "the ability resolved");
    out
}

/// At P1: P1 picks the card P0 discards, then P0 picks the card P1 discards.
/// P2 keeps its hand.
#[test]
fn augermage_each_player_discards_the_card_the_other_chose() {
    let out = augermage(P1);
    let state = out.runner.state();
    assert_eq!(out.first_chooser, Some(P1), "the target opponent chooses");
    assert_eq!(out.second_chooser, Some(P0), "the activator chooses");
    let first = out.first_pick.expect("a card was picked from P0's hand");
    let second = out.second_pick.expect("a card was picked from P1's hand");
    assert_eq!(state.objects[&first].owner, P0);
    assert_eq!(state.objects[&first].zone, Zone::Graveyard);
    assert_eq!(state.objects[&second].owner, P1);
    assert_eq!(state.objects[&second].zone, Zone::Graveyard);
    assert_eq!(state.players[0].hand.len(), 1);
    assert_eq!(state.players[1].hand.len(), 1);
    assert_eq!(
        state.players[2].hand.len(),
        1,
        "the other opponent is untouched"
    );
}

/// Control: targeting P2 instead, P2 chooses and discards, and P1 keeps both
/// cards.
#[test]
fn augermage_at_the_other_opponent_leaves_the_first_untouched() {
    let out = augermage(P2);
    let state = out.runner.state();
    assert_eq!(out.first_chooser, Some(P2));
    assert_eq!(out.second_chooser, Some(P0));
    let second = out.second_pick.expect("a card was picked from P2's hand");
    assert_eq!(state.objects[&second].owner, P2);
    assert_eq!(state.objects[&second].zone, Zone::Graveyard);
    assert_eq!(state.players[0].hand.len(), 1);
    assert_eq!(state.players[1].hand.len(), 2);
    assert!(state.players[2].hand.is_empty());
}
