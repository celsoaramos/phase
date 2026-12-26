//! Cobertura 26/12, faixa A (jogadores e escolhas), bloco 24: cartas que
//! completam um precon. Cada teste joga a carta pelo motor com o texto Oracle
//! verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

fn free() -> ManaCost {
    ManaCost::Cost {
        generic: 0,
        shards: vec![],
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> Vec<GameEvent> {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    )
}

// ---------------------------------------------------------------------------
// Seize the Spotlight {2}{R} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SEIZE_THE_SPOTLIGHT: &str = "Each opponent chooses fame or fortune. For each player who \
chose fame, gain control of a creature that player controls until end of turn. Untap those \
creatures and they gain haste until end of turn. For each player who chose fortune, you draw a \
card and create a Treasure token.";

struct SpotlightBoard {
    runner: GameRunner,
    spell: ObjectId,
    /// P1's two creatures, both tapped.
    p1: [ObjectId; 2],
    /// P2's creature, tapped.
    p2: ObjectId,
}

fn spotlight_board() -> SpotlightBoard {
    let mut sc = GameScenario::new_n_player(3, 24);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Seize the Spotlight", false, SEIZE_THE_SPOTLIGHT)
        .with_mana_cost(free())
        .id();
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let vanguard = sc.add_creature(P2, "Elite Vanguard", 2, 1).id();
    for _ in 0..3 {
        sc.add_card_to_library_top(P0, "Island");
    }
    let mut runner = sc.build();
    for id in [bears, giant, vanguard] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    SpotlightBoard {
        runner,
        spell,
        p1: [bears, giant],
        p2: vanguard,
    }
}

/// Cast Seize the Spotlight and answer each opponent's ballot in turn order
/// (CR 701.38a); then answer each "a creature that player controls" choice
/// with the first of `picks` that is offered. Returns every event.
fn cast_seize(
    board: &mut SpotlightBoard,
    ballots: &[(PlayerId, &str)],
    picks: &[ObjectId],
) -> Vec<GameEvent> {
    let mut seen = cast(&mut board.runner, board.spell);
    let mut ballots = ballots.iter();
    for _ in 0..32 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { player, .. } => {
                let &(voter, choice) = ballots.next().expect("an unexpected ballot");
                assert_eq!(player, voter, "CR 701.38a: votes proceed in turn order");
                seen.extend(act(
                    &mut board.runner,
                    GameAction::ChooseOption {
                        choice: choice.to_string(),
                    },
                ));
            }
            // CR 608.2d: P0 chooses the creature while the control change is
            // applied, from the fame player's creatures only.
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the caster chooses the creature");
                let pick = *picks
                    .iter()
                    .find(|id| cards.contains(id))
                    .unwrap_or_else(|| panic!("no pick among {cards:?}"));
                let owner = board.runner.state().objects[&pick].controller;
                assert!(
                    cards
                        .iter()
                        .all(|id| board.runner.state().objects[id].controller == owner),
                    "only one fame player's creatures are offered"
                );
                seen.extend(act(
                    &mut board.runner,
                    GameAction::SelectCards { cards: vec![pick] },
                ));
            }
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => {
                assert!(ballots.next().is_none(), "every opponent votes");
                return seen;
            }
            WaitingFor::Priority { .. } => {
                seen.extend(act(&mut board.runner, GameAction::PassPriority))
            }
            other => panic!("unexpected prompt: {other:?} (picks {picks:?})"),
        }
    }
    panic!("the spell never resolved");
}

fn controller(runner: &GameRunner, id: ObjectId) -> PlayerId {
    runner.state().objects[&id].controller
}

fn treasures(runner: &GameRunner, player: PlayerId) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let object = &runner.state().objects[id];
            object.controller == player && object.name == "Treasure"
        })
        .count()
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn untapped_with_haste(runner: &GameRunner, id: ObjectId) -> bool {
    let object = &runner.state().objects[&id];
    !object.tapped && object.has_keyword(&Keyword::Haste)
}

#[test]
fn seize_the_spotlight_fame_takes_one_creature_fortune_draws_and_makes_treasure() {
    let mut board = spotlight_board();
    let [bears, giant] = board.p1;
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(&mut board, &[(P1, "fame"), (P2, "fortune")], &[giant]);
    let runner = &board.runner;
    // CR 608.2e: the fame seat loses exactly the one creature P0 chose, which
    // P0 untaps and gives haste.
    assert_eq!(controller(runner, giant), P0);
    assert!(untapped_with_haste(runner, giant));
    assert_eq!(
        controller(runner, bears),
        P1,
        "only one creature changes control"
    );
    assert!(runner.state().objects[&bears].tapped);
    assert_eq!(
        controller(runner, board.p2),
        P2,
        "the fortune seat keeps its creature"
    );
    assert!(runner.state().objects[&board.p2].tapped);
    // The fortune seat: P0 draws one card and creates one Treasure.
    assert_eq!(
        hand_size(runner, P0),
        hand_before + 1 - 1,
        "Seize left the hand, one card drawn"
    );
    assert_eq!(treasures(runner, P0), 1);
}

#[test]
fn seize_the_spotlight_two_fortunes_draw_two_and_take_nothing() {
    let mut board = spotlight_board();
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(&mut board, &[(P1, "fortune"), (P2, "fortune")], &[]);
    let runner = &board.runner;
    for id in board.p1.into_iter().chain([board.p2]) {
        assert_ne!(controller(runner, id), P0, "no fame, no control change");
        assert!(runner.state().objects[&id].tapped);
    }
    assert_eq!(hand_size(runner, P0), hand_before - 1 + 2);
    assert_eq!(treasures(runner, P0), 2);
}

#[test]
fn seize_the_spotlight_two_fames_take_one_creature_from_each() {
    let mut board = spotlight_board();
    let [bears, giant] = board.p1;
    let vanguard = board.p2;
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(
        &mut board,
        &[(P1, "fame"), (P2, "fame")],
        &[bears, vanguard],
    );
    let runner = &board.runner;
    assert_eq!(controller(runner, bears), P0);
    assert_eq!(controller(runner, board.p2), P0);
    assert!(untapped_with_haste(runner, bears));
    assert!(untapped_with_haste(runner, board.p2));
    assert_eq!(controller(runner, giant), P1);
    assert!(runner.state().objects[&giant].tapped);
    assert_eq!(
        hand_size(runner, P0),
        hand_before - 1,
        "no fortune, no draw"
    );
    assert_eq!(treasures(runner, P0), 0);
}
