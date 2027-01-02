//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: você e um
//! oponente-alvo escolhem em segredo uma criatura daquele jogador, e ele
//! sacrifica as escolhidas, jogado pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const MALIK: &str = "When Malik, Grim Manipulator enters, you and target opponent each secretly choose a creature that player controls. Then those choices are revealed, and that player sacrifices those creatures.\nWhenever an opponent sacrifices a creature, you create a Treasure token.";

struct Table {
    runner: GameRunner,
    malik: ObjectId,
    ash: ObjectId,
    birch: ObjectId,
    cedar: ObjectId,
    dune: ObjectId,
    own: ObjectId,
}

/// Three players. P1 controls three creatures, P2 one and P0 one; P0 holds
/// Malik.
fn table() -> Table {
    let mut sc = GameScenario::new_n_player(3, 5);
    sc.at_phase(Phase::PreCombatMain);
    let ash = sc.add_creature(P1, "Ash Bear", 2, 2).id();
    let birch = sc.add_creature(P1, "Birch Bear", 2, 2).id();
    let cedar = sc.add_creature(P1, "Cedar Bear", 2, 2).id();
    let dune = sc.add_creature(P2, "Dune Bear", 2, 2).id();
    let own = sc.add_creature(P0, "Own Bear", 2, 2).id();
    let malik = sc
        .add_creature_to_hand_from_oracle(P0, "Malik, Grim Manipulator", 4, 4, MALIK)
        .id();
    Table {
        runner: sc.build(),
        malik,
        ash,
        birch,
        cedar,
        dune,
        own,
    }
}

/// Casts Malik, targets `opponent` with its enters trigger, and casts
/// `ballots` in turn. Returns who was asked and what each was offered.
fn play(t: &mut Table, opponent: PlayerId, ballots: &[&str]) -> Vec<(PlayerId, Vec<String>)> {
    t.runner.cast(t.malik).commit();
    let mut ballots = ballots.iter();
    let mut offers = Vec::new();
    for _ in 0..40 {
        let action = match t.runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(opponent)),
                }
            }
            WaitingFor::VoteChoice {
                player, options, ..
            } => {
                let name = *ballots.next().expect("a choice for every chooser");
                let candidate_index = options
                    .iter()
                    .position(|option| option.eq_ignore_ascii_case(name))
                    .unwrap_or_else(|| panic!("{name} not in {options:?}"))
                    as u32;
                offers.push((player, options));
                GameAction::SubmitVoteCandidate { candidate_index }
            }
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            // CR 603.3b: two Treasure triggers at once are ordered by P0.
            WaitingFor::OrderTriggers { player, .. } => {
                assert_eq!(player, P0);
                engine::ai_support::legal_actions(t.runner.state())
                    .into_iter()
                    .next()
                    .expect("an order")
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        t.runner.act(action).expect("a legal answer");
    }
    offers
}

fn zone(t: &Table, id: ObjectId) -> Zone {
    t.runner.state().objects[&id].zone
}

fn treasures(t: &Table, player: PlayerId) -> usize {
    t.runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == player && o.name == "Treasure")
        .count()
}

fn names(list: &[&str]) -> Vec<String> {
    // The ballot names each creature in lowercase.
    list.iter().map(|name| name.to_lowercase()).collect()
}

/// CR 608.2d + CR 701.21a: you and the targeted opponent each
/// choose one of that opponent's creatures; both chosen creatures are
/// sacrificed, and each sacrifice makes a Treasure for Malik's controller.
#[test]
fn malik_makes_the_opponent_sacrifice_both_chosen_creatures() {
    let mut t = table();
    let offers = play(&mut t, P1, &["Ash Bear", "Cedar Bear"]);
    let pool = names(&["Ash Bear", "Birch Bear", "Cedar Bear"]);
    assert_eq!(offers.len(), 2, "two choosers: {offers:?}");
    let choosers: Vec<PlayerId> = offers.iter().map(|(p, _)| *p).collect();
    assert!(
        choosers.contains(&P0) && choosers.contains(&P1),
        "{choosers:?}"
    );
    for (_, offered) in &offers {
        let mut offered = offered.clone();
        offered.sort();
        assert_eq!(offered, pool, "only that opponent's creatures are offered");
    }
    assert_eq!(zone(&t, t.ash), Zone::Graveyard);
    assert_eq!(zone(&t, t.cedar), Zone::Graveyard);
    assert_eq!(zone(&t, t.birch), Zone::Battlefield);
    assert_eq!(zone(&t, t.dune), Zone::Battlefield);
    assert_eq!(zone(&t, t.own), Zone::Battlefield);
    assert_eq!(treasures(&t, P0), 2, "one Treasure per creature sacrificed");
}

/// CR 608.2c: when both choosers pick the same creature, only that one
/// creature is sacrificed.
#[test]
fn malik_sacrifices_a_creature_chosen_twice_once() {
    let mut t = table();
    let offers = play(&mut t, P1, &["Birch Bear", "Birch Bear"]);
    assert_eq!(offers.len(), 2);
    assert_eq!(zone(&t, t.birch), Zone::Graveyard);
    assert_eq!(zone(&t, t.ash), Zone::Battlefield);
    assert_eq!(zone(&t, t.cedar), Zone::Battlefield);
    assert_eq!(treasures(&t, P0), 1);
}

/// CR 115.1: targeting the other opponent offers only that player's creature,
/// and P1's creatures are untouched.
#[test]
fn malik_targeting_the_other_opponent_reaches_only_that_player() {
    let mut t = table();
    let offers = play(&mut t, P2, &["Dune Bear", "Dune Bear"]);
    for (_, offered) in &offers {
        assert_eq!(offered, &names(&["Dune Bear"]));
    }
    assert_eq!(zone(&t, t.dune), Zone::Graveyard);
    for id in [t.ash, t.birch, t.cedar, t.own] {
        assert_eq!(zone(&t, id), Zone::Battlefield);
    }
    assert_eq!(treasures(&t, P0), 1);
}
