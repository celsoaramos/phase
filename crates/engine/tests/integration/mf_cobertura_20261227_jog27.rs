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

// ---------------------------------------------------------------------------
// Bite of the Black Rose {3}{B} Sorcery, verbatim Scryfall Oracle text — the
// vote the extra-vote permanents below modify.
// ---------------------------------------------------------------------------

const BITE_OF_THE_BLACK_ROSE: &str = "Will of the council \u{2014} Starting with you, each \
player votes for sickness or psychosis. If sickness gets more votes, creatures your opponents \
control get -2/-2 until end of turn. If psychosis gets more votes or the vote is tied, each \
opponent discards two cards.";

/// Three players, each opponent with a 2/2 and three cards in hand. `seat`
/// controls a creature with `oracle`; P0 casts Bite of the Black Rose. Returns
/// how many of the two bears died and P1's plus P2's hand size.
fn bite_with(seat: PlayerId, name: &str, oracle: &str, ballots: &[Ballot]) -> [usize; 2] {
    let mut sc = GameScenario::new_n_player(3, 27);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    sc.add_creature(seat, name, 2, 3).from_oracle_text(oracle);
    let bears = [P1, P2].map(|p| sc.add_creature(p, "Bear", 2, 2).id());
    for p in [P1, P2] {
        for card in ["Card A", "Card B", "Card C"] {
            sc.add_card_to_hand(p, card);
        }
    }
    let mut runner = sc.build();
    cast_and_vote(&mut runner, spell, ballots);
    let state = runner.state();
    // Sickness kills both bears; psychosis leaves them and each hand at one.
    let dead = bears
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Graveyard)
        .count();
    [
        dead,
        state.players[1].hand.len() + state.players[2].hand.len(),
    ]
}

// ---------------------------------------------------------------------------
// The Valeyard {2}{U}{B}{R} Legendary Creature — Time Lord Noble 4/5, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const VALEYARD: &str = "If an opponent would face a villainous choice, they face that choice an \
additional time. (They can make the same or different choices.)\nWhile voting, you may vote an \
additional time.";

#[test]
fn the_valeyard_controller_breaks_the_vote_with_the_additional_vote() {
    // CR 701.38d: P1 controls The Valeyard. P0 sickness, P1 sickness then
    // psychosis, P2 psychosis: 2-2, tied — each opponent discards two.
    assert_eq!(
        bite_with(
            P1,
            "The Valeyard",
            VALEYARD,
            &[
                Vote("sickness"),
                Vote("sickness"),
                Vote("psychosis"),
                Vote("psychosis")
            ]
        ),
        [0, 2]
    );
}

#[test]
fn the_valeyard_controller_may_decline_the_additional_vote() {
    // Control: P1 declines its additional vote, so sickness wins 2-1 and each
    // opponent's bear dies, with no discard.
    assert_eq!(
        bite_with(
            P1,
            "The Valeyard",
            VALEYARD,
            &[
                Vote("sickness"),
                Vote("sickness"),
                Decline,
                Vote("psychosis")
            ]
        ),
        [2, 6]
    );
}

// ---------------------------------------------------------------------------
// Ballot Broker {2}{W} Creature — Human Advisor 2/3, verbatim Scryfall Oracle
// text.
// ---------------------------------------------------------------------------

const BALLOT_BROKER: &str = "While voting, you may vote an additional time. (The votes can be \
for different choices or for the same choice.)";

#[test]
fn ballot_broker_gives_its_controller_an_optional_second_vote() {
    // P0 controls Ballot Broker: sickness then psychosis, P1 sickness, P2
    // psychosis — 2-2, tied, so each opponent discards two.
    assert_eq!(
        bite_with(
            P0,
            "Ballot Broker",
            BALLOT_BROKER,
            &[
                Vote("sickness"),
                Vote("psychosis"),
                Vote("sickness"),
                Vote("psychosis")
            ]
        ),
        [0, 2]
    );
    // Declining the second vote: sickness wins 2-1.
    assert_eq!(
        bite_with(
            P0,
            "Ballot Broker",
            BALLOT_BROKER,
            &[
                Vote("sickness"),
                Decline,
                Vote("sickness"),
                Vote("psychosis")
            ]
        ),
        [2, 6]
    );
}

#[test]
fn optional_vote_is_offered_only_once_the_voters_own_vote_is_cast() {
    // P0 controls Ballot Broker: declining before P0's own vote is refused and
    // not offered; after it, the decline is a legal action.
    let mut sc = GameScenario::new_n_player(3, 27);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    sc.add_creature(P0, "Ballot Broker", 2, 3)
        .from_oracle_text(BALLOT_BROKER);
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..8 {
        if matches!(runner.state().waiting_for, WaitingFor::VoteChoice { .. }) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    let decline = GameAction::DecideOptionalEffect { accept: false };
    let offers_decline =
        |runner: &GameRunner| engine::ai_support::legal_actions(runner.state()).contains(&decline);
    assert!(!offers_decline(&runner));
    assert!(runner.act(decline.clone()).is_err());
    act(
        &mut runner,
        GameAction::ChooseOption {
            choice: "sickness".to_string(),
        },
    );
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::VoteChoice { player, .. } if player == P0)
    );
    assert!(offers_decline(&runner));
}

// ---------------------------------------------------------------------------
// Brago's Representative {2} Artifact Creature — Human Advisor 1/4, verbatim
// Scryfall Oracle text: the mandatory additional vote (control).
// ---------------------------------------------------------------------------

const BRAGOS_REPRESENTATIVE: &str = "While voting, you get an additional vote. (The votes can be \
for different choices or for the same choice.)";

#[test]
fn bragos_representative_additional_vote_cannot_be_declined() {
    let mut sc = GameScenario::new_n_player(3, 27);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    sc.add_creature(P0, "Brago's Representative", 1, 4)
        .from_oracle_text(BRAGOS_REPRESENTATIVE);
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..8 {
        if matches!(runner.state().waiting_for, WaitingFor::VoteChoice { .. }) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    act(
        &mut runner,
        GameAction::ChooseOption {
            choice: "sickness".to_string(),
        },
    );
    match runner.state().waiting_for {
        WaitingFor::VoteChoice {
            player,
            remaining_votes,
            optional_votes,
            ..
        } => assert_eq!((player, remaining_votes, optional_votes), (P0, 1, 0)),
        ref other => panic!("P0's additional vote is still owed, got {other:?}"),
    }
    let decline = GameAction::DecideOptionalEffect { accept: false };
    assert!(!engine::ai_support::legal_actions(runner.state()).contains(&decline));
    assert!(runner.act(decline).is_err());
}
