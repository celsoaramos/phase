//! Cobertura 31/12, faixa A (jogadores e escolhas), bloco 39: cartas da fila
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::AbilityCost;
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::game_state::{CastPaymentMode, PileSide, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// What an opponent does when its turn to answer the offer comes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Answer {
    Discard(ObjectId),
    Sacrifice(ObjectId),
    Decline,
}

/// The prompts the offer raised, in order: who was asked, and what they could
/// choose (`true` for discard, `false` for sacrifice).
#[derive(Debug, Default)]
struct Offer {
    asked: Vec<(PlayerId, Vec<bool>)>,
    /// Life totals and hand sizes when each seat after the first was asked.
    seen_before_answer: Vec<(PlayerId, Vec<i32>, Vec<usize>)>,
}

fn lives(runner: &GameRunner) -> Vec<i32> {
    runner.state().players.iter().map(|p| p.life).collect()
}

fn hands(runner: &GameRunner) -> Vec<usize> {
    runner
        .state()
        .players
        .iter()
        .map(|p| p.hand.len())
        .collect()
}

fn cost_is_discard(cost: &AbilityCost) -> Option<bool> {
    match cost {
        AbilityCost::Discard { .. } => Some(true),
        AbilityCost::Sacrifice(_) => Some(false),
        _ => None,
    }
}

