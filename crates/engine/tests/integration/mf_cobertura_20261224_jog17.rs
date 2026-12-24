//! Coverage block jog17 (lane A): engine tests that play each card.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Moves the game one decision forward: every player passes priority, every
/// defending player declares no blockers, and simultaneous triggers keep their
/// order.
fn step(runner: &mut GameRunner) {
    match runner.state().waiting_for.clone() {
        WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
        WaitingFor::DeclareBlockers { .. } => {
            runner.declare_blockers(&[]).expect("no blockers");
        }
        WaitingFor::OrderTriggers { triggers, .. } => {
            let order = (0..triggers.len()).collect();
            act(runner, GameAction::OrderTriggers { order });
        }
        other => panic!("unexpected prompt: {other:?}"),
    }
}

/// Shredder, Shadow Master {3}{B}{B} Legendary Creature — Human Ninja 5/5,
/// verbatim Scryfall Oracle text.
const SHREDDER: &str = "Whenever Shredder attacks a player, for each other opponent, create a \
token that's a copy of Shredder tapped and attacking that player, except it isn't legendary. \
Sacrifice those tokens at end of combat.\nWhenever Shredder deals combat damage to a player, \
that player loses half their life, rounded up.";

const SHREDDER_NAME: &str = "Shredder, Shadow Master";

/// `players`-player game in P0's precombat main with Shredder on P0's side;
/// returns the runner at the declare-attackers prompt and Shredder's id.
fn shredder_game(players: u8) -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new_n_player(players, 17);
    sc.at_phase(Phase::PreCombatMain);
    for seat in 0..players {
        sc.with_library_top(PlayerId(seat), &["Library Card"; 10]);
    }
    let shredder = sc
        .add_creature_from_oracle(P0, SHREDDER_NAME, 5, 5, SHREDDER)
        .as_legendary()
        .with_subtypes(vec!["Human", "Ninja"])
        .id();
    let mut runner = sc.build();
    for _ in 0..12 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            return (runner, shredder);
        }
        step(&mut runner);
    }
    panic!(
        "never reached declare attackers: {:?}",
        runner.state().waiting_for
    );
}

fn shredder_tokens(runner: &GameRunner) -> Vec<ObjectId> {
    let mut ids: Vec<ObjectId> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.is_token && o.zone == Zone::Battlefield && o.name == SHREDDER_NAME)
        .map(|o| o.id)
        .collect();
    ids.sort();
    ids
}

/// Declares Shredder attacking P1 and resolves the attack trigger.
fn attack_p1(runner: &mut GameRunner, shredder: ObjectId) {
    runner
        .declare_attackers(&[(shredder, AttackTarget::Player(P1))])
        .expect("declare attackers");
    for _ in 0..12 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        step(runner);
    }
    panic!(
        "the attack trigger never resolved: {:?}",
        runner.state().waiting_for
    );
}

fn defender_of(runner: &GameRunner, id: ObjectId) -> Option<AttackTarget> {
    let combat = runner.state().combat.as_ref()?;
    combat
        .attackers
        .iter()
        .find(|a| a.object_id == id)
        .map(|a| a.attack_target.clone())
}

/// CR 508.4 + CR 707.9b + CR 603.7a: four players, Shredder attacks P1. Each
/// OTHER opponent (P2, P3) gets one copy, tapped and attacking that player, and
/// the copies aren't legendary (so the legend rule leaves them and Shredder
/// alone). At end of combat the copies are sacrificed; Shredder stays.
#[test]
fn shredder_copies_attack_each_other_opponent_and_leave_at_end_of_combat() {
    let (mut runner, shredder) = shredder_game(4);
    attack_p1(&mut runner, shredder);

    let tokens = shredder_tokens(&runner);
    assert_eq!(tokens.len(), 2, "one copy for each opponent other than P1");
    let mut defenders: Vec<AttackTarget> = tokens
        .iter()
        .map(|&id| defender_of(&runner, id).expect("each copy enters attacking"))
        .collect();
    defenders.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(
        defenders,
        vec![AttackTarget::Player(P2), AttackTarget::Player(P3)],
        "each copy attacks its own other opponent, never the attacked player"
    );
    for &id in &tokens {
        let obj = &runner.state().objects[&id];
        assert!(obj.tapped, "the copy enters tapped");
        assert!(
            !obj.card_types.supertypes.contains(&Supertype::Legendary),
            "the copy isn't legendary"
        );
    }
    assert_eq!(
        defender_of(&runner, shredder),
        Some(AttackTarget::Player(P1)),
        "Shredder keeps attacking P1"
    );

    for _ in 0..40 {
        if runner.state().phase == Phase::EndCombat
            && runner.state().stack.is_empty()
            && shredder_tokens(&runner).is_empty()
        {
            break;
        }
        step(&mut runner);
    }
    assert!(
        shredder_tokens(&runner).is_empty(),
        "the copies are sacrificed at end of combat"
    );
    assert_eq!(runner.state().objects[&shredder].zone, Zone::Battlefield);
}

