//! Cobertura 27/12, faixa A (jogadores e escolhas), bloco 28: "Whenever players
//! finish voting, each opponent who voted for a choice you [didn't] vote for
//! …". Cada teste joga a carta pelo motor com o texto Oracle verbatim, em mesa
//! de três jogadores, numa votação da Bite of the Black Rose.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const BITE_OF_THE_BLACK_ROSE: &str = "Will of the council \u{2014} Starting with you, each \
player votes for sickness or psychosis. If sickness gets more votes, creatures your opponents \
control get -2/-2 until end of turn. If psychosis gets more votes or the vote is tied, each \
opponent discards two cards.";

/// Ballot Broker {2}{W}, verbatim Scryfall Oracle text: its controller casts
/// two ballots.
const BALLOT_BROKER: &str = "While voting, you may vote an additional time. (The votes can be \
for different choices or for the same choice.)";

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

/// What the vote's aftermath asked of each player.
#[derive(Debug, Default, PartialEq, Eq)]
struct Prompts {
    /// `(player, cards shown)` for every scry prompt.
    scries: Vec<(PlayerId, usize)>,
    /// Players offered an optional instruction ("may").
    offers: Vec<PlayerId>,
}

/// Three players with five-card libraries and three cards in each opponent's
/// hand; `watcher` (with `oracle`) is P0's, Ballot Broker is P1's when
/// `p1_broker`. P0 casts Bite of the Black Rose and the session plays out with
/// `ballots` in voting order; every optional instruction is accepted and every
/// other prompt takes the first legal answer.
fn vote_with(
    watcher: &str,
    oracle: &str,
    p1_broker: bool,
    ballots: &[&str],
) -> (GameRunner, Prompts) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    sc.add_creature(P0, watcher, 2, 4).from_oracle_text(oracle);
    if p1_broker {
        sc.add_creature(P1, "Ballot Broker", 2, 3)
            .from_oracle_text(BALLOT_BROKER);
    }
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"]);
    }
    for p in [P1, P2] {
        for card in ["Card A", "Card B", "Card C"] {
            sc.add_card_to_hand(p, card);
        }
    }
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
    let mut prompts = Prompts::default();
    let mut ballots = ballots.iter();
    for _ in 0..96 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => GameAction::ChooseOption {
                choice: ballots.next().expect("a ballot for every vote").to_string(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. } => {
                prompts.offers.push(player);
                GameAction::DecideOptionalEffect { accept: true }
            }
            waiting => {
                if let WaitingFor::ScryChoice { player, cards } = &waiting {
                    prompts.scries.push((*player, cards.len()));
                }
                engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer")
            }
        };
        act(&mut runner, action);
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
    assert!(
        runner.state().stack.is_empty(),
        "the vote and its triggers resolved"
    );
    (runner, prompts)
}

fn treasures(runner: &GameRunner) -> [usize; 3] {
    let state = runner.state();
    [P0, P1, P2].map(|p| {
        state
            .battlefield
            .iter()
            .filter(|id| {
                let obj = &state.objects[id];
                obj.controller == p && obj.name == "Treasure"
            })
            .count()
    })
}

// ---------------------------------------------------------------------------
// Erestor of the Council {1}{G}{U} Legendary Creature — Elf Noble 2/4,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ERESTOR: &str = "Whenever players finish voting, each opponent who voted for a choice you \
voted for creates a Treasure token. You scry X, where X is the number of opponents who voted for \
a choice you didn't vote for. Draw a card.";

#[test]
fn erestor_rewards_agreeing_opponents_and_scries_for_each_dissenter() {
    // CR 701.38 + CR 603.2: P0 sickness, P1 sickness, P2 psychosis. P1 voted
    // for a choice P0 voted for: one Treasure for P1. P2 voted for a choice P0
    // didn't: P0 scries 1, then draws.
    let (runner, prompts) = vote_with(
        "Erestor of the Council",
        ERESTOR,
        false,
        &["sickness", "sickness", "psychosis"],
    );
    assert_eq!(treasures(&runner), [0, 1, 0]);
    assert_eq!(prompts.scries, vec![(P0, 1)]);
    assert_eq!(runner.state().players[0].hand.len(), 1, "Erestor's draw");
}

#[test]
fn erestor_with_every_opponent_dissenting_creates_no_treasure_and_scries_two() {
    // Control: both opponents voted only for psychosis, which P0 didn't.
    let (runner, prompts) = vote_with(
        "Erestor of the Council",
        ERESTOR,
        false,
        &["sickness", "psychosis", "psychosis"],
    );
    assert_eq!(treasures(&runner), [0, 0, 0]);
    assert_eq!(prompts.scries, vec![(P0, 2)]);
    assert_eq!(runner.state().players[0].hand.len(), 1, "Erestor's draw");
}

