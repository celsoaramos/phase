//! CR 509.1a + CR 509.1h + CR 509.3g + CR 506.4: Melee — "Cast this spell only
//! during combat on your turn before blockers are declared. / You choose which
//! creatures block this combat and how those creatures block. / Whenever a
//! creature attacks and isn't blocked this combat, untap it and remove it from
//! combat."
//!
//! The caster declares the defending player's blocks; each attacker left
//! unblocked is untapped and removed from combat, so it deals no combat damage,
//! while a blocked attacker fights on. Three players; the player not attacked
//! is untouched.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const MELEE: &str = "Cast this spell only during combat on your turn before blockers are declared.\nYou choose which creatures block this combat and how those creatures block.\nWhenever a creature attacks and isn't blocked this combat, untap it and remove it from combat.";

struct Board {
    runner: GameRunner,
    big: ObjectId,
    small: ObjectId,
    bear: ObjectId,
    wall: ObjectId,
}

/// Three players. P0 attacks P1 with a 3/3 and a 2/2; P1 has a 2/2 and a 0/4;
/// P2 has a creature that never defends. With `melee`, P0 casts Melee after
/// attackers are declared.
fn attack(melee: bool) -> Board {
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    let big = sc.add_creature(P0, "Big Attacker", 3, 3).id();
    let small = sc.add_creature(P0, "Small Attacker", 2, 2).id();
    let bear = sc.add_creature(P1, "Defending Bear", 2, 2).id();
    let wall = sc.add_creature(P1, "Defending Wall", 0, 4).id();
    sc.add_creature(P2, "Distant Guard", 2, 2);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Melee", true, MELEE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (big, AttackTarget::Player(P1)),
            (small, AttackTarget::Player(P1)),
        ])
        .expect("attack P1");
    if melee {
        runner.cast(spell).resolve();
        assert_eq!(
            runner.state().objects[&spell].zone,
            Zone::Graveyard,
            "Melee resolved before blockers"
        );
    }
    Board {
        runner,
        big,
        small,
        bear,
        wall,
    }
}

/// Passes priority until the block declaration opens and returns its chooser
/// and the player it declares for.
fn to_blocks(runner: &mut GameRunner) -> (PlayerId, Option<PlayerId>) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers {
                player,
                declaring_for,
                ..
            } => return (player, declaring_for),
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("no block declaration opened");
}

/// Passes priority until the postcombat main phase.
fn finish_combat(runner: &mut GameRunner) {
    for _ in 0..60 {
        if runner.state().phase == Phase::PostCombatMain {
            return;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("combat did not end");
}

fn attacking(runner: &GameRunner, id: ObjectId) -> bool {
    runner
        .state()
        .combat
        .as_ref()
        .is_some_and(|combat| combat.attackers.iter().any(|a| a.object_id == id))
}

/// P0 declares P1's blocks: the bear blocks the 3/3, the wall stays home. The
/// unblocked 2/2 is untapped and removed from combat; the 3/3 kills the bear.
#[test]
fn melee_caster_blocks_and_the_unblocked_attacker_leaves_combat_untapped() {
    let mut b = attack(true);
    assert_eq!(to_blocks(&mut b.runner), (P0, Some(P1)));
    b.runner
        .declare_blockers(&[(b.bear, b.big)])
        .expect("P0 declares P1's block");
    // The trigger for the unblocked attacker resolves before damage.
    for _ in 0..20 {
        if !attacking(&b.runner, b.small) {
            break;
        }
        b.runner.act(GameAction::PassPriority).expect("pass");
    }
    assert!(!attacking(&b.runner, b.small), "the 2/2 left combat");
    assert!(
        !b.runner.state().objects[&b.small].tapped,
        "and is untapped"
    );
    assert!(attacking(&b.runner, b.big), "the blocked 3/3 still attacks");
    assert!(b.runner.state().objects[&b.big].tapped);
    finish_combat(&mut b.runner);
    assert_eq!(b.runner.life(P1), 20, "no combat damage reached P1");
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Graveyard);
    assert_eq!(b.runner.state().objects[&b.wall].zone, Zone::Battlefield);
    assert_eq!(b.runner.life(P2), 20);
}

/// With no blocks declared, each unblocked attacker triggers on its own: both
/// leave combat untapped and P1 takes nothing.
#[test]
fn melee_removes_every_unblocked_attacker() {
    let mut b = attack(true);
    assert_eq!(to_blocks(&mut b.runner), (P0, Some(P1)));
    b.runner.declare_blockers(&[]).expect("no blocks");
    finish_combat(&mut b.runner);
    assert_eq!(b.runner.life(P1), 20);
    for id in [b.big, b.small] {
        assert!(!b.runner.state().objects[&id].tapped);
    }
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Battlefield);
}

/// Control: without Melee the defending player declares its own blocks and
/// an unblocked attacker deals its damage.
#[test]
fn without_melee_the_defender_blocks_and_unblocked_damage_lands() {
    let mut b = attack(false);
    assert_eq!(to_blocks(&mut b.runner), (P1, None));
    b.runner.declare_blockers(&[]).expect("no blocks");
    finish_combat(&mut b.runner);
    assert_eq!(b.runner.life(P1), 15);
    assert!(b.runner.state().objects[&b.small].tapped);
}