/// Control: in a two-player game the attacked player is the only opponent, so
/// "for each other opponent" creates nothing.
#[test]
fn shredder_makes_no_copy_without_another_opponent() {
    let (mut runner, shredder) = shredder_game(2);
    attack_p1(&mut runner, shredder);
    assert!(shredder_tokens(&runner).is_empty());
    assert_eq!(
        defender_of(&runner, shredder),
        Some(AttackTarget::Player(P1))
    );
}

// ---------------------------------------------------------------------------
// Vaevictis Asmadi, the Dire
// ---------------------------------------------------------------------------

/// Vaevictis Asmadi, the Dire {3}{B}{B}{R}{R} Legendary Creature — Elder
/// Dragon 6/6, verbatim Scryfall Oracle text.
const VAEVICTIS: &str = "Flying\nWhenever Vaevictis Asmadi attacks, for each player, choose \
target permanent that player controls. Those players sacrifice those permanents. Each player \
who sacrificed a permanent this way reveals the top card of their library, then puts it onto \
the battlefield if it's a permanent card.";

struct VaevictisBoard {
    runner: GameRunner,
    vaevictis: ObjectId,
    my_bear: ObjectId,
    their_bear: Option<ObjectId>,
    my_top: ObjectId,
    their_top: ObjectId,
}

/// Two players in P0's precombat main. P0 controls Vaevictis and a Bear, and
/// a creature card is on top of P0's library. P1 controls a Grizzly when
/// `their_permanent`, and an instant card is on top of P1's library.
fn vaevictis_board(their_permanent: bool) -> VaevictisBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Library Card"; 4]);
    let my_top = sc.add_creature_to_library_top(P0, "Top Beast", 3, 3).id();
    let their_top = sc.add_spell_to_library_top(P1, "Top Bolt", true).id();
    let vaevictis = sc
        .add_creature_from_oracle(P0, "Vaevictis Asmadi, the Dire", 6, 6, VAEVICTIS)
        .as_legendary()
        .with_subtypes(vec!["Elder", "Dragon"])
        .id();
    let my_bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let their_bear = their_permanent.then(|| sc.add_creature(P1, "Grizzly", 2, 2).id());
    let mut runner = sc.build();
    for _ in 0..12 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        step(&mut runner);
    }
    VaevictisBoard {
        runner,
        vaevictis,
        my_bear,
        their_bear,
        my_top,
        their_top,
    }
}

