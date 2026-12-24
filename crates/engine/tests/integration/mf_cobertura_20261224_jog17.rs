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
