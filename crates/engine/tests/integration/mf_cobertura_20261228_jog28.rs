//! Cobertura 28/12, faixa A (jogadores e escolhas), bloco 28. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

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

/// Mob Verdict {2}{R}{R}, verbatim Scryfall Oracle text.
const MOB_VERDICT: &str = "Secret council — Each player secretly votes for another player, then \
those votes are revealed. For each vote an opponent received, Mob Verdict deals 2 damage to that \
player and each creature that player controls. For each vote you received, draw a card.";

/// Círdan the Shipwright {3}{G}{U}, verbatim Scryfall Oracle text.
const CIRDAN: &str = "Vigilance\nSecret council — Whenever Círdan enters or attacks, each player \
secretly votes for a player, then those votes are revealed. Each player draws a card for each \
vote they received. Each player who received no votes may put a permanent card from their hand \
onto the battlefield.";

/// The players a vote prompt offered and the voter it was shown to.
type Offers = Vec<(PlayerId, Vec<String>)>;

/// What a vote session asked and did: each prompt's offer, the players whose
/// optional instruction was accepted, and each damage event dealt to a player.
#[derive(Debug, Default)]
struct Session {
    offers: Offers,
    accepted: Vec<PlayerId>,
    player_damage: Vec<(PlayerId, u32)>,
}

/// Plays out a vote session: each `VoteChoice` takes the next ballot
/// ("player N" names seat N, P0 being "player 1"), recording what was offered;
/// optional instructions are accepted, and any other prompt takes the first
/// legal answer. Stops when the stack is empty at priority.
fn play_votes(runner: &mut GameRunner, ballots: &[&str]) -> Session {
    let mut session = Session::default();
    let mut ballots = ballots.iter();
    for _ in 0..64 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice {
                player, options, ..
            } => {
                session.offers.push((player, options));
                GameAction::ChooseOption {
                    choice: ballots.next().expect("a ballot for every vote").to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. } => {
                session.accepted.push(player);
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        let waiting = runner.state().waiting_for.clone();
        let outcome = runner
            .act(action.clone())
            .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
        for event in &outcome.events {
            if let GameEvent::DamageDealt {
                target: TargetRef::Player(player),
                amount,
                ..
            } = event
            {
                session.player_damage.push((*player, *amount));
            }
        }
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
    session
}

fn options(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// After Mob Verdict: each player's life, the damage on each player's
/// creature, and each player's hand size.
#[derive(Debug, PartialEq, Eq)]
struct Verdict {
    life: [i32; 3],
    damage: [Option<u32>; 3],
    hands: [usize; 3],
}

/// Three players, each with one creature (P0 a 2/2, P1 a 3/5, P2 a 4/4) and a
/// five-card library. P0 casts Mob Verdict and the votes go `ballots` in turn
/// order from P0.
fn cast_mob_verdict(ballots: &[&str]) -> (Session, Verdict) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Mob Verdict", false, MOB_VERDICT)
        .id();
    let creatures = [
        sc.add_creature(P0, "Bear", 2, 2).id(),
        sc.add_creature(P1, "Ogre", 3, 5).id(),
        sc.add_creature(P2, "Wurm", 4, 4).id(),
    ];
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"]);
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
    let session = play_votes(&mut runner, ballots);
    let state = runner.state();
    let verdict = Verdict {
        life: [0, 1, 2].map(|i| state.players[i].life),
        damage: creatures.map(|id| {
            state
                .objects
                .get(&id)
                .filter(|o| o.zone == engine::types::zones::Zone::Battlefield)
                .map(|o| o.damage_marked)
        }),
        hands: [0, 1, 2].map(|i| state.players[i].hand.len()),
    };
    (session, verdict)
}

#[test]
fn mob_verdict_damages_each_voted_opponent_per_vote_and_draws_for_your_votes() {
    // P0 → P1, P1 → P0, P2 → P1: P1 got two votes, P0 one, P2 none.
    let (session, verdict) = cast_mob_verdict(&["player 2", "player 1", "player 2"]);
    assert_eq!(
        session.player_damage,
        vec![(P1, 2), (P1, 2)],
        "the damage is dealt once per vote"
    );
    assert_eq!(
        session.offers,
        vec![
            (P0, options(&["player 2", "player 3"])),
            (P1, options(&["player 1", "player 3"])),
            (P2, options(&["player 1", "player 2"])),
        ],
        "each player votes for another player"
    );
    assert_eq!(
        verdict,
        Verdict {
            life: [20, 16, 20],
            damage: [Some(0), Some(4), Some(0)],
            hands: [1, 0, 0],
        },
        "2 damage to P1 and its creature per vote; P0 draws for its vote"
    );
}

#[test]
fn mob_verdict_with_every_vote_on_one_opponent_kills_its_creature() {
    // P0 → P2, P1 → P2, P2 → P1.
    let (_, verdict) = cast_mob_verdict(&["player 3", "player 3", "player 2"]);
    assert_eq!(
        verdict,
        Verdict {
            life: [20, 18, 16],
            damage: [Some(0), Some(2), None],
            hands: [0, 0, 0],
        },
        "two votes deal 4 to P2 and kill the 4/4; no vote for P0 draws nothing"
    );
}

#[test]
fn mob_verdict_refuses_a_vote_for_yourself() {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Mob Verdict", false, MOB_VERDICT)
        .id();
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
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::VoteChoice { player: P0, .. }
    ));
    assert!(
        runner
            .act(GameAction::ChooseOption {
                choice: "player 1".to_string(),
            })
            .is_err(),
        "P0 cannot vote for itself"
    );
}

/// After Círdan's trigger: each player's hand size and whether each player's
/// permanent card is now on the battlefield.
#[derive(Debug, PartialEq, Eq)]
struct Shipwright {
    hands: [usize; 3],
    put_onto_battlefield: [bool; 3],
    offered_to: Vec<PlayerId>,
}