/// Moves to P0's end step and resolves the trigger, answering each opponent's
/// offer with `answers`.
fn run_end_step(runner: &mut GameRunner, answers: &[(PlayerId, Answer)]) -> Offer {
    let answer_for = |player: PlayerId| {
        answers
            .iter()
            .find(|(seat, _)| *seat == player)
            .map(|(_, answer)| *answer)
            .unwrap_or_else(|| panic!("no answer for {player:?}"))
    };
    let mut offer = Offer::default();
    runner.advance_to_end_step();
    assert_eq!(runner.state().phase, Phase::End);
    for _ in 0..100 {
        let waiting = runner.state().waiting_for.clone();
        let action = match &waiting {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offer,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::UnlessPaymentChooseCost { player, costs, .. } => {
                let kinds: Vec<bool> = costs.iter().filter_map(cost_is_discard).collect();
                if !offer.asked.is_empty() {
                    offer
                        .seen_before_answer
                        .push((*player, lives(runner), hands(runner)));
                }
                offer.asked.push((*player, kinds));
                let choice = match answer_for(*player) {
                    Answer::Decline => UnlessCostBranch::Decline,
                    Answer::Discard(_) => UnlessCostBranch::Pay {
                        index: costs
                            .iter()
                            .position(|c| cost_is_discard(c) == Some(true))
                            .expect("discard is offered"),
                    },
                    Answer::Sacrifice(_) => UnlessCostBranch::Pay {
                        index: costs
                            .iter()
                            .position(|c| cost_is_discard(c) == Some(false))
                            .expect("sacrifice is offered"),
                    },
                };
                GameAction::ChooseUnlessCostBranch { choice }
            }
            WaitingFor::UnlessPayment { player, cost, .. } => {
                if !offer.asked.is_empty() {
                    offer
                        .seen_before_answer
                        .push((*player, lives(runner), hands(runner)));
                }
                let kind = cost_is_discard(cost).expect("a discard or a sacrifice");
                offer.asked.push((*player, vec![kind]));
                let pay = match answer_for(*player) {
                    Answer::Decline => false,
                    Answer::Discard(_) => kind,
                    Answer::Sacrifice(_) => !kind,
                };
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::WardDiscardChoice { player, cards, .. } => {
                let Answer::Discard(card) = answer_for(*player) else {
                    panic!("{player:?} was asked to discard");
                };
                assert!(cards.contains(&card), "{card:?} in {cards:?}");
                GameAction::SelectCards { cards: vec![card] }
            }
            WaitingFor::WardSacrificeChoice {
                player, permanents, ..
            } => {
                let Answer::Sacrifice(permanent) = answer_for(*player) else {
                    panic!("{player:?} was asked to sacrifice");
                };
                assert!(
                    permanents.contains(&permanent),
                    "{permanent:?} in {permanents:?}"
                );
                GameAction::SelectCards {
                    cards: vec![permanent],
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the end step trigger never finished");
}

// ── Zoyowa Lava-Tongue ──────────────────────────────────────────────────────

const ZOYOWA: &str = "Deathtouch\nAt the beginning of your end step, if you descended this turn, each opponent may discard a card or sacrifice a permanent of their choice. Zoyowa deals 3 damage to each opponent who didn't. (You descended if a permanent card was put into your graveyard from anywhere.)";

struct Table {
    runner: GameRunner,
    p1_card: ObjectId,
    p1_bears: ObjectId,
    p2_card: Option<ObjectId>,
    p2_land: Option<ObjectId>,
}

/// Three players. P0 controls the creature built from `text`; P1 holds a card
/// and controls a creature; P2 holds a card and controls a land unless `p2_empty`.
fn table(name: &str, text: &str, power: i32, p2_empty: bool, descended: bool) -> Table {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PostCombatMain);
    sc.add_creature_from_oracle(P0, name, power, 4, text);
    let p1_card = sc.add_land_to_hand(P1, "Island").id();
    let p1_bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let (p2_card, p2_land) = if p2_empty {
        (None, None)
    } else {
        (
            Some(sc.add_land_to_hand(P2, "Forest").id()),
            Some(sc.add_land(P2, "Forest").id()),
        )
    };
    for player in [P0, P1, P2] {
        sc.with_library_top(player, &["Swamp"; 5]);
    }
    let mut runner = sc.build();
    // CR 700.11: a permanent card was put into P0's graveyard this turn.
    runner.state_mut().players[P0.0 as usize].descended_this_turn = descended;
    Table {
        runner,
        p1_card,
        p1_bears,
        p2_card,
        p2_land,
    }
}

/// CR 101.4 + CR 608.2d: each opponent chooses in turn order before anything
/// happens; one discards, the other declines and is dealt 3 damage.
#[test]
fn zoyowa_damages_only_the_opponent_who_declined() {
    let mut t = table("Zoyowa Lava-Tongue", ZOYOWA, 2, false, true);
    let card = t.p1_card;
    let offer = run_end_step(
        &mut t.runner,
        &[(P1, Answer::Discard(card)), (P2, Answer::Decline)],
    );
    assert_eq!(
        offer.asked,
        vec![(P1, vec![true, false]), (P2, vec![true, false])],
        "both opponents are offered both options, in turn order; the controller is not"
    );
    // CR 101.4: P2 chooses before P1's discard happens.
    assert_eq!(
        offer.seen_before_answer,
        vec![(P2, vec![20, 20, 20], vec![0, 1, 1])]
    );
    assert_eq!(t.runner.state().objects[&card].zone, Zone::Graveyard);
    assert_eq!(
        lives(&t.runner),
        vec![20, 20, 17],
        "only P2 is dealt 3 damage"
    );
    assert_eq!(
        t.runner.state().objects[&t.p1_bears].zone,
        Zone::Battlefield
    );
}

/// A sacrifice is taking the offer too; the opponent who sacrificed is spared.
#[test]
fn zoyowa_spares_the_opponent_who_sacrificed() {
    let mut t = table("Zoyowa Lava-Tongue", ZOYOWA, 2, false, true);
    let bears = t.p1_bears;
    let land = t.p2_land.expect("P2 controls a land");
    let offer = run_end_step(
        &mut t.runner,
        &[
            (P1, Answer::Sacrifice(bears)),
            (P2, Answer::Sacrifice(land)),
        ],
    );
    assert_eq!(offer.asked.len(), 2);
    assert_eq!(t.runner.state().objects[&bears].zone, Zone::Graveyard);
    assert_eq!(t.runner.state().objects[&land].zone, Zone::Graveyard);
    assert_eq!(lives(&t.runner), vec![20, 20, 20], "no one is dealt damage");
    assert_eq!(hands(&t.runner), vec![0, 1, 1]);
}

/// Ruling: an opponent with no card in hand and no permanent can't take either
/// option (CR 608.2d), so it is not asked and is dealt 3 damage.
#[test]
fn zoyowa_damages_an_opponent_who_could_take_neither_option() {
    let mut t = table("Zoyowa Lava-Tongue", ZOYOWA, 2, true, true);
    let card = t.p1_card;
    let offer = run_end_step(&mut t.runner, &[(P1, Answer::Discard(card))]);
    assert_eq!(
        offer.asked,
        vec![(P1, vec![true, false])],
        "P2 is never asked"
    );
    assert_eq!(lives(&t.runner), vec![20, 20, 17]);
}

/// Control: both opponents decline, both are dealt 3 damage; the controller never.
#[test]
fn zoyowa_damages_every_opponent_who_declined() {
    let mut t = table("Zoyowa Lava-Tongue", ZOYOWA, 2, false, true);
    run_end_step(
        &mut t.runner,
        &[(P1, Answer::Decline), (P2, Answer::Decline)],
    );
    assert_eq!(lives(&t.runner), vec![20, 17, 17]);
    assert_eq!(hands(&t.runner), vec![0, 1, 1]);
    let _ = t.p2_card;
}

/// Control: without descending this turn the ability doesn't trigger.
#[test]
fn zoyowa_does_nothing_if_you_did_not_descend() {
    let mut t = table("Zoyowa Lava-Tongue", ZOYOWA, 2, false, false);
    let offer = run_end_step(&mut t.runner, &[]);
    assert!(offer.asked.is_empty());
    assert_eq!(lives(&t.runner), vec![20, 20, 20]);
}

// ── Osseous Sticktwister ────────────────────────────────────────────────────

const OSSEOUS: &str = "Lifelink\nDelirium — At the beginning of your end step, if there are four or more card types among cards in your graveyard, each opponent may sacrifice a nonland permanent of their choice or discard a card. Then this creature deals damage equal to its power to each opponent who didn't sacrifice a permanent or discard a card this way.";

/// Puts an artifact, a creature, an instant and a land card into P0's graveyard:
/// four card types, the delirium condition.
fn give_delirium(sc: &mut GameScenario) {
    sc.add_artifact_to_graveyard(P0, "Ornithopter");
    sc.add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2);
    sc.add_spell_to_graveyard(P0, "Lightning Bolt", true);
    sc.add_land_to_graveyard(P0, "Swamp");
}

fn osseous_table(delirium: bool) -> Table {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PostCombatMain);
    sc.add_creature_from_oracle(P0, "Osseous Sticktwister", 3, 3, OSSEOUS);
    if delirium {
        give_delirium(&mut sc);
    }
    let p1_card = sc.add_land_to_hand(P1, "Island").id();
    let p1_bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let p2_card = sc.add_land_to_hand(P2, "Forest").id();
    let p2_land = sc.add_land(P2, "Forest").id();
    for player in [P0, P1, P2] {
        sc.with_library_top(player, &["Swamp"; 5]);
    }
    Table {
        runner: sc.build(),
        p1_card,
        p1_bears,
        p2_card: Some(p2_card),
        p2_land: Some(p2_land),
    }
}

/// The restated offer ("who didn't sacrifice a permanent or discard a card this
/// way") names the opponents who declined. P2 controls only a land, so it can
/// only discard (a nonland permanent); it declines and is dealt 3 (the power).
#[test]
fn osseous_sticktwister_damages_the_opponent_who_declined() {
    let mut t = osseous_table(true);
    let bears = t.p1_bears;
    let offer = run_end_step(
        &mut t.runner,
        &[(P1, Answer::Sacrifice(bears)), (P2, Answer::Decline)],
    );
    assert_eq!(
        offer.asked,
        vec![(P1, vec![false, true]), (P2, vec![true])],
        "P2's only permanent is a land, so only the discard is offered to it"
    );
    assert_eq!(t.runner.state().objects[&bears].zone, Zone::Graveyard);
    assert_eq!(lives(&t.runner)[1..], [20, 17]);
    assert_eq!(
        t.runner.state().objects[&t.p2_land.unwrap()].zone,
        Zone::Battlefield
    );
}

/// The discard is taking the offer: P2 discards and no opponent is dealt damage.
#[test]
fn osseous_sticktwister_spares_the_opponents_who_took_an_option() {
    let mut t = osseous_table(true);
    let card = t.p1_card;
    let p2_card = t.p2_card.unwrap();
    run_end_step(
        &mut t.runner,
        &[(P1, Answer::Discard(card)), (P2, Answer::Discard(p2_card))],
    );
    assert_eq!(lives(&t.runner), vec![20, 20, 20]);
    assert_eq!(hands(&t.runner)[1..], [0, 0]);
}

/// Control: without delirium nothing happens.
#[test]
fn osseous_sticktwister_needs_delirium() {
    let mut t = osseous_table(false);
    let offer = run_end_step(&mut t.runner, &[]);
    assert!(offer.asked.is_empty());
    assert_eq!(lives(&t.runner), vec![20, 20, 20]);
}

// ── Death or Glory ──────────────────────────────────────────────────────────

const DEATH_OR_GLORY: &str = "Separate all creature cards in your graveyard into two piles. Exile the pile of an opponent's choice and return the other to the battlefield.";

struct GloryRun {
    zones: Vec<Zone>,
    separated: Vec<(PlayerId, Vec<ObjectId>)>,
    opponents_offered: Vec<PlayerId>,
    chose: Vec<PlayerId>,
}

/// P0's graveyard holds three creature cards and a land card. P0 puts
/// `pile_a` in pile A and the rest in pile B, picks `opponent` to choose, and
/// that opponent chooses `pick`. Returns the zones of [bears, ogre, giant, land].
fn death_or_glory(pile_a_names: &[&str], opponent: PlayerId, pick: PileSide) -> GloryRun {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let bears = sc.add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2).id();
    let ogre = sc.add_creature_to_graveyard(P0, "Gray Ogre", 2, 2).id();
    let giant = sc.add_creature_to_graveyard(P0, "Hill Giant", 3, 3).id();
    let land = sc.add_land_to_graveyard(P0, "Plains").id();
    let p1_bears = sc.add_creature_to_graveyard(P1, "Grizzly Bears", 2, 2).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Death or Glory", false, DEATH_OR_GLORY)
        .id();
    let named = [
        ("Grizzly Bears", bears),
        ("Gray Ogre", ogre),
        ("Hill Giant", giant),
    ];
    let pile_a: Vec<ObjectId> = pile_a_names
        .iter()
        .map(|name| named.iter().find(|(n, _)| n == name).unwrap().1)
        .collect();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut run = GloryRun {
        zones: vec![],
        separated: vec![],
        opponents_offered: vec![],
        chose: vec![],
    };
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                run.separated
                    .push((player, eligible.iter().copied().collect()));
                GameAction::SubmitPilePartition {
                    pile_a: pile_a.clone(),
                }
            }
            WaitingFor::SeparatePilesChooseOpponent {
                player, candidates, ..
            } => {
                assert_eq!(player, P0, "the caster picks the choosing opponent");
                run.opponents_offered = candidates.clone();
                GameAction::ChoosePileOpponent { opponent }
            }
            WaitingFor::SeparatePilesChoice { player, .. } => {
                run.chose.push(player);
                GameAction::ChoosePile { pile: pick }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    run.zones = [bears, ogre, giant, land, p1_bears]
        .iter()
        .map(|id| state.objects[id].zone)
        .collect();
    run
}

/// CR 404.1 + CR 700.3 + CR 608.2d: P0 separates the creature cards in their
/// graveyard (not the land card, not another player's); the opponent P0 picks
/// chooses the pile that is exiled, and the other pile returns to the
/// battlefield.
#[test]
fn death_or_glory_exiles_the_pile_the_opponent_chooses_and_returns_the_other() {
    let run = death_or_glory(&["Grizzly Bears"], P2, PileSide::B);
    assert_eq!(run.separated.len(), 1);
    assert_eq!(run.separated[0].0, P0, "the caster separates");
    assert_eq!(
        run.separated[0].1.len(),
        3,
        "only the caster's creature cards"
    );
    assert_eq!(run.opponents_offered, vec![P1, P2]);
    assert_eq!(run.chose, vec![P2], "the picked opponent chooses the pile");
    assert_eq!(
        run.zones,
        vec![
            Zone::Battlefield,
            Zone::Exile,
            Zone::Exile,
            Zone::Graveyard,
            Zone::Graveyard
        ],
        "pile B is exiled, pile A returns; the land card and P1's card stay"
    );
}

/// Control: the opponent chooses the other pile, so the other cards move.
#[test]
fn death_or_glory_returns_the_pile_the_opponent_did_not_choose() {
    let run = death_or_glory(&["Grizzly Bears"], P1, PileSide::A);
    assert_eq!(run.chose, vec![P1]);
    assert_eq!(
        run.zones[..3],
        [Zone::Exile, Zone::Battlefield, Zone::Battlefield]
    );
}

/// CR 700.3d: a pile may be empty; choosing the empty pile returns every
/// creature card.
#[test]
fn death_or_glory_with_an_empty_pile_chosen_returns_everything() {
    let run = death_or_glory(&[], P1, PileSide::A);
    assert_eq!(
        run.zones[..3],
        [Zone::Battlefield, Zone::Battlefield, Zone::Battlefield]
    );
}
