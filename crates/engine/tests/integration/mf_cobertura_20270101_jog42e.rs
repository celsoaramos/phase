//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: votação com
//! marcador por um voto, compra por outro e descarte por carta comprada,
//! jogada pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const MESSENGER_JAYS: &str = "Flying\nCouncil's dilemma — When this creature enters, starting with you, each player votes for feather or quill. Put a +1/+1 counter on this creature for each feather vote and draw a card for each quill vote. For each card drawn this way, discard a card.";

struct Table {
    runner: GameRunner,
    jays: ObjectId,
}

/// Three players. P0 holds Messenger Jays and three other cards, over a
/// five-card library.
fn table() -> Table {
    let mut sc = GameScenario::new_n_player(3, 9);
    sc.at_phase(Phase::PreCombatMain);
    for name in ["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"] {
        sc.add_card_to_library_top(P0, name);
    }
    for name in ["Spare A", "Spare B", "Spare C"] {
        sc.add_card_to_hand(P0, name);
    }
    let jays = sc
        .add_creature_to_hand_from_oracle(P0, "Messenger Jays", 2, 1, MESSENGER_JAYS)
        .id();
    Table {
        runner: sc.build(),
        jays,
    }
}

/// Casts the Jays and casts `ballots` in turn order; every other prompt (the
/// discard) takes the first legal answer. Returns the voters in order.
fn play(t: &mut Table, ballots: &[&str]) -> Vec<PlayerId> {
    t.runner.cast(t.jays).commit();
    let mut ballots = ballots.iter();
    let mut voters = Vec::new();
    for _ in 0..40 {
        let action = match t.runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { player, .. } => {
                voters.push(player);
                GameAction::ChooseOption {
                    choice: ballots.next().expect("a ballot for every vote").to_string(),
                }
            }
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(t.runner.state())
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        t.runner.act(action).expect("a legal answer");
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
    voters
}

fn count(t: &Table, player: PlayerId, zone: Zone) -> usize {
    t.runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == player && o.zone == zone)
        .count()
}

fn power(t: &Table) -> i32 {
    t.runner.state().objects[&t.jays].power.unwrap_or_default()
}

/// CR 701.38 + CR 121.1 + CR 608.2c: one feather vote puts one counter; two
/// quill votes draw two cards, and the two cards drawn make P0 discard two.
#[test]
fn messenger_jays_discards_one_card_for_each_card_drawn() {
    let mut t = table();
    let library = count(&t, P0, Zone::Library);
    let voters = play(&mut t, &["feather", "quill", "quill"]);
    assert_eq!(voters, [P0, engine::game::scenario::P1, PlayerId(2)]);
    assert_eq!(power(&t), 3, "one +1/+1 counter");
    assert_eq!(count(&t, P0, Zone::Library), library - 2, "two cards drawn");
    assert_eq!(count(&t, P0, Zone::Graveyard), 2, "two cards discarded");
    assert_eq!(count(&t, P0, Zone::Hand), 3);
}

/// CR 608.2c: with no quill vote nothing is drawn, so nothing is discarded.
#[test]
fn messenger_jays_with_only_feather_votes_draws_and_discards_nothing() {
    let mut t = table();
    let library = count(&t, P0, Zone::Library);
    play(&mut t, &["feather", "feather", "feather"]);
    assert_eq!(power(&t), 5, "three +1/+1 counters");
    assert_eq!(count(&t, P0, Zone::Library), library);
    assert_eq!(count(&t, P0, Zone::Graveyard), 0);
    assert_eq!(count(&t, P0, Zone::Hand), 3);
}

/// CR 608.2c: all quill votes draw three and discard three; the Jays gets no
/// counter.
#[test]
fn messenger_jays_with_only_quill_votes_draws_and_discards_three() {
    let mut t = table();
    let library = count(&t, P0, Zone::Library);
    play(&mut t, &["quill", "quill", "quill"]);
    assert_eq!(power(&t), 2);
    assert_eq!(count(&t, P0, Zone::Library), library - 3);
    assert_eq!(count(&t, P0, Zone::Graveyard), 3);
    assert_eq!(count(&t, P0, Zone::Hand), 3);
}