/// Three players; each holds one permanent card ("Keep") and has a five-card
/// library. P0 casts Círdan, its enters trigger runs, and the votes go
/// `ballots` in turn order from P0; every "may put" offer is accepted.
fn cast_cirdan(ballots: &[&str]) -> (Offers, Shipwright) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let cirdan = sc
        .add_creature_to_hand(P0, "Círdan the Shipwright", 4, 5)
        .from_oracle_text_with_keywords(&["Vigilance"], CIRDAN)
        .id();
    let keeps = [P0, P1, P2].map(|p| sc.add_creature_to_hand(p, "Keep", 1, 1).id());
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E"]);
    }
    let mut runner = sc.build();
    let card_id = runner.state().objects[&cirdan].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: cirdan,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let Session {
        offers, accepted, ..
    } = play_votes(&mut runner, ballots);
    let state = runner.state();
    let result = Shipwright {
        hands: [0, 1, 2].map(|i| state.players[i].hand.len()),
        put_onto_battlefield: keeps
            .map(|id| state.objects[&id].zone == engine::types::zones::Zone::Battlefield),
        offered_to: accepted,
    };
    (offers, result)
}

#[test]
fn cirdan_draws_per_vote_received_and_lets_each_unvoted_player_put_a_permanent() {
    // P0 → P1, P1 → P1 (a player may vote for themselves), P2 → P0: P1 got
    // two votes, P0 one, P2 none.
    let (offers, result) = cast_cirdan(&["player 2", "player 2", "player 1"]);
    let everyone = options(&["player 1", "player 2", "player 3"]);
    assert_eq!(offers.len(), 3);
    assert_eq!(
        offers[0],
        (P0, everyone.clone()),
        "any player can be voted for"
    );
    assert_eq!(offers[1].1.len(), 3, "P1 is offered itself too");
    assert_eq!(
        result,
        Shipwright {
            // P0: Keep + 1 draw; P1: Keep + 2 draws; P2 put its Keep down.
            hands: [2, 3, 0],
            put_onto_battlefield: [false, false, true],
            offered_to: vec![P2],
        }
    );
}

#[test]
fn cirdan_with_every_vote_on_you_lets_both_opponents_put_a_permanent() {
    let (_, result) = cast_cirdan(&["player 1", "player 1", "player 1"]);
    assert_eq!(
        result,
        Shipwright {
            hands: [4, 0, 0],
            put_onto_battlefield: [false, true, true],
            offered_to: vec![P1, P2],
        }
    );
}

/// Prisoner's Dilemma {3}{R}{R}, verbatim Scryfall Oracle text.
const PRISONERS_DILEMMA: &str = "Each opponent secretly chooses silence or snitch, then the \
choices are revealed. If each opponent chose silence, Prisoner's Dilemma deals 4 damage to each \
of them. If each opponent chose snitch, Prisoner's Dilemma deals 8 damage to each of them. \
Otherwise, Prisoner's Dilemma deals 12 damage to each opponent who chose silence.\nFlashback \
{5}{R}{R}";

/// Four players: P0 casts Prisoner's Dilemma and P1, P2 and P3 choose
/// `choices` in turn order. Returns who was asked and each player's life.
fn cast_prisoners_dilemma(choices: &[&str]) -> (Vec<PlayerId>, [i32; 4]) {
    let mut sc = GameScenario::new_n_player(4, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Prisoner's Dilemma", false, PRISONERS_DILEMMA)
        .id();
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
    let session = play_votes(&mut runner, choices);
    for (_, offered) in &session.offers {
        assert_eq!(offered, &options(&["silence", "snitch"]));
    }
    let asked = session.offers.iter().map(|(player, _)| *player).collect();
    let state = runner.state();
    (asked, [0, 1, 2, 3].map(|i| state.players[i].life))
}

#[test]
fn prisoners_dilemma_deals_4_to_each_opponent_when_all_stay_silent() {
    let (asked, life) = cast_prisoners_dilemma(&["silence", "silence", "silence"]);
    assert_eq!(
        asked,
        vec![P1, P2, PlayerId(3)],
        "only the opponents choose"
    );
    assert_eq!(life, [20, 16, 16, 16]);
}

#[test]
fn prisoners_dilemma_deals_8_to_each_opponent_when_all_snitch() {
    let (_, life) = cast_prisoners_dilemma(&["snitch", "snitch", "snitch"]);
    assert_eq!(life, [20, 12, 12, 12]);
}

#[test]
fn prisoners_dilemma_deals_12_only_to_the_silent_when_the_choices_split() {
    let (_, life) = cast_prisoners_dilemma(&["silence", "snitch", "silence"]);
    assert_eq!(life, [20, 8, 20, 8], "the snitch takes nothing");
}

/// Trial of a Time Lord {1}{W}{W}, verbatim Scryfall Oracle text.
const TRIAL_OF_A_TIME_LORD: &str = "(As this Saga enters and after your draw step, add a lore \
counter. Sacrifice after IV.)\nI, II, III — Exile target nontoken creature an opponent controls \
until this Saga leaves the battlefield.\nIV — Starting with you, each player votes for innocent \
or guilty. If guilty gets more votes, the owner of each card exiled with this Saga puts that card \
on the bottom of their library.";

/// Where each of the three opposing creatures ended up after Trial of a Time
/// Lord's last chapter, and whether the Saga is gone.
#[derive(Debug, PartialEq, Eq)]
struct Trial {
    /// P1's first creature, P2's creature, P1's second creature: their zone
    /// and whether they are the bottom cards of their owner's library.
    creatures: [(Zone, bool); 3],
    saga_gone: bool,
    /// Each player asked to arrange cards put on the bottom of their library,
    /// with how many cards.
    arrangements: Vec<(PlayerId, usize)>,
}

/// Three players. P0 controls Trial of a Time Lord with no lore counter, P1
/// controls Accused A and Accused C, P2 controls Accused B. Chapters I, II and
/// III, on P0's next three turns, exile A, B and then C (the one creature left
/// to target); chapter IV's
/// vote goes `ballots` in turn order from P0.
fn play_trial_of_a_time_lord(ballots: &[&str]) -> (Offers, Trial) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Library Card"; 10]);
    }
    let accused = [
        sc.add_creature(P1, "Accused A", 2, 2).id(),
        sc.add_creature(P2, "Accused B", 2, 2).id(),
        sc.add_creature(P1, "Accused C", 2, 2).id(),
    ];
    let saga = sc
        .add_enchantment_from_oracle(P0, "Trial of a Time Lord", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(TRIAL_OF_A_TIME_LORD)
        .id();
    let mut runner = sc.build();
    {
        // The end of P2's turn: P0's next turn is turn 4.
        let state = runner.state_mut();
        state.turn_number = 3;
        state.active_player = P2;
        state.phase = Phase::End;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    let mut targets = accused.iter();
    let mut ballots = ballots.iter();
    let mut offers = Offers::new();
    let mut arrangements = Vec::new();
    for _ in 0..2000 {
        if runner.state().turn_number >= 14 {
            break;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(
                        *targets.next().expect("a creature for each exile chapter"),
                    )),
                }
            }
            WaitingFor::VoteChoice {
                player, options, ..
            } => {
                offers.push((player, options));
                GameAction::ChooseOption {
                    choice: ballots.next().expect("a ballot for every vote").to_string(),
                }
            }
            waiting => {
                if let WaitingFor::EffectZoneChoice {
                    player,
                    cards,
                    mass_library_order: Some(_),
                    ..
                } = &waiting
                {
                    arrangements.push((*player, cards.len()));
                }
                engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer")
            }
        };
        act(&mut runner, action);
    }
    // Chapter III's only legal target is chosen without a prompt.
    assert!(targets.next().is_some() && targets.next().is_none());
    assert!(ballots.next().is_none(), "every ballot was cast");
    let state = runner.state();
    let creatures = accused.map(|id| {
        let card = &state.objects[&id];
        let library = &state.players[card.owner.0 as usize].library;
        let at_bottom = library.iter().rev().take(2).any(|&bottom| bottom == id);
        (card.zone, at_bottom)
    });
    let saga_gone = state
        .objects
        .get(&saga)
        .is_none_or(|o| o.zone != Zone::Battlefield);
    (
        offers,
        Trial {
            creatures,
            saga_gone,
            arrangements,
        },
    )
}

