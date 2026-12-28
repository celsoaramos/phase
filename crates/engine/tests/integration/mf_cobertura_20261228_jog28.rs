//! Cobertura 28/12, faixa A (jogadores e escolhas), bloco 28. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

/// Change of Plans {X}{1}{U}, verbatim Scryfall Oracle text.
const CHANGE_OF_PLANS: &str = "Each of X target creatures you control connive. You may have \
any number of them phase out. (To have a creature connive, draw a card, then discard a card. If \
you discarded a nonland card, put a +1/+1 counter on that creature. Treat phased-out permanents \
and anything attached to them as though they don't exist until their controller's next turn.)";

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// What Change of Plans asked of its controller.
#[derive(Debug, Default, PartialEq, Eq)]
struct Asked {
    /// The members offered by each "which connives next" prompt.
    orders: Vec<Vec<ObjectId>>,
    /// The creatures offered by the phase-out choice.
    phase_out_offer: Vec<ObjectId>,
}

/// The board after the spell: `(counters, phased out)` for each of P0's three
/// creatures, P0's hand size, and P1's and P2's hand sizes.
#[derive(Debug, PartialEq, Eq)]
struct Board {
    creatures: [(u32, bool); 3],
    hand: usize,
    others_hands: [usize; 2],
}

/// P0 controls Bear A, Bear B and Bear C and holds Change of Plans, a land and
/// a nonland card; each library has five cards (all lands for P0, so every
/// draw is a land). P0 casts the spell with X = `targets.len()` on `targets`
/// (indices into the bears), then answers: `first` connives first; each
/// conniver discards the card named for it in `discards` (true = the nonland
/// card), and the phase-out choice takes `phase_out` (indices).
fn cast_change_of_plans(
    targets: &[usize],
    first: Option<usize>,
    discards: &[bool],
    phase_out: &[usize],
) -> (Asked, Board) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = {
        let mut builder =
            sc.add_spell_to_hand_from_oracle(P0, "Change of Plans", true, CHANGE_OF_PLANS);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue],
            generic: 1,
        });
        builder.id()
    };
    let bears: Vec<ObjectId> = ["Bear A", "Bear B", "Bear C"]
        .iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    let nonland = sc.add_card_to_hand(P0, "Nonland Card");
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"]);
    }
    let mut runner = sc.build();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    for land in library {
        let card = runner
            .state_mut()
            .objects
            .get_mut(&land)
            .expect("library card");
        card.card_types
            .core_types
            .push(engine::types::card_type::CoreType::Land);
        card.base_card_types = card.card_types.clone();
    }
    let x = targets.len();
    for _ in 0..x + 1 {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
        ManaType::Blue,
        ObjectId(0),
        false,
        vec![],
    ));
    let chosen: Vec<ObjectId> = targets.iter().map(|&i| bears[i]).collect();
    runner
        .cast(spell)
        .x(x as u32)
        .target_objects(&chosen)
        .resolve();

    let mut asked = Asked::default();
    let mut connive = 0;
    for _ in 0..12 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::Priority { .. } => break,
            WaitingFor::MemberOrderChoice {
                player, choices, ..
            } => {
                assert_eq!(player, P0, "the controller orders the connivers");
                asked.orders.push(choices.clone());
                let next = first.map(|i| bears[i]).unwrap_or(choices[0]);
                act(&mut runner, GameAction::SelectCards { cards: vec![next] });
            }
            WaitingFor::ConniveDiscard { player, cards, .. } => {
                assert_eq!(player, P0);
                let want_nonland = discards[connive];
                connive += 1;
                let pick = if want_nonland {
                    nonland
                } else {
                    *cards
                        .iter()
                        .find(|&&c| c != nonland)
                        .expect("a land to discard")
                };
                act(&mut runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                );
            }
            WaitingFor::ChooseObjectsSelection { ref eligible, .. } => {
                asked.phase_out_offer = eligible
                    .iter()
                    .filter_map(|t| match t {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                let picks = phase_out
                    .iter()
                    .map(|&i| TargetRef::Object(bears[i]))
                    .collect();
                act(&mut runner, GameAction::SelectTargets { targets: picks });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "the spell finished, got {:?}",
        runner.state().waiting_for
    );
    assert_eq!(connive, discards.len(), "each target connived once");
    let state = runner.state();
    let creature = |id: ObjectId| {
        let obj = &state.objects[&id];
        (
            obj.counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0),
            obj.is_phased_out(),
        )
    };
    let board = Board {
        creatures: [creature(bears[0]), creature(bears[1]), creature(bears[2])],
        hand: state.players[0].hand.len(),
        others_hands: [state.players[1].hand.len(), state.players[2].hand.len()],
    };
    (asked, board)
}

/// CR 701.50c: two targets connive one at a time, the controller choosing which
/// goes first; the phase-out choice comes after both connived and offers the
/// targets only.
#[test]
fn change_of_plans_connives_each_target_in_the_chosen_order_then_phases_out_the_chosen() {
    // Bear B connives first and discards the nonland card (+1/+1); Bear A then
    // discards a land (no counter). Only Bear A phases out.
    let (asked, board) = cast_change_of_plans(&[0, 1], Some(1), &[true, false], &[0]);
    assert_eq!(asked.orders.len(), 1, "one order prompt: {asked:?}");
    let mut offered = asked.orders[0].clone();
    offered.sort();
    let mut expected_offer = asked.phase_out_offer.clone();
    expected_offer.sort();
    assert_eq!(offered, expected_offer, "both targets, and only them");
    assert_eq!(offered.len(), 2);
    assert_eq!(
        board,
        Board {
            creatures: [(0, true), (1, false), (0, false)],
            hand: 1,
            others_hands: [0, 0],
        }
    );
}

/// The order decides which creature the nonland discard rewards: with Bear A
/// first, the nonland card's counter goes on Bear A. Choosing no creature
/// phases none out.
#[test]
fn change_of_plans_first_conniver_takes_the_nonland_discard_and_none_phase_out() {
    let (asked, board) = cast_change_of_plans(&[0, 1], Some(0), &[true, false], &[]);
    assert_eq!(asked.orders.len(), 1);
    assert_eq!(
        board,
        Board {
            creatures: [(1, false), (0, false), (0, false)],
            hand: 1,
            others_hands: [0, 0],
        }
    );
}

/// Control: with X = 1 there is nothing to order, the one target connives and
/// may phase out, and the creatures that were not targeted are untouched.
#[test]
fn change_of_plans_with_one_target_asks_no_order() {
    let (asked, board) = cast_change_of_plans(&[2], None, &[true], &[2]);
    assert!(asked.orders.is_empty(), "{asked:?}");
    assert_eq!(asked.phase_out_offer.len(), 1, "only the target is offered");
    assert_eq!(
        board,
        Board {
            creatures: [(0, false), (0, false), (1, true)],
            hand: 1,
            others_hands: [0, 0],
        }
    );
}
