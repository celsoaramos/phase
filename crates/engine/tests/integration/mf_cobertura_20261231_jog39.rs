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
use engine::types::{CardFace, CardType, CoreType};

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

// ── Fight or Flight / Stand or Fall ─────────────────────────────────────────

const FIGHT_OR_FLIGHT: &str = "At the beginning of combat on each opponent's turn, separate all creatures that player controls into two piles. Only creatures in the pile of their choice can attack this turn.";

const STAND_OR_FALL: &str = "At the beginning of combat on your turn, for each defending player, separate all creatures that player controls into two piles and that player chooses one. Only creatures in the chosen piles can block this turn.";

/// Who did what at the pile prompts: the separations (separator, eligible)
/// and the choices (chooser).
#[derive(Debug, Default)]
struct PileRun {
    separated: Vec<(PlayerId, Vec<ObjectId>)>,
    chose: Vec<PlayerId>,
}

/// Answers the pile prompts, and passes priority, until `stop` holds: each
/// separation puts the offered creatures of `pile_a` into pile A, and each
/// choice takes `pick`.
fn drive_piles(
    runner: &mut GameRunner,
    run: &mut PileRun,
    pile_a: &[ObjectId],
    pick: PileSide,
    stop: impl Fn(&GameRunner, &PileRun) -> bool,
) {
    for _ in 0..60 {
        if stop(runner, run) {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                run.separated
                    .push((player, eligible.iter().copied().collect()));
                GameAction::SubmitPilePartition {
                    pile_a: pile_a
                        .iter()
                        .copied()
                        .filter(|id| eligible.contains(id))
                        .collect(),
                }
            }
            WaitingFor::SeparatePilesChoice { player, .. } => {
                run.chose.push(player);
                GameAction::ChoosePile { pile: pick }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the prompts never reached the stop");
}

fn piles_done(runner: &GameRunner, run: &PileRun) -> bool {
    !run.chose.is_empty()
        && runner.state().stack.is_empty()
        && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
}

fn at_attacks(runner: &GameRunner, _: &PileRun) -> bool {
    matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    )
}

fn valid_attackers(runner: &GameRunner) -> Vec<ObjectId> {
    match &runner.state().waiting_for {
        WaitingFor::DeclareAttackers {
            valid_attacker_ids, ..
        } => valid_attacker_ids.clone(),
        other => panic!("expected the attack declaration, got {other:?}"),
    }
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort();
    ids
}

fn enter_battlefield(runner: &mut GameRunner, id: ObjectId) {
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), id, Zone::Battlefield, &mut events);
    runner.state_mut().layers_dirty.mark_full();
}

struct FlightTable {
    runner: GameRunner,
    bears: ObjectId,
    ogre: ObjectId,
    giant: ObjectId,
    late: ObjectId,
}

/// Three players; P0 controls Fight or Flight. It is `active`'s turn. P1
/// controls three creatures and holds a creature card with haste; P2 controls
/// a creature.
fn flight_table(active: PlayerId) -> FlightTable {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Fight or Flight", FIGHT_OR_FLIGHT);
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let ogre = sc.add_creature(P1, "Gray Ogre", 2, 2).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let late = sc
        .add_creature_to_hand(P1, "Raging Goblin", 1, 1)
        .haste()
        .id();
    sc.add_creature(P2, "Grizzly Bears", 2, 2);
    sc.add_creature(P0, "Grizzly Bears", 2, 2);
    let mut runner = sc.build();
    runner.state_mut().active_player = active;
    runner.state_mut().priority_player = active;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: active };
    FlightTable {
        runner,
        bears,
        ogre,
        giant,
        late,
    }
}

