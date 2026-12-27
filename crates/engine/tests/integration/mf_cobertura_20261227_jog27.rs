//! Cobertura 27/12, faixa A (jogadores e escolhas), bloco 27: o voto adicional
//! opcional ("While voting, you may vote an additional time."). Cada teste joga
//! a carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

/// A ballot in a scripted vote: a choice word, or declining the optional
/// additional vote.
#[derive(Clone, Copy)]
enum Ballot {
    Vote(&'static str),
    Decline,
}
use Ballot::{Decline, Vote};

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

/// Cast `spell` (a vote card in P0's hand) and play out the session with
/// `ballots`, in voting order, until the stack is empty.
fn cast_and_vote(runner: &mut GameRunner, spell: ObjectId, ballots: &[Ballot]) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut ballots = ballots.iter();
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => {
                let action = match ballots.next().expect("a ballot for every vote") {
                    Vote(choice) => GameAction::ChooseOption {
                        choice: choice.to_string(),
                    },
                    Decline => GameAction::DecideOptionalEffect { accept: false },
                };
                act(runner, action);
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer");
                act(runner, action);
            }
        }
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
}

fn tokens_named(runner: &GameRunner, owner: PlayerId, name: &str) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.controller == owner && obj.name == name
        })
        .count()
}

// ---------------------------------------------------------------------------
// Tivit, Seller of Secrets {3}{W}{U}{B} Legendary Creature — Sphinx Rogue 6/6,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const TIVIT: &str = "Flying, ward {3}\nCouncil's dilemma \u{2014} Whenever Tivit enters or \
deals combat damage to a player, starting with you, each player votes for evidence or bribery. \
For each evidence vote, investigate. For each bribery vote, create a Treasure token.\nWhile \
voting, you may vote an additional time. (The votes can be for different choices or for the \
same choice.)";

/// P0 casts Tivit in a three-player game; its enters trigger starts the
/// dilemma. Returns P0's (Clue, Treasure) counts.
fn tivit_enters(ballots: &[Ballot]) -> (usize, usize) {
    let mut sc = GameScenario::new_n_player(3, 27);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let tivit = sc
        .add_creature_to_hand_from_oracle(P0, "Tivit, Seller of Secrets", 6, 6, TIVIT)
        .with_mana_cost(ManaCost::Cost {
            generic: 6,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    cast_and_vote(&mut runner, tivit, ballots);
    (
        tokens_named(&runner, P0, "Clue"),
        tokens_named(&runner, P0, "Treasure"),
    )
}

#[test]
fn tivit_controller_may_cast_the_additional_vote() {
    // CR 701.38d: P0 votes twice (bribery, bribery); P1 and P2 vote evidence.
    // Two evidence votes investigate twice; two bribery votes make two
    // Treasures.
    assert_eq!(
        tivit_enters(&[
            Vote("bribery"),
            Vote("bribery"),
            Vote("evidence"),
            Vote("evidence")
        ]),
        (2, 2)
    );
}

#[test]
fn tivit_controller_may_decline_the_additional_vote() {
    // CR 701.38d: the additional vote is optional — P0 votes bribery once and
    // declines the second, so only one Treasure is made.
    assert_eq!(
        tivit_enters(&[Vote("bribery"), Decline, Vote("evidence"), Vote("evidence")]),
        (2, 1)
    );
}