#[test]
fn trial_of_a_time_lord_guilty_puts_each_exiled_card_on_the_bottom_of_its_owners_library() {
    let (offers, trial) = play_trial_of_a_time_lord(&["guilty", "innocent", "guilty"]);
    assert_eq!(
        offers.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
        vec![P0, P1, P2],
        "starting with you, each player votes"
    );
    assert_eq!(
        trial,
        Trial {
            creatures: [(Zone::Library, true); 3],
            saga_gone: true,
            // P1 owns two of the exiled cards and orders them (CR 401.4).
            arrangements: vec![(P1, 2)],
        },
        "the exiled cards stay in their owners' libraries after the Saga goes"
    );
}

#[test]
fn trial_of_a_time_lord_innocent_returns_the_exiled_cards_when_the_saga_goes() {
    let (_, trial) = play_trial_of_a_time_lord(&["guilty", "innocent", "innocent"]);
    assert_eq!(
        trial,
        Trial {
            creatures: [(Zone::Battlefield, false); 3],
            saga_gone: true,
            arrangements: vec![],
        }
    );
}

// ---------------------------------------------------------------------------
// Cruel Entertainment
// ---------------------------------------------------------------------------

const CRUEL_ENTERTAINMENT: &str = "Choose target player and another target player. The first \
player controls the second player during the second player's next turn, and the second player \
controls the first player during the first player's next turn.";

/// What casting Cruel Entertainment offered and scheduled.
#[derive(Debug, PartialEq, Eq)]
struct CruelEntertainment {
    /// The legal targets of the first and of the second player slot.
    offers: Vec<Vec<TargetRef>>,
    /// Who made the active player's decisions on each of the next three
    /// turns: `(active player, decision controller)`.
    turns: Vec<(PlayerId, Option<PlayerId>)>,
}

/// Three players; P1 has a creature on the battlefield. P0 casts Cruel
/// Entertainment choosing `first` and then `second` (announcing each slot
/// through the target prompt), it resolves, and the game moves through the
/// next three turns.
fn play_cruel_entertainment(first: PlayerId, second: PlayerId) -> CruelEntertainment {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = {
        let mut builder =
            sc.add_spell_to_hand_from_oracle(P0, "Cruel Entertainment", false, CRUEL_ENTERTAINMENT);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 0,
        });
        builder.id()
    };
    let creature = sc.add_creature(P1, "Bystander", 2, 2).id();
    let mut runner = sc.build();
    runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
        ManaType::Black,
        ObjectId(0),
        false,
        vec![],
    ));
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
    let mut offers = Vec::new();
    for pick in [first, second] {
        let WaitingFor::TargetSelection { selection, .. } = runner.state().waiting_for.clone()
        else {
            panic!(
                "expected a target prompt, got {:?}",
                runner.state().waiting_for
            );
        };
        let legal = selection.current_legal_targets;
        assert!(
            !legal.contains(&TargetRef::Object(creature)),
            "a creature is never a legal player target"
        );
        offers.push(legal);
        act(
            &mut runner,
            GameAction::ChooseTarget {
                target: Some(TargetRef::Player(pick)),
            },
        );
    }
    runner.advance_until_stack_empty();
    assert!(
        runner.state().players[0].graveyard.contains(&spell),
        "the spell resolved"
    );
    let mut turns = Vec::new();
    for _ in 0..3 {
        let mut events = Vec::new();
        engine::game::turns::start_next_turn(runner.state_mut(), &mut events);
        turns.push((
            runner.state().active_player,
            runner.state().turn_decision_controller,
        ));
    }
    CruelEntertainment { offers, turns }
}