/// CR 700.3 + CR 508.1c: at the beginning of combat on P1's turn, P0 separates
/// P1's creatures (not P2's), P1 picks a pile, and only the creatures of that
/// pile can attack. A creature that enters afterward was in no pile and can't
/// attack either (Fight or Flight ruling, CR 611.2c).
#[test]
fn fight_or_flight_lets_only_the_chosen_pile_attack() {
    let mut t = flight_table(P1);
    let (bears, ogre, giant, late) = (t.bears, t.ogre, t.giant, t.late);
    t.runner.advance_to_phase(Phase::BeginCombat);
    let mut run = PileRun::default();
    drive_piles(&mut t.runner, &mut run, &[bears], PileSide::B, piles_done);
    assert_eq!(run.separated.len(), 1);
    assert_eq!(
        run.separated[0].0, P0,
        "Fight or Flight's controller separates"
    );
    assert_eq!(
        sorted(run.separated[0].1.clone()),
        sorted(vec![bears, ogre, giant]),
        "only the active player's creatures are separated"
    );
    assert_eq!(run.chose, vec![P1], "that player chooses the pile");
    enter_battlefield(&mut t.runner, late);
    drive_piles(&mut t.runner, &mut run, &[], PileSide::A, at_attacks);
    assert_eq!(
        sorted(valid_attackers(&t.runner)),
        sorted(vec![ogre, giant]),
        "the other pile and the creature that entered later can't attack"
    );
    assert!(t
        .runner
        .declare_attackers(&[(bears, engine::game::combat::AttackTarget::Player(P0))])
        .is_err());
}

/// Control: P1 picks the other pile, so only that pile's creature can attack.
#[test]
fn fight_or_flight_follows_the_pile_that_player_picks() {
    let mut t = flight_table(P1);
    let (bears, ogre, giant) = (t.bears, t.ogre, t.giant);
    t.runner.advance_to_phase(Phase::BeginCombat);
    let mut run = PileRun::default();
    drive_piles(&mut t.runner, &mut run, &[bears], PileSide::A, at_attacks);
    assert_eq!(valid_attackers(&t.runner), vec![bears]);
    let _ = (ogre, giant);
}

/// Control: on its controller's own turn Fight or Flight doesn't trigger.
#[test]
fn fight_or_flight_does_nothing_on_your_turn() {
    let mut t = flight_table(P0);
    t.runner.advance_to_phase(Phase::BeginCombat);
    let mut run = PileRun::default();
    drive_piles(&mut t.runner, &mut run, &[], PileSide::A, at_attacks);
    assert!(run.separated.is_empty() && run.chose.is_empty());
    assert_eq!(
        valid_attackers(&t.runner).len(),
        1,
        "P0's creature can attack"
    );
}

struct FallTable {
    runner: GameRunner,
    attacker: ObjectId,
    p1: [ObjectId; 2],
    p2: [ObjectId; 2],
    late: ObjectId,
}

/// Three players; it is P0's turn and P0 controls Stand or Fall and an
/// attacker. P1 and P2 each control two creatures; P1 holds a third.
fn fall_table() -> FallTable {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Stand or Fall", STAND_OR_FALL);
    let attacker = sc.add_creature(P0, "Hill Giant", 3, 3).id();
    let p1 = [
        sc.add_creature(P1, "Grizzly Bears", 2, 2).id(),
        sc.add_creature(P1, "Gray Ogre", 2, 2).id(),
    ];
    let p2 = [
        sc.add_creature(P2, "Grizzly Bears", 2, 2).id(),
        sc.add_creature(P2, "Gray Ogre", 2, 2).id(),
    ];
    let late = sc.add_creature_to_hand(P1, "Wall of Wood", 0, 3).id();
    FallTable {
        runner: sc.build(),
        attacker,
        p1,
        p2,
        late,
    }
}