/// Declares Vaevictis attacking P1 and answers its trigger, choosing the
/// first offered target that is one of `picks`, until the trigger is gone.
fn vaevictis_attacks(board: &mut VaevictisBoard, picks: &[ObjectId]) {
    let runner = &mut board.runner;
    runner
        .declare_attackers(&[(board.vaevictis, AttackTarget::Player(P1))])
        .expect("declare attackers");
    let needles: Vec<String> = picks
        .iter()
        .map(|id| format!("ObjectId({})", id.0))
        .collect();
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let named = actions
                    .iter()
                    .find(|a| {
                        let text = format!("{a:?}");
                        needles.iter().any(|n| text.contains(n.as_str()))
                    })
                    .cloned();
                let action = named
                    .or_else(|| actions.into_iter().next())
                    .expect("a legal answer");
                act(runner, action);
            }
        }
    }
    panic!(
        "the attack trigger never resolved: {:?}",
        runner.state().waiting_for
    );
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 115.1 + CR 701.21a + CR 608.2c: P0 targets its own Bear and P1's
/// Grizzly; each controller sacrifices the one it controls. Each player who
/// sacrificed reveals their top card: P0's creature card enters the
/// battlefield, P1's instant card stays on top of the library.
#[test]
fn vaevictis_each_player_sacrifices_the_chosen_permanent_and_reveals() {
    let mut board = vaevictis_board(true);
    let their_bear = board.their_bear.expect("P1 controls the Grizzly");
    let picks = [board.my_bear, their_bear];
    vaevictis_attacks(&mut board, &picks);
    let runner = &board.runner;

    assert_eq!(zone_of(runner, board.my_bear), Zone::Graveyard);
    assert_eq!(zone_of(runner, their_bear), Zone::Graveyard);
    assert_eq!(zone_of(runner, board.vaevictis), Zone::Battlefield);
    assert_eq!(
        zone_of(runner, board.my_top),
        Zone::Battlefield,
        "P0 sacrificed and revealed a creature card: it enters"
    );
    assert_eq!(runner.state().objects[&board.my_top].controller, P0);
    assert_eq!(
        zone_of(runner, board.their_top),
        Zone::Library,
        "P1 revealed an instant card: it stays"
    );
    assert_eq!(
        runner.state().players[1].library.front(),
        Some(&board.their_top)
    );
}

/// Control (2018-07-13 ruling): P1 controls no permanents, so the ability
/// has no legal target for P1 and is removed from the stack: nothing is
/// sacrificed and nothing is revealed.
#[test]
fn vaevictis_does_nothing_when_a_player_controls_no_permanent() {
    let mut board = vaevictis_board(false);
    let picks = [board.my_bear];
    vaevictis_attacks(&mut board, &picks);
    let runner = &board.runner;

    assert_eq!(zone_of(runner, board.my_bear), Zone::Battlefield);
    assert_eq!(zone_of(runner, board.vaevictis), Zone::Battlefield);
    assert_eq!(zone_of(runner, board.my_top), Zone::Library);
}

// ---------------------------------------------------------------------------
// Hollow Marauder
// ---------------------------------------------------------------------------

/// Hollow Marauder {6}{B} Creature — Specter 4/2, verbatim Scryfall Oracle
/// text.
const HOLLOW_MARAUDER: &str = "This spell costs {1} less to cast for each creature card in your \
graveyard.\nFlying\nWhen this creature enters, any number of target opponents each discard a \
card. For each of those opponents who didn't discard a card with mana value 4 or greater, draw \
a card.";

fn generic_cost(generic: u32) -> engine::types::mana::ManaCost {
    engine::types::mana::ManaCost::Cost {
        shards: vec![],
        generic,
    }
}

/// Three players in P0's precombat main. P1's hand holds one sorcery card of
/// mana value 4 and P2's one of mana value 1. P0 casts Hollow Marauder for
/// free, targets `targets` with its trigger, and the trigger resolves.
/// Returns how many cards P0 drew and each opponent's hand size.
fn hollow_marauder(targets: &[PlayerId]) -> (usize, usize, usize) {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Library Card"; 6]);
    sc.add_spell_to_hand(P1, "Big Sorcery", false)
        .with_mana_cost(generic_cost(4));
    sc.add_spell_to_hand(P2, "Small Sorcery", false)
        .with_mana_cost(generic_cost(1));
    let marauder = sc
        .add_creature_to_hand_from_oracle(P0, "Hollow Marauder", 4, 2, HOLLOW_MARAUDER)
        .with_subtypes(vec!["Specter"])
        .with_mana_cost(generic_cost(0))
        .id();
    let mut runner = sc.build();
    let hand = |runner: &GameRunner, p: PlayerId| runner.state().players[p.0 as usize].hand.len();
    let card_id = runner.state().objects[&marauder].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: marauder,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        },
    );
    let p0_before = hand(&runner, P0);
    // Target selection is one slot at a time: name each wanted opponent, then
    // stop choosing.
    let mut remaining: Vec<String> = targets.iter().map(|p| format!("{p:?}")).collect();
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = match remaining.first() {
                    Some(next) => actions
                        .iter()
                        .find(|a| format!("{a:?}").contains(next.as_str()))
                        .cloned(),
                    None => Some(GameAction::ChooseTarget { target: None }),
                };
                let pick = pick.unwrap_or_else(|| panic!("no target action: {actions:?}"));
                if !remaining.is_empty() {
                    remaining.remove(0);
                }
                act(&mut runner, pick);
            }
            other => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let first = actions
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| panic!("no answer at {other:?}"));
                act(&mut runner, first);
            }
        }
    }
    (
        hand(&runner, P0) - p0_before,
        hand(&runner, P1),
        hand(&runner, P2),
    )
}