/// CR 723.1 + CR 723.5: each chosen player controls the other during the
/// other's next turn; the third player's turn is untouched. CR 115.3: the
/// second slot offers every player but the first one chosen.
#[test]
fn cruel_entertainment_makes_two_other_players_control_each_others_turns() {
    let played = play_cruel_entertainment(P1, P2);
    assert_eq!(
        played,
        CruelEntertainment {
            offers: vec![
                vec![
                    TargetRef::Player(P0),
                    TargetRef::Player(P1),
                    TargetRef::Player(P2)
                ],
                vec![TargetRef::Player(P0), TargetRef::Player(P2)],
            ],
            turns: vec![(P1, Some(P2)), (P2, Some(P1)), (P0, None)],
        }
    );
}

/// Control case: the caster as the first player. P0 controls P1's next turn
/// and P1 controls P0's next turn, while P2 keeps their own turn.
#[test]
fn cruel_entertainment_with_its_caster_swaps_turns_with_the_other_player() {
    let played = play_cruel_entertainment(P0, P1);
    assert_eq!(
        played.offers[1],
        vec![TargetRef::Player(P1), TargetRef::Player(P2)]
    );
    assert_eq!(
        played.turns,
        vec![(P1, Some(P0)), (P2, None), (P0, Some(P1))]
    );
}

// ---------------------------------------------------------------------------
// Order of Succession
// ---------------------------------------------------------------------------

const ORDER_OF_SUCCESSION: &str = "Choose left or right. Starting with you and proceeding in the \
chosen direction, each player chooses a creature controlled by the next player in that direction. \
Each player gains control of the creature they chose.";

/// What Order of Succession asked and did.
#[derive(Debug, PartialEq, Eq)]
struct Succession {
    /// Each chooser's prompt, in order: `(chooser, offered creatures)`.
    prompts: Vec<(PlayerId, Vec<String>)>,
    /// Who controls each creature afterwards, by name.
    controllers: Vec<(String, PlayerId)>,
}

/// Three players, each controlling two creatures ("A0"/"B0" for P0, …). P0
/// casts Order of Succession and chooses `direction`; every chooser takes the
/// "A" creature of the player they choose from.
fn play_order_of_succession(direction: &str) -> Succession {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = {
        let mut builder =
            sc.add_spell_to_hand_from_oracle(P0, "Order of Succession", false, ORDER_OF_SUCCESSION);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        });
        builder.id()
    };
    let mut creatures = Vec::new();
    for (seat, p) in [P0, P1, P2].into_iter().enumerate() {
        for letter in ["A", "B"] {
            let name = format!("{letter}{seat}");
            creatures.push((name.clone(), sc.add_creature(p, &name, 2, 2).id()));
        }
    }
    let mut runner = sc.build();
    runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
        ManaType::Blue,
        ObjectId(0),
        false,
        vec![],
    ));
    runner.cast(spell).choose_option(direction).resolve();
    let name_of = |runner: &GameRunner, id: ObjectId| runner.state().objects[&id].name.clone();
    let mut prompts = Vec::new();
    for _ in 0..6 {
        let WaitingFor::EachPlayerCopyChosenSelection {
            player, eligible, ..
        } = runner.state().waiting_for.clone()
        else {
            break;
        };
        let mut offered: Vec<String> = eligible
            .iter()
            .map(|target| match target {
                TargetRef::Object(id) => name_of(&runner, *id),
                TargetRef::Player(p) => panic!("player {p:?} offered"),
            })
            .collect();
        offered.sort();
        let pick = eligible
            .iter()
            .find(|target| {
                matches!(target, TargetRef::Object(id) if name_of(&runner, *id).starts_with('A'))
            })
            .cloned()
            .expect("an A creature");
        prompts.push((player, offered));
        act(
            &mut runner,
            GameAction::SelectTargets {
                targets: vec![pick],
            },
        );
    }
    runner.advance_until_stack_empty();
    let controllers = creatures
        .iter()
        .map(|(name, id)| (name.clone(), runner.state().objects[id].controller))
        .collect();
    Succession {
        prompts,
        controllers,
    }
}

fn controllers(pairs: &[(&str, PlayerId)]) -> Vec<(String, PlayerId)> {
    pairs
        .iter()
        .map(|(name, player)| (name.to_string(), *player))
        .collect()
}

/// CR 102.1 + CR 103.1: choosing left, P0 chooses from P1 (the next player
/// to the left), then P1 from P2, then P2 from P0; each gains control of the
/// creature they chose (CR 613.1b) and the others stay put.
#[test]
fn order_of_succession_left_passes_each_chosen_creature_one_seat_back() {
    let played = play_order_of_succession("Left");
    assert_eq!(
        played.prompts,
        vec![
            (P0, vec!["A1".to_string(), "B1".to_string()]),
            (P1, vec!["A2".to_string(), "B2".to_string()]),
            (P2, vec!["A0".to_string(), "B0".to_string()]),
        ]
    );
    assert_eq!(
        played.controllers,
        controllers(&[
            ("A0", P2),
            ("B0", P0),
            ("A1", P0),
            ("B1", P1),
            ("A2", P1),
            ("B2", P2),
        ])
    );
}

/// Control case: choosing right reverses both the order and the neighbors —
/// P0 chooses from P2, then P2 from P1, then P1 from P0.
#[test]
fn order_of_succession_right_reverses_the_order_and_the_neighbors() {
    let played = play_order_of_succession("Right");
    assert_eq!(
        played.prompts,
        vec![
            (P0, vec!["A2".to_string(), "B2".to_string()]),
            (P2, vec!["A1".to_string(), "B1".to_string()]),
            (P1, vec!["A0".to_string(), "B0".to_string()]),
        ]
    );
    assert_eq!(
        played.controllers,
        controllers(&[
            ("A0", P1),
            ("B0", P0),
            ("A1", P2),
            ("B1", P1),
            ("A2", P0),
            ("B2", P2),
        ])
    );
}