/// Drives combat to P1's block declaration after P0 attacks P1.
fn to_p1_blocks(runner: &mut GameRunner, run: &mut PileRun, attacker: ObjectId) -> Vec<ObjectId> {
    drive_piles(runner, run, &[], PileSide::A, at_attacks);
    act(
        runner,
        GameAction::DeclareAttackers {
            attacks: vec![(attacker, engine::game::combat::AttackTarget::Player(P1))],
            bands: vec![],
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers {
                player,
                valid_blocker_ids,
                ..
            } => {
                assert_eq!(player, P1);
                return valid_blocker_ids;
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("no block declaration");
}

/// CR 700.3 + CR 802.2 + CR 509.1b: for each defending player (every opponent
/// of the attacking player), P0 separates that player's creatures and that
/// player picks a pile; only creatures in the chosen piles can block. A
/// creature that enters afterward can't block.
#[test]
fn stand_or_fall_lets_only_the_chosen_piles_block() {
    let mut t = fall_table();
    let (p1, p2, late) = (t.p1, t.p2, t.late);
    t.runner.advance_to_phase(Phase::BeginCombat);
    let mut run = PileRun::default();
    drive_piles(
        &mut t.runner,
        &mut run,
        &[p1[0], p2[0]],
        PileSide::B,
        piles_done,
    );
    assert_eq!(
        run.separated
            .iter()
            .map(|(who, ids)| (*who, sorted(ids.clone())))
            .collect::<Vec<_>>(),
        vec![(P0, sorted(p1.to_vec())), (P0, sorted(p2.to_vec()))],
        "P0 separates each defending player's creatures, in turn order"
    );
    assert_eq!(
        run.chose,
        vec![P1, P2],
        "each of those players picks a pile"
    );
    enter_battlefield(&mut t.runner, late);
    let blockers = to_p1_blocks(&mut t.runner, &mut run, t.attacker);
    assert_eq!(
        blockers,
        vec![p1[1]],
        "only P1's chosen pile can block; the other pile and the late creature can't"
    );
    assert!(t.runner.declare_blockers(&[(p1[0], t.attacker)]).is_err());
}

/// Control: the chosen pile is the other one.
#[test]
fn stand_or_fall_follows_the_pile_each_player_picks() {
    let mut t = fall_table();
    let p1 = t.p1;
    t.runner.advance_to_phase(Phase::BeginCombat);
    let mut run = PileRun::default();
    drive_piles(
        &mut t.runner,
        &mut run,
        &[p1[0], t.p2[0]],
        PileSide::A,
        piles_done,
    );
    let blockers = to_p1_blocks(&mut t.runner, &mut run, t.attacker);
    assert_eq!(blockers, vec![p1[0]]);
}

// ── Heretic's Punishment ────────────────────────────────────────────────────

const HERETICS_PUNISHMENT: &str = "{3}{R}: Choose any target, then mill three cards. This enchantment deals damage to that permanent or player equal to the greatest mana value among the milled cards.";

struct PunishmentTable {
    runner: GameRunner,
    source: ObjectId,
    wurm: ObjectId,
    dreadmaw: ObjectId,
}

/// Three players; P0 controls Heretic's Punishment, P1 controls a 6/6. P0's
/// library holds, top first, a land (mana value 0), a 4-mana creature, a
/// 1-mana instant and, fourth, a 6-mana creature that the mill doesn't reach.
fn punishment_table() -> PunishmentTable {
    use engine::types::mana::ManaCost;

    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let source = sc
        .add_enchantment_from_oracle(P0, "Heretic's Punishment", HERETICS_PUNISHMENT)
        .id();
    let wurm = sc.add_creature(P1, "Craw Wurm", 6, 6).id();
    let dreadmaw = sc
        .add_creature_to_library_top(P0, "Colossal Dreadmaw", 6, 6)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    sc.add_spell_to_library_top(P0, "Lightning Bolt", true)
        .with_mana_cost(ManaCost::generic(1));
    sc.add_creature_to_library_top(P0, "Hill Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4));
    sc.add_land_to_library_top(P0, "Forest");
    PunishmentTable {
        runner: sc.build(),
        source,
        wurm,
        dreadmaw,
    }
}

/// Activates Heretic's Punishment choosing `target`, then lets it resolve.
fn punish(t: &mut PunishmentTable, target: engine::types::ability::TargetRef) {
    use engine::types::mana::{ManaType, ManaUnit};

    for kind in [
        ManaType::Red,
        ManaType::Colorless,
        ManaType::Colorless,
        ManaType::Colorless,
    ] {
        let _ = t
            .runner
            .state_mut()
            .add_mana_to_pool(P0, ManaUnit::new(kind, ObjectId(0), false, vec![]));
    }
    act(
        &mut t.runner,
        GameAction::ActivateAbility {
            source_id: t.source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..20 {
        match t.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { target_slots, .. } => {
                assert_eq!(target_slots.len(), 1, "one target: the one chosen");
                assert!(target_slots[0].legal_targets.contains(&target));
                act(
                    &mut t.runner,
                    GameAction::ChooseTarget {
                        target: Some(target.clone()),
                    },
                );
            }
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(&mut t.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the ability never resolved");
}

/// CR 115.1 + CR 701.17a + CR 608.2c: the creature chosen as the ability was
/// activated is dealt damage equal to the greatest mana value among the three
/// milled cards (4) — not the fourth card, which stays in the library — and no
/// player is chosen or damaged.
#[test]
fn heretics_punishment_damages_the_chosen_creature_by_the_milled_cards() {
    use engine::types::ability::TargetRef;

    let mut t = punishment_table();
    let (wurm, dreadmaw) = (t.wurm, t.dreadmaw);
    punish(&mut t, TargetRef::Object(wurm));
    assert_eq!(t.runner.state().objects[&wurm].damage_marked, 4);
    assert_eq!(
        t.runner.state().players[0].graveyard.len(),
        3,
        "three cards milled"
    );
    assert_eq!(t.runner.state().objects[&dreadmaw].zone, Zone::Library);
    assert_eq!(lives(&t.runner), vec![20, 20, 20]);
}

/// Control: with an opponent chosen, that player takes the damage, and only
/// that player.
#[test]
fn heretics_punishment_damages_the_chosen_player() {
    use engine::types::ability::TargetRef;

    let mut t = punishment_table();
    let wurm = t.wurm;
    punish(&mut t, TargetRef::Player(P2));
    assert_eq!(lives(&t.runner), vec![20, 20, 16]);
    assert_eq!(t.runner.state().objects[&wurm].damage_marked, 0);
}

// ── Whipkeeper ──────────────────────────────────────────────────────────────

const WHIPKEEPER: &str =
    "{T}: This creature deals damage to target creature equal to the damage already dealt to it this turn.";

/// Takes `action`, answers its target prompt with `target`, and passes
/// priority until the stack is empty.
fn resolve_targeting(
    runner: &mut GameRunner,
    action: GameAction,
    target: engine::types::ability::TargetRef,
) {
    act(runner, action);
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                runner,
                GameAction::ChooseTarget {
                    target: Some(target.clone()),
                },
            ),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

/// Three players; P0 controls Whipkeeper and holds a Shock; P1 controls a
/// 1/7 and a 1/5.
fn whipkeeper_table() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let whipkeeper = sc
        .add_creature_from_oracle(P0, "Whipkeeper", 1, 1, WHIPKEEPER)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let wall = sc.add_creature(P1, "Wall of Stone", 1, 7).id();
    let other = sc.add_creature(P1, "Wall of Swords", 1, 5).id();
    (sc.build(), whipkeeper, shock, wall, other)
}

fn activate_whipkeeper(runner: &mut GameRunner, whipkeeper: ObjectId, target: ObjectId) {
    resolve_targeting(
        runner,
        GameAction::ActivateAbility {
            source_id: whipkeeper,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
        engine::types::ability::TargetRef::Object(target),
    );
}

/// CR 120.1 + CR 608.2c: a creature already dealt 2 damage this turn is dealt
/// 2 more — the count reads the damage dealt to the target, not to
/// Whipkeeper — and the other creature is untouched.
#[test]
fn whipkeeper_deals_the_damage_its_target_was_already_dealt() {
    use engine::types::mana::{ManaType, ManaUnit};

    let (mut runner, whipkeeper, shock, wall, other) = whipkeeper_table();
    let _ = runner
        .state_mut()
        .add_mana_to_pool(P0, ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]));
    let card_id = runner.state().objects[&shock].card_id;
    resolve_targeting(
        &mut runner,
        GameAction::CastSpell {
            object_id: shock,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
        engine::types::ability::TargetRef::Object(wall),
    );
    assert_eq!(runner.state().objects[&wall].damage_marked, 2);
    activate_whipkeeper(&mut runner, whipkeeper, wall);
    assert_eq!(runner.state().objects[&wall].damage_marked, 4);
    assert_eq!(runner.state().objects[&other].damage_marked, 0);
    assert_eq!(runner.state().objects[&whipkeeper].damage_marked, 0);
}

/// Control: the damage another creature was dealt doesn't count; a creature
/// dealt no damage this turn is dealt none.
#[test]
fn whipkeeper_reads_only_its_targets_damage() {
    use engine::types::mana::{ManaType, ManaUnit};

    let (mut runner, whipkeeper, shock, wall, other) = whipkeeper_table();
    let _ = runner
        .state_mut()
        .add_mana_to_pool(P0, ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]));
    let card_id = runner.state().objects[&shock].card_id;
    resolve_targeting(
        &mut runner,
        GameAction::CastSpell {
            object_id: shock,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
        engine::types::ability::TargetRef::Object(other),
    );
    activate_whipkeeper(&mut runner, whipkeeper, wall);
    assert_eq!(runner.state().objects[&wall].damage_marked, 0);
    assert_eq!(runner.state().objects[&other].damage_marked, 2);
    assert!(runner.state().objects[&whipkeeper].tapped);
}

// ── Menacing Ogre ───────────────────────────────────────────────────────────

const MENACING_OGRE: &str = "Trample, haste\nWhen this creature enters, each player secretly chooses a number. Then those numbers are revealed. Each player with the highest number loses that much life. If you are one of those players, put two +1/+1 counters on this creature.";

/// Three players; P0 casts Menacing Ogre and each player answers the secret
/// number with `numbers[seat]`. Returns the runner, the Ogre, and the seats in
/// the order they were asked.
fn menacing_ogre(numbers: [&str; 3]) -> (GameRunner, ObjectId, Vec<PlayerId>) {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let ogre = sc
        .add_creature_to_hand_from_oracle(P0, "Menacing Ogre", 3, 3, MENACING_OGRE)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&ogre].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: ogre,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = Vec::new();
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                asked.push(player);
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: numbers[player.0 as usize].to_string(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() && asked.len() == 3 => {
                break;
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert_eq!(asked.len(), 3, "every player chooses a number");
    (runner, ogre, asked)
}

fn plus_one_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 101.4 + CR 608.2c: you and P1 tie for the highest number, so each of you
/// loses that much life and the Ogre gets two +1/+1 counters; P2 is untouched.
#[test]
fn menacing_ogre_drains_the_tied_highest_and_grows_when_you_are_one() {
    let (runner, ogre, asked) = menacing_ogre(["5", "5", "2"]);
    assert_eq!(asked, vec![P0, P1, P2]);
    assert_eq!(lives(&runner), vec![15, 15, 20]);
    assert_eq!(plus_one_counters(&runner, ogre), 2);
}

/// Control: when you didn't choose the highest number, only the players who
/// did lose life, each their own number, and the Ogre gets no counters.
#[test]
fn menacing_ogre_does_not_grow_when_you_are_not_among_the_highest() {
    let (runner, ogre, _) = menacing_ogre(["1", "3", "3"]);
    assert_eq!(lives(&runner), vec![20, 17, 17]);
    assert_eq!(plus_one_counters(&runner, ogre), 0);
}

/// Everyone choosing 0 ties for the highest number: nobody loses life and you
/// are one of those players, so the Ogre still gets its counters.
#[test]
fn menacing_ogre_grows_when_everyone_chooses_zero() {
    let (runner, ogre, _) = menacing_ogre(["0", "0", "0"]);
    assert_eq!(lives(&runner), vec![20, 20, 20]);
    assert_eq!(plus_one_counters(&runner, ogre), 2);
}

// ── Card-name choices with a printed characteristic ─────────────────────────

/// The Oracle card reference this game names cards from (CR 201.4): every
/// name in `faces` is a legal card name, with the type its face prints.
fn install_card_reference(runner: &mut GameRunner, faces: &[(&str, CoreType)]) {
    let state = runner.state_mut();
    state.all_card_names = faces
        .iter()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>()
        .into();
    state.card_face_registry = std::sync::Arc::new(
        faces
            .iter()
            .map(|(name, core_type)| {
                (
                    name.to_lowercase(),
                    CardFace {
                        name: name.to_string(),
                        card_type: CardType {
                            core_types: vec![*core_type],
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
            })
            .collect::<std::collections::HashMap<_, _>>(),
    );
}

const NAME_REFERENCE: &[(&str, CoreType)] = &[
    ("Lanterna Rubra", CoreType::Artifact),
    ("Urso Pardo", CoreType::Creature),
    ("Bosque Antigo", CoreType::Land),
    ("Choque Rubro", CoreType::Instant),
    ("Fluxo Arcano", CoreType::Instant),
    ("Fluxo Sombrio", CoreType::Instant),
];

/// Drives a resolution: answers the player target with `target`, the name
/// prompt by first offering each of `refused` (each must be rejected, leaving
/// the prompt open) and then `name`, and selects every card a search offers.
fn drive_name_choice(
    runner: &mut GameRunner,
    target: Option<PlayerId>,
    refused: &[&str],
    name: &str,
) {
    let mut named = false;
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                runner,
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(
                        target.expect("a player target"),
                    )),
                },
            ),
            WaitingFor::NamedChoice { .. } => {
                for wrong in refused {
                    assert!(
                        runner
                            .act(GameAction::ChooseOption {
                                choice: wrong.to_string(),
                            })
                            .is_err(),
                        "CR 201.4a: {wrong} lacks the printed characteristic"
                    );
                    assert!(matches!(
                        runner.state().waiting_for,
                        WaitingFor::NamedChoice { .. }
                    ));
                }
                act(
                    runner,
                    GameAction::ChooseOption {
                        choice: name.to_string(),
                    },
                );
                named = true;
            }
            WaitingFor::SearchChoice { cards, .. } => {
                act(runner, GameAction::SelectCards { cards });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(named, "the name was chosen");
}

const DISPOSSESS: &str = "Choose an artifact card name. Search target opponent's graveyard, hand, and library for any number of cards with the chosen name and exile them. Then that player shuffles.";

/// CR 201.4a + CR 701.23a: Dispossess refuses a creature's name, then exiles
/// every card with the chosen artifact name from the target opponent's
/// graveyard, hand and library; the other opponent's copy and the other cards
/// stay.
#[test]
fn dispossess_names_only_an_artifact_and_exiles_its_copies() {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Dispossess", false, DISPOSSESS)
        .id();
    let in_yard = sc.add_artifact_to_graveyard(P1, "Lanterna Rubra").id();
    let in_hand = sc.add_card_to_hand(P1, "Lanterna Rubra");
    let filler = sc.add_card_to_library_top(P1, "Bosque Antigo");
    let in_library = sc.add_card_to_library_top(P1, "Lanterna Rubra");
    let elsewhere = sc.add_card_to_hand(P2, "Lanterna Rubra");
    let mut runner = sc.build();
    install_card_reference(&mut runner, NAME_REFERENCE);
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
    drive_name_choice(&mut runner, Some(P1), &["Urso Pardo"], "Lanterna Rubra");
    for id in [in_yard, in_hand, in_library] {
        assert_eq!(runner.state().objects[&id].zone, Zone::Exile);
    }
    assert_eq!(runner.state().objects[&filler].zone, Zone::Library);
    assert_eq!(runner.state().objects[&elsewhere].zone, Zone::Hand);
}

const LOST_LEGACY: &str = "Choose a nonartifact, nonland card name. Search target player's graveyard, hand, and library for any number of cards with that name and exile them. That player shuffles, then draws a card for each card exiled from their hand this way.";

/// CR 201.4a: "a nonartifact, nonland card name" refuses an artifact's and a
/// land's name. The chosen name's copies leave all three zones, and the
/// player draws one card for each of the two exiled from their hand.
#[test]
fn lost_legacy_names_neither_artifact_nor_land_and_draws_for_the_hand_copies() {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Lost Legacy", false, LOST_LEGACY)
        .id();
    let hand_a = sc.add_card_to_hand(P1, "Choque Rubro");
    let hand_b = sc.add_card_to_hand(P1, "Choque Rubro");
    let kept = sc.add_card_to_hand(P1, "Bosque Antigo");
    let yard = sc.add_spell_to_graveyard(P1, "Choque Rubro", true).id();
    for _ in 0..3 {
        sc.add_card_to_library_top(P1, "Bosque Antigo");
    }
    let library = sc.add_card_to_library_top(P1, "Choque Rubro");
    let mut runner = sc.build();
    install_card_reference(&mut runner, NAME_REFERENCE);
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
    drive_name_choice(
        &mut runner,
        Some(P1),
        &["Lanterna Rubra", "Bosque Antigo"],
        "Choque Rubro",
    );
    for id in [hand_a, hand_b, yard, library] {
        assert_eq!(runner.state().objects[&id].zone, Zone::Exile);
    }
    assert_eq!(runner.state().objects[&kept].zone, Zone::Hand);
    assert_eq!(hands(&runner)[1], 3, "the kept card plus two draws");
    assert_eq!(runner.state().players[1].library.len(), 1);
}

const COUNCIL_OF_THE_ABSOLUTE: &str = "As this creature enters, choose a noncreature, nonland card name.\nYour opponents can't cast spells with the chosen name.\nSpells with the chosen name you cast cost {2} less to cast.";

/// CR 201.4a + CR 601.2f: Council of the Absolute refuses a creature's and a
/// land's name. Afterward an opponent can't cast a spell with the chosen name
/// (but can cast another), and your spell with that name costs {2} less.
#[test]
fn council_of_the_absolute_names_a_noncreature_nonland_card_and_locks_it() {
    use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let council = sc
        .add_creature_to_hand_from_oracle(
            P0,
            "Council of the Absolute",
            2,
            4,
            COUNCIL_OF_THE_ABSOLUTE,
        )
        .id();
    let mine = sc
        .add_spell_to_hand_from_oracle(P0, "Fluxo Arcano", true, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    let theirs = sc
        .add_spell_to_hand_from_oracle(P1, "Fluxo Arcano", true, "Draw a card.")
        .id();
    let other = sc
        .add_spell_to_hand_from_oracle(P1, "Fluxo Sombrio", true, "Draw a card.")
        .id();
    for player in [P0, P1] {
        for _ in 0..3 {
            sc.add_card_to_library_top(player, "Bosque Antigo");
        }
    }
    let mut runner = sc.build();
    install_card_reference(&mut runner, NAME_REFERENCE);
    let card_id = runner.state().objects[&council].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: council,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive_name_choice(
        &mut runner,
        None,
        &["Urso Pardo", "Bosque Antigo"],
        "Fluxo Arcano",
    );
    assert!(runner.state().battlefield.contains(&council));

    // Your spell with the chosen name: {2}{U} costs {U}.
    let _ = runner.state_mut().add_mana_to_pool(
        P0,
        ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]),
    );
    let hand_before = hands(&runner)[0];
    let card_id = runner.state().objects[&mine].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: mine,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
    assert_eq!(hands(&runner)[0], hand_before, "cast one, drew one");

    // An opponent can't cast a spell with the chosen name, but casts another.
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let card_id = runner.state().objects[&theirs].card_id;
    assert!(runner
        .act(GameAction::CastSpell {
            object_id: theirs,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Hand);
    let card_id = runner.state().objects[&other].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: other,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    assert_eq!(runner.state().objects[&other].zone, Zone::Stack);
}

// ── Withering Wisps ─────────────────────────────────────────────────────────

const WITHERING_WISPS: &str = "At the beginning of the end step, if no creatures are on the battlefield, sacrifice this enchantment.\n{B}: This enchantment deals 1 damage to each creature and each player. Activate no more times each turn than the number of snow Swamps you control.";

/// Three players; P0 controls Withering Wisps, `snow_swamps` snow Swamps and
/// one Swamp that isn't snow (so there is always one more {B} than the limit
/// allows); P1 controls a 1/5.
fn wisps_table(snow_swamps: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let wisps = sc
        .add_enchantment_from_oracle(P0, "Withering Wisps", WITHERING_WISPS)
        .id();
    for _ in 0..snow_swamps {
        sc.add_land(P0, "Snow-Covered Swamp")
            .as_snow()
            .with_subtypes(vec!["Swamp"]);
    }
    sc.add_land(P0, "Swamp").with_subtypes(vec!["Swamp"]);
    let wall = sc.add_creature(P1, "Wall of Stone", 1, 5).id();
    (sc.build(), wisps, wall)
}

fn activate_wisps(runner: &mut GameRunner, wisps: ObjectId) -> bool {
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: wisps,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    if ok {
        runner.advance_until_stack_empty();
    }
    ok
}

/// CR 602.5b: with two snow Swamps the ability activates twice this turn and
/// not a third time, though a third {B} is available. Each activation deals 1
/// damage to each creature and each player.
#[test]
fn withering_wisps_activates_as_many_times_as_your_snow_swamps() {
    let (mut runner, wisps, wall) = wisps_table(2);
    assert!(activate_wisps(&mut runner, wisps));
    assert!(activate_wisps(&mut runner, wisps));
    assert!(
        !activate_wisps(&mut runner, wisps),
        "a third activation is over the limit"
    );
    assert_eq!(lives(&runner), vec![18, 18, 18]);
    assert_eq!(runner.state().objects[&wall].damage_marked, 2);
}

/// Control: one snow Swamp allows one activation; the Swamp that isn't snow
/// doesn't count.
#[test]
fn withering_wisps_counts_only_snow_swamps() {
    let (mut runner, wisps, wall) = wisps_table(1);
    assert!(activate_wisps(&mut runner, wisps));
    assert!(!activate_wisps(&mut runner, wisps));
    assert_eq!(lives(&runner), vec![19, 19, 19]);
    assert_eq!(runner.state().objects[&wall].damage_marked, 1);
}

// ── Bronze Cudgels ──────────────────────────────────────────────────────────

const BRONZE_CUDGELS: &str = "{2}: Until end of turn, equipped creature gets +X/+0, where X is the number of times this ability has resolved this turn.\nEquip {1}";

/// Three players; P0 controls a 2/2 wearing Bronze Cudgels and another 2/2,
/// with six colorless mana floating.
fn cudgels_table() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::game::game_object::AttachTarget;
    use engine::types::mana::{ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    let cudgels = sc
        .add_artifact_from_oracle(P0, "Bronze Cudgels", BRONZE_CUDGELS)
        .with_subtypes(vec!["Equipment"])
        .id();
    let bearer = sc.add_creature(P0, "Bearer", 2, 2).id();
    let other = sc.add_creature(P0, "Bystander", 2, 2).id();
    sc.with_mana_pool(
        P0,
        (0..6)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let state = runner.state_mut();
    state.objects.get_mut(&cudgels).unwrap().attached_to = Some(AttachTarget::Object(bearer));
    state
        .objects
        .get_mut(&bearer)
        .unwrap()
        .attachments
        .push(cudgels);
    state.layers_dirty.mark_full();
    (runner, cudgels, bearer, other)
}

fn pump_cudgels(runner: &mut GameRunner, cudgels: ObjectId) {
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: cudgels,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    runner.advance_until_stack_empty();
}

/// CR 608.2c + CR 608.2h: each resolution counts itself, so three activations
/// give +1, +2 and +3 — the equipped creature ends at 8 power while the other
/// creature keeps its 2.
#[test]
fn bronze_cudgels_grows_with_each_resolution_this_turn() {
    let (mut runner, cudgels, bearer, other) = cudgels_table();
    pump_cudgels(&mut runner, cudgels);
    assert_eq!(runner.state().objects[&bearer].power, Some(3));
    pump_cudgels(&mut runner, cudgels);
    assert_eq!(runner.state().objects[&bearer].power, Some(5));
    pump_cudgels(&mut runner, cudgels);
    assert_eq!(runner.state().objects[&bearer].power, Some(8));
    assert_eq!(runner.state().objects[&bearer].toughness, Some(2));
    assert_eq!(runner.state().objects[&other].power, Some(2));
}