/// CR 701.9a + CR 608.2c: both opponents are targeted; P1 discards its mana
/// value 4 card, P2 its mana value 1 card. Only P2 didn't discard a card with
/// mana value 4 or greater, so P0 draws one card.
#[test]
fn hollow_marauder_draws_for_each_target_that_kept_its_big_card() {
    assert_eq!(hollow_marauder(&[P1, P2]), (1, 0, 0));
}

/// Control: only P1 is targeted and discards its mana value 4 card. P2 isn't
/// one of "those opponents": it keeps its card and P0 draws nothing.
#[test]
fn hollow_marauder_counts_only_the_targeted_opponents() {
    assert_eq!(hollow_marauder(&[P1]), (0, 0, 1));
}

// ---------------------------------------------------------------------------
// Obeka, Brute Chronologist
// ---------------------------------------------------------------------------

/// Obeka, Brute Chronologist {1}{U}{B}{R} Legendary Creature — Ogre Wizard 3/4,
/// verbatim Scryfall Oracle text.
const OBEKA: &str = "{T}: The player whose turn it is may end the turn. (Exile all spells \
and abilities from the stack. The player whose turn it is discards down to their maximum hand \
size. Damage wears off, and \"this turn\" and \"until end of turn\" effects end.)";

/// P0's precombat main. P1 controls Obeka and holds priority; it activates
/// Obeka. Returns who was asked the "may" and the game after the answer
/// `accept`.
fn obeka_activated_on_p0s_turn(accept: bool) -> (PlayerId, GameRunner) {
    let mut sc = GameScenario::new_n_player(2, 29);
    sc.at_phase(Phase::PreCombatMain);
    for seat in 0..2 {
        sc.with_library_top(PlayerId(seat), &["Library Card"; 10]);
    }
    let obeka = sc
        .add_creature_from_oracle(P1, "Obeka, Brute Chronologist", 3, 4, OBEKA)
        .with_subtypes(vec!["Ogre", "Wizard"])
        .id();
    let mut runner = sc.build();
    assert_eq!(runner.state().active_player, P0);
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: obeka,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..6 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                act(&mut runner, GameAction::DecideOptionalEffect { accept });
                return (player, runner);
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("no optional prompt: {:?}", runner.state().waiting_for);
}

/// CR 102.1 + CR 608.2d + CR 724.1: the active player (P0), not Obeka's
/// controller, decides; accepting ends P0's turn, so P1's turn begins.
#[test]
fn obeka_the_active_player_may_end_the_turn() {
    let (asked, mut runner) = obeka_activated_on_p0s_turn(true);
    assert_eq!(asked, P0, "the player whose turn it is decides");
    // CR 724.1d: the game skips straight to P0's cleanup step.
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(runner.state().phase, Phase::Cleanup);
    for _ in 0..6 {
        if runner.state().active_player == P1 {
            break;
        }
        step(&mut runner);
    }
    assert_eq!(runner.state().active_player, P1, "P1's turn began");
}

/// Control: the active player declines; the turn goes on in P0's main phase.
#[test]
fn obeka_declined_keeps_the_turn() {
    let (asked, runner) = obeka_activated_on_p0s_turn(false);
    assert_eq!(asked, P0);
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
}