// ---------------------------------------------------------------------------
// Vault 11: Voter's Dilemma
// ---------------------------------------------------------------------------

const VAULT_11: &str = "(As this Saga enters and after your draw step, add a lore counter. \
Sacrifice after III.)\nI — For each opponent, you create a 1/1 white Human Soldier creature \
token.\nII, III — Each player secretly votes for up to one creature, then those votes are \
revealed. If no creature got votes, each player draws a card. Otherwise, destroy each creature \
with the most votes or tied for most votes.";

/// What chapter II of Vault 11 asked and did.
#[derive(Debug, PartialEq, Eq)]
struct VotersDilemma {
    /// Each vote prompt: `(voter, creatures offered, votes the voter may decline)`.
    offers: Vec<(PlayerId, Vec<String>, u32)>,
    /// The creatures still on the battlefield afterwards, by name.
    survivors: Vec<String>,
    /// The cards each player drew while the chapter resolved.
    drawn: [usize; 3],
}

/// Three players, each controlling one creature (Alpha for P0, Beta for P1,
/// Gamma for P2). P0's Vault 11 has one lore counter; P0's next turn adds the
/// second and chapter II resolves. Each ballot is a creature name or "pass".
fn play_vault_11(ballots: &[&str]) -> VotersDilemma {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Library Card"; 10]);
    }
    sc.add_creature(P0, "Alpha", 2, 2);
    sc.add_creature(P1, "Beta", 2, 2);
    sc.add_creature(P2, "Gamma", 2, 2);
    let saga = sc
        .add_enchantment_from_oracle(P0, "Vault 11: Voter's Dilemma", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(VAULT_11)
        .id();
    let mut runner = sc.build();
    {
        // The end of P2's turn, with chapter I already behind the Saga.
        let state = runner.state_mut();
        state
            .objects
            .get_mut(&saga)
            .expect("the Saga")
            .counters
            .insert(CounterType::Lore, 1);
        state.turn_number = 3;
        state.active_player = P2;
        state.phase = Phase::End;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    let hands =
        |runner: &GameRunner| [P0, P1, P2].map(|p| runner.state().players[p.0 as usize].hand.len());
    let mut ballots = ballots.iter();
    let mut offers = Vec::new();
    let mut before = None;
    for _ in 0..500 {
        let state = runner.state();
        let settled = before.is_some()
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. });
        if settled || state.turn_number >= 5 {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::VoteChoice {
                player,
                options,
                optional_votes,
                ..
            } => {
                before.get_or_insert_with(|| hands(&runner));
                offers.push((player, options.clone(), optional_votes));
                match *ballots.next().expect("a ballot for every voter") {
                    "pass" => GameAction::DecideOptionalEffect { accept: false },
                    name => GameAction::SubmitVoteCandidate {
                        candidate_index: options
                            .iter()
                            .position(|option| option == name)
                            .expect("a creature on the ballot")
                            as u32,
                    },
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        act(&mut runner, action);
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
    let before = before.expect("chapter II held a vote");
    let after = hands(&runner);
    let mut survivors: Vec<String> = runner
        .state()
        .battlefield
        .iter()
        .map(|id| runner.state().objects[id].name.clone())
        .filter(|name| ["Alpha", "Beta", "Gamma"].contains(&name.as_str()))
        .collect();
    survivors.sort();
    VotersDilemma {
        offers,
        survivors,
        drawn: [0, 1, 2].map(|i| after[i] - before[i]),
    }
}

fn vault_11_offers(declinable: u32) -> Vec<(PlayerId, Vec<String>, u32)> {
    let creatures = options(&["alpha", "beta", "gamma"]);
    [P0, P1, P2]
        .into_iter()
        .map(|p| (p, creatures.clone(), declinable))
        .collect()
}

/// CR 701.38a + CR 701.8a: each player votes for up to one creature; the
/// creature with the most votes is destroyed and nobody draws.
#[test]
fn vault_11_destroys_the_creature_with_the_most_votes() {
    let played = play_vault_11(&["beta", "gamma", "beta"]);
    assert_eq!(played.offers, vault_11_offers(1));
    assert_eq!(played.survivors, options(&["Alpha", "Gamma"]));
    assert_eq!(played.drawn, [0, 0, 0]);
}

/// Control case: a voter may cast no vote, and every creature tied for the
/// most votes is destroyed.
#[test]
fn vault_11_destroys_each_creature_tied_for_the_most_votes() {
    let played = play_vault_11(&["beta", "pass", "gamma"]);
    assert_eq!(played.survivors, options(&["Alpha"]));
    assert_eq!(played.drawn, [0, 0, 0]);
}

/// CR 608.2c: when no creature got votes, each player draws a card and no
/// creature is destroyed.
#[test]
fn vault_11_with_no_votes_has_each_player_draw() {
    let played = play_vault_11(&["pass", "pass", "pass"]);
    assert_eq!(played.offers, vault_11_offers(1));
    assert_eq!(played.survivors, options(&["Alpha", "Beta", "Gamma"]));
    assert_eq!(played.drawn, [1, 1, 1]);
}

// ---------------------------------------------------------------------------
// Protection Racket
// ---------------------------------------------------------------------------

const PROTECTION_RACKET: &str = "At the beginning of your upkeep, repeat the following process \
for each opponent in turn order. Reveal the top card of your library. That player may pay life \
equal to that card's mana value. If they do, exile that card. Otherwise, put it into your hand.";

/// What Protection Racket's upkeep trigger asked and did.
#[derive(Debug, PartialEq, Eq)]
struct Racket {
    /// Who was asked to pay life, in order.
    asked: Vec<PlayerId>,
    /// Each player's life afterwards.
    life: [i32; 3],
    /// Where the two revealed cards ("Three Drop" on top, "Two Drop" under it) ended up.
    zones: [Zone; 2],
}

/// Three players. P0 controls Protection Racket; the top of P0's library is
/// "Three Drop" ({2}{B}), then "Two Drop" ({1}{B}). P0's upkeep triggers it;
/// each opponent asked to pay answers from `pays`, in order.
fn play_protection_racket(pays: &[bool]) -> Racket {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Library Card"; 5]);
    }
    let two = {
        let mut card = sc.add_spell_to_library_top(P0, "Two Drop", false);
        card.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 1,
        });
        card.id()
    };
    let three = {
        let mut card = sc.add_spell_to_library_top(P0, "Three Drop", false);
        card.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 2,
        });
        card.id()
    };
    sc.add_enchantment_from_oracle(P0, "Protection Racket", PROTECTION_RACKET);
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.turn_number = 3;
        state.active_player = P2;
        state.phase = Phase::End;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    let mut pays = pays.iter();
    let mut asked = Vec::new();
    for _ in 0..300 {
        let state = runner.state();
        if state.turn_number == 4 && state.phase == Phase::Draw {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                asked.push(player);
                GameAction::DecideOptionalEffect {
                    accept: *pays.next().expect("an answer for each opponent"),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        act(&mut runner, action);
    }
    assert!(pays.next().is_none(), "every opponent answered");
    let state = runner.state();
    Racket {
        asked,
        life: [P0, P1, P2].map(|p| state.players[p.0 as usize].life),
        zones: [three, two].map(|id| state.objects[&id].zone),
    }
}

/// CR 101.4 + CR 119.4: in turn order, P1 pays 3 life and exiles Three Drop,
/// then P2 declines and Two Drop goes to P0's hand.
#[test]
fn protection_racket_each_opponent_pays_or_hands_over_the_revealed_card() {
    let played = play_protection_racket(&[true, false]);
    assert_eq!(
        played,
        Racket {
            asked: vec![P1, P2],
            life: [20, 17, 20],
            zones: [Zone::Exile, Zone::Hand],
        }
    );
}

/// Control case: P1 declines (Three Drop goes to P0's hand), P2 pays 2 life
/// and exiles Two Drop.
#[test]
fn protection_racket_declining_puts_the_card_into_its_controllers_hand() {
    let played = play_protection_racket(&[false, true]);
    assert_eq!(
        played,
        Racket {
            asked: vec![P1, P2],
            life: [20, 20, 18],
            zones: [Zone::Hand, Zone::Exile],
        }
    );
}

const BEAMTOWN_BULLIES: &str = "Vigilance, haste\n{T}: Target opponent whose turn it is puts \
target nonlegendary creature card from your graveyard onto the battlefield under their control. \
It gains haste. Goad it. At the beginning of the next end step, exile it. (Until your next turn, \
that creature attacks each combat if able and attacks a player other than you if able.)";

/// What one activation of The Beamtown Bullies offered and did.
#[derive(Debug, PartialEq, Eq)]
struct Bullies {
    /// The players the activation targets ("target opponent whose turn it
    /// is"). With one legal choice the engine takes it without a prompt.
    players: Vec<TargetRef>,
    /// Whether the legendary creature card was offered as the card target.
    legend_offered: bool,
    /// The returned creature after resolution: controller, haste, goaded by P0.
    returned: (PlayerId, bool, bool),
    /// Where the returned creature is once the turn is over.
    after_turn: Zone,
}

/// Three players. P0 controls The Beamtown Bullies; P0's graveyard holds
/// "Grave Bear" and the legendary "Grave Legend". During `active`'s second
/// main phase, P0 activates the ability, targeting the only offered player and
/// Grave Bear. `None` when the activation is refused.
fn play_beamtown_bullies(active: PlayerId) -> Option<Bullies> {
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PostCombatMain);
    for p in [P0, P1, P2] {
        sc.with_library_top(p, &["Library Card"; 5]);
    }
    let bullies = {
        let mut card =
            sc.add_creature_from_oracle(P0, "The Beamtown Bullies", 4, 4, BEAMTOWN_BULLIES);
        card.as_legendary();
        card.id()
    };
    let bear = sc.add_creature_to_graveyard(P0, "Grave Bear", 2, 2).id();
    let legend = {
        let mut card = sc.add_creature_to_graveyard(P0, "Grave Legend", 3, 3);
        card.as_legendary();
        card.id()
    };
    let mut runner = sc.build();
    let turn = {
        let state = runner.state_mut();
        state.turn_number = 2;
        state.active_player = active;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
        state.turn_number
    };
    runner
        .act(GameAction::ActivateAbility {
            source_id: bullies,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .ok()?;
    let mut players = Vec::new();
    let mut legend_offered = false;
    let mut returned = None;
    for _ in 0..300 {
        let state = runner.state();
        if state.turn_number > turn {
            break;
        }
        if let Some(ability) = state.stack.back().and_then(|entry| entry.ability()) {
            let mut announced = Some(ability);
            while let Some(ability) = announced {
                for target in &ability.targets {
                    if matches!(target, TargetRef::Player(_)) && !players.contains(target) {
                        players.push(target.clone());
                    }
                }
                announced = ability.sub_ability.as_deref();
            }
        }
        if returned.is_none()
            && state.stack.is_empty()
            && state.objects[&bear].zone == Zone::Battlefield
        {
            let obj = &state.objects[&bear];
            returned = Some((
                obj.controller,
                engine::game::keywords::has_keyword(obj, &engine::types::keywords::Keyword::Haste),
                obj.goaded_by.contains(&P0),
            ));
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::TargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let legal = target_slots[selection.current_slot].legal_targets.clone();
                assert!(
                    !legal.iter().any(|t| matches!(t, TargetRef::Player(_))),
                    "the only legal player is chosen without a prompt: {legal:?}"
                );
                legend_offered = legal.contains(&TargetRef::Object(legend));
                let target = Some(TargetRef::Object(bear));
                GameAction::ChooseTarget { target }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        act(&mut runner, action);
    }
    Some(Bullies {
        players,
        legend_offered,
        returned: returned.expect("the creature card was put onto the battlefield"),
        after_turn: runner.state().objects[&bear].zone,
    })
}

/// CR 102.1 + CR 110.2a + CR 701.15a: on P1's turn only P1 can be targeted;
/// Grave Bear enters under P1's control with haste, goaded by P0, and is
/// exiled at the end step. The legendary card is never a legal target.
#[test]
fn beamtown_bullies_gives_the_active_opponent_a_goaded_creature_until_the_end_step() {
    assert_eq!(
        play_beamtown_bullies(P1),
        Some(Bullies {
            players: vec![TargetRef::Player(P1)],
            legend_offered: false,
            returned: (P1, true, true),
            after_turn: Zone::Exile,
        })
    );
}

/// Control cases: on P2's turn only P2 can be targeted and gets the creature;
/// on its controller's own turn no opponent's turn it is, so it can't be
/// activated.
#[test]
fn beamtown_bullies_targets_only_the_opponent_whose_turn_it_is() {
    assert_eq!(
        play_beamtown_bullies(P2),
        Some(Bullies {
            players: vec![TargetRef::Player(P2)],
            legend_offered: false,
            returned: (P2, true, true),
            after_turn: Zone::Exile,
        })
    );
    assert_eq!(play_beamtown_bullies(P0), None);
}

const VAULT_112: &str = "(As this Saga enters and after your draw step, add a lore counter. \
Sacrifice after III.)\nI, II — Tap up to one target creature and put a stun counter on it. You \
get {E}{E} (two energy counters).\nIII — Pay any amount of {E}. If you paid one or more {E} this \
way, shuffle your library, then exile that many cards from the top. You may play one of those \
cards without paying its mana cost.";

/// What Vault 112's chapter III did.
#[derive(Debug, PartialEq, Eq)]
struct Simulation {
    /// P0's energy afterwards.
    energy: u32,
    /// The cards offered by the play window.
    offered: usize,
    /// How many of P0's six Big Ogres ended in each of library, exile and
    /// battlefield.
    ogres: [usize; 3],
}

/// Two players. P0 controls Vault 112 with two lore counters, has 3 energy,
/// and a library of six Big Ogres ({5}{R} 5/5) — six lands when `lands`. P0's
/// precombat main adds the third counter; chapter III pays `paid` energy and
/// plays the first offered card.
fn play_vault_112(paid: u32, lands: bool) -> Simulation {
    let mut sc = GameScenario::new_n_player(2, 28);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Library Card"; 5]);
    let ogres: Vec<ObjectId> = (0..6)
        .map(|_| {
            if lands {
                return sc.add_land_to_library_top(P0, "Big Ogre").id();
            }
            let mut card = sc.add_creature_to_library_top(P0, "Big Ogre", 5, 5);
            card.with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 5,
            });
            card.id()
        })
        .collect();
    let saga = sc
        .add_enchantment_from_oracle(P0, "Vault 112: Sadistic Simulation", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(VAULT_112)
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state
            .objects
            .get_mut(&saga)
            .unwrap()
            .counters
            .insert(CounterType::Lore, 2);
        state.players[0].energy = 3;
        state.turn_number = 3;
        state.active_player = P1;
        state.phase = Phase::End;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let mut offered = 0;
    let mut answered = false;
    for _ in 0..300 {
        let state = runner.state();
        if answered
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::PayAmountChoice { .. } => {
                answered = true;
                GameAction::SubmitPayAmount { amount: paid }
            }
            WaitingFor::CastOffer {
                kind: engine::types::game_state::CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => {
                offered = candidates.len();
                GameAction::FreeCastWindowChoice {
                    selection: candidates.first().copied(),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        act(&mut runner, action);
    }
    assert!(answered, "chapter III asked how much energy to pay");
    let state = runner.state();
    let count = |zone: Zone| {
        ogres
            .iter()
            .filter(|id| state.objects[*id].zone == zone)
            .count()
    };
    Simulation {
        energy: state.players[0].energy,
        offered,
        ogres: [
            count(Zone::Library) + count(Zone::Hand),
            count(Zone::Exile),
            count(Zone::Battlefield),
        ],
    }
}

/// CR 107.14 + CR 608.2g: paying 2 energy exiles two cards from the top after
/// the shuffle and plays one of them free; the other stays in exile. (One Big
/// Ogre was drawn in the draw step, so five remain in the library or hand.)
#[test]
fn vault_112_exiles_as_many_cards_as_energy_paid_and_plays_one_free() {
    assert_eq!(
        play_vault_112(2, false),
        Simulation {
            energy: 1,
            offered: 2,
            ogres: [4, 1, 1],
        }
    );
}

/// CR 305.2a: the card played this way may be a land, played as
/// the ability resolves while P0 still has a land play this turn.
#[test]
fn vault_112_can_play_an_exiled_land() {
    assert_eq!(
        play_vault_112(2, true),
        Simulation {
            energy: 1,
            offered: 2,
            ogres: [4, 1, 1],
        }
    );
}

/// Control case: paying no energy shuffles nothing, exiles nothing and plays
/// nothing.
#[test]
fn vault_112_paying_no_energy_does_nothing() {
    assert_eq!(
        play_vault_112(0, false),
        Simulation {
            energy: 3,
            offered: 0,
            ogres: [6, 0, 0],
        }
    );
}

const SQUEES_REVENGE: &str = "Choose a number. Flip a coin that many times or until you lose a \
flip, whichever comes first. If you win all the flips, draw two cards for each flip.";

/// What one Squee's Revenge did.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Revenge {
    /// The results of the coins P0 flipped, in order.
    flips: Vec<bool>,
    /// The cards P0 drew.
    drawn: usize,
}

/// P0 casts Squee's Revenge (seeded game `seed`) and chooses `number`.
fn cast_squees_revenge(seed: u64, number: u32) -> Revenge {
    let mut sc = GameScenario::new_n_player(2, seed);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Squee's Revenge", false, SQUEES_REVENGE)
        .id();
    sc.with_library_top(P0, &["Library Card"; 12]);
    let mut runner = sc.build();
    let hand_before = runner.state().players[0].hand.len() - 1;
    let card_id = runner.state().objects[&spell].card_id;
    let mut flips = Vec::new();
    let mut events = runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast Squee's Revenge")
        .events;
    for _ in 0..40 {
        flips.extend(events.iter().filter_map(|event| match event {
            GameEvent::CoinFlipped { won, .. } => Some(*won),
            _ => None,
        }));
        let state = runner.state();
        if state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match state.waiting_for.clone() {
            // CR 107.1c: the open number choice is answered directly.
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: number.to_string(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        events = runner.act(action).expect("answer").events;
    }
    Revenge {
        flips,
        drawn: runner.state().players[0].hand.len() - hand_before,
    }
}

/// CR 705.2 + CR 608.2c: choosing 2, the coin is flipped twice or until the
/// first lost flip; winning both draws four cards, losing one draws none. Over
/// several seeded games both outcomes happen, and every game keeps the rule.
#[test]
fn squees_revenge_flips_that_many_times_or_until_a_loss() {
    let games: Vec<Revenge> = (0..24).map(|seed| cast_squees_revenge(seed, 2)).collect();
    for game in &games {
        let won_all = game.flips == [true, true];
        let stopped_at_loss = matches!(game.flips.as_slice(), [false] | [true, false]);
        assert!(won_all || stopped_at_loss, "flips {:?}", game.flips);
        assert_eq!(game.drawn, if won_all { 4 } else { 0 }, "{game:?}");
    }
    assert!(games.iter().any(|game| game.drawn == 4), "{games:?}");
    assert!(games.iter().any(|game| game.drawn == 0), "{games:?}");
}

/// Control case: choosing 0 flips no coin and draws nothing.
#[test]
fn squees_revenge_choosing_zero_flips_nothing() {
    assert_eq!(
        cast_squees_revenge(28, 0),
        Revenge {
            flips: vec![],
            drawn: 0,
        }
    );
}

const EXPERT_LEVEL_SAFE: &str = "When this artifact enters, exile the top two cards of your \
library face down.\n{1}, {T}: You and target opponent each secretly choose 1, 2, or 3. Then \
those choices are revealed. If they match, sacrifice this artifact and put all cards exiled \
with it into their owners' hands. Otherwise, exile the top card of your library face down.";

/// What cracking Expert-Level Safe did.
#[derive(Debug, PartialEq, Eq)]
struct SafeCrack {
    /// The players asked to choose, in order.
    choosers: Vec<PlayerId>,
    /// The cards exiled face down with the safe before the activation.
    exiled_before: usize,
    /// Whether the safe is still on the battlefield afterwards.
    safe_remains: bool,
    /// The cards exiled face down with the safe afterwards.
    exiled_after: usize,
    /// The library cards in P0's hand afterwards.
    in_hand: usize,
}

/// Three players. P0 casts Expert-Level Safe (its ETB exiles two cards face
/// down), then activates it targeting P2; P0 and P2 choose `choices`.
fn crack_expert_level_safe(choices: [&str; 2]) -> SafeCrack {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let safe = sc
        .add_artifact_to_hand_from_oracle(P0, "Expert-Level Safe", EXPERT_LEVEL_SAFE)
        .id();
    let library: Vec<ObjectId> = (0..6)
        .map(|_| {
            sc.add_creature_to_library_top(P0, "Library Card", 1, 1)
                .id()
        })
        .collect();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&safe].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: safe,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..20 {
        let state = runner.state();
        if state.stack.is_empty() && state.objects[&safe].zone == Zone::Battlefield {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    let exiled_with_safe = |state: &engine::types::game_state::GameState| {
        library
            .iter()
            .filter(|id| {
                let card = &state.objects[*id];
                card.zone == Zone::Exile && card.face_down
            })
            .count()
    };
    let exiled_before = exiled_with_safe(runner.state());
    runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
        ManaType::Colorless,
        ObjectId(0),
        false,
        vec![],
    ));
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: safe,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    let mut choosers = Vec::new();
    let mut choices = choices.iter();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P2)],
            },
            WaitingFor::VoteChoice { player, .. } => {
                choosers.push(player);
                GameAction::ChooseOption {
                    choice: choices
                        .next()
                        .expect("a choice for every chooser")
                        .to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    SafeCrack {
        choosers,
        exiled_before,
        safe_remains: state.objects[&safe].zone == Zone::Battlefield,
        exiled_after: exiled_with_safe(state),
        in_hand: library
            .iter()
            .filter(|id| state.objects[*id].zone == Zone::Hand)
            .count(),
    }
}

/// CR 607.2a + CR 701.38c: P0 and the targeted P2 each choose; matching
/// choices sacrifice the safe and put the two cards exiled with it into P0's
/// hand. P1, not targeted, chooses nothing.
#[test]
fn expert_level_safe_opens_when_the_choices_match() {
    assert_eq!(
        crack_expert_level_safe(["2", "2"]),
        SafeCrack {
            choosers: vec![P0, P2],
            exiled_before: 2,
            safe_remains: false,
            exiled_after: 0,
            in_hand: 2,
        }
    );
}

/// Control case: different choices keep the safe and exile one more card face
/// down with it.
#[test]
fn expert_level_safe_exiles_another_card_when_the_choices_differ() {
    assert_eq!(
        crack_expert_level_safe(["1", "3"]),
        SafeCrack {
            choosers: vec![P0, P2],
            exiled_before: 2,
            safe_remains: true,
            exiled_after: 3,
            in_hand: 0,
        }
    );
}