#[test]
fn erestor_counts_an_opponent_with_ballots_on_both_sides_as_both() {
    // CR 701.38d: P1's Ballot Broker gives P1 two ballots, sickness and
    // psychosis. P1 voted for a choice P0 voted for (Treasure) AND for one P0
    // didn't (scry 1); P2 voted with P0.
    let (runner, prompts) = vote_with(
        "Erestor of the Council",
        ERESTOR,
        true,
        &["sickness", "sickness", "psychosis", "sickness"],
    );
    assert_eq!(treasures(&runner), [0, 1, 1]);
    assert_eq!(prompts.scries, vec![(P0, 1)]);
}

// ---------------------------------------------------------------------------
// Grudge Keeper {1}{B} Creature — Zombie Wizard 2/1, verbatim Scryfall Oracle
// text.
// ---------------------------------------------------------------------------

const GRUDGE_KEEPER: &str = "Whenever players finish voting, each opponent who voted for a choice \
you didn't vote for loses 2 life.";

fn life(runner: &GameRunner) -> [i32; 3] {
    [0, 1, 2].map(|i| runner.state().players[i].life)
}

#[test]
fn grudge_keeper_drains_only_the_opponents_who_voted_against_you() {
    // CR 701.38 + CR 603.2: P2 voted for psychosis, which P0 didn't.
    let (runner, _) = vote_with(
        "Grudge Keeper",
        GRUDGE_KEEPER,
        false,
        &["sickness", "sickness", "psychosis"],
    );
    assert_eq!(life(&runner), [20, 20, 18]);
}

#[test]
fn grudge_keeper_spares_a_table_that_voted_with_you() {
    // Control: every opponent voted only for P0's choice.
    let (runner, _) = vote_with(
        "Grudge Keeper",
        GRUDGE_KEEPER,
        false,
        &["psychosis", "psychosis", "psychosis"],
    );
    assert_eq!(life(&runner), [20, 20, 20]);
}

#[test]
fn grudge_keeper_drains_an_opponent_whose_extra_ballot_left_your_choice() {
    // CR 701.38d: P1 votes sickness with P0, then psychosis with the extra
    // Ballot Broker vote — one choice P0 didn't vote for is enough.
    let (runner, _) = vote_with(
        "Grudge Keeper",
        GRUDGE_KEEPER,
        true,
        &["sickness", "sickness", "psychosis", "sickness"],
    );
    assert_eq!(life(&runner), [20, 18, 20]);
}

// ---------------------------------------------------------------------------
// Model of Unity {3} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const MODEL_OF_UNITY: &str = "Whenever players finish voting, you and each opponent who voted for \
a choice you voted for may scry 2.\n{T}: Add one mana of any color.";

/// Model of Unity on the battlefield under P0 (an artifact, not a creature).
fn unity_vote(ballots: &[&str]) -> Prompts {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    sc.add_artifact_from_oracle(P0, "Model of Unity", MODEL_OF_UNITY);
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"]);
    }
    for p in [P1, P2] {
        for card in ["Card A", "Card B", "Card C"] {
            sc.add_card_to_hand(p, card);
        }
    }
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
    let mut prompts = Prompts::default();
    let mut ballots = ballots.iter();
    for _ in 0..96 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => GameAction::ChooseOption {
                choice: ballots.next().expect("a ballot for every vote").to_string(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. } => {
                prompts.offers.push(player);
                GameAction::DecideOptionalEffect { accept: true }
            }
            waiting => {
                if let WaitingFor::ScryChoice { player, cards } = &waiting {
                    prompts.scries.push((*player, cards.len()));
                }
                engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer")
            }
        };
        act(&mut runner, action);
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
    assert!(runner.state().stack.is_empty());
    prompts
}

#[test]
fn model_of_unity_lets_you_and_each_agreeing_opponent_scry_two() {
    // CR 701.38 + CR 603.2 + CR 109.5: P0 and P1 voted sickness, P2
    // psychosis. P0 and P1 may scry 2; P2 is not offered.
    let prompts = unity_vote(&["sickness", "sickness", "psychosis"]);
    assert_eq!(prompts.offers, vec![P0, P1]);
    assert_eq!(prompts.scries, vec![(P0, 2), (P1, 2)]);
}

#[test]
fn model_of_unity_offers_only_you_when_no_opponent_agreed() {
    // Control: no opponent voted for P0's choice — only P0 may scry.
    let prompts = unity_vote(&["psychosis", "sickness", "sickness"]);
    assert_eq!(prompts.offers, vec![P0]);
    assert_eq!(prompts.scries, vec![(P0, 2)]);
}
