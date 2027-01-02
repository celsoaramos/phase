//! Arcum's Whistle — "{3}, {T}: Choose target non-Wall creature the active
//! player has controlled continuously since the beginning of the turn. That
//! player may pay {X}, where X is that creature's mana value. If they don't
//! pay, the creature attacks this turn if able, and at the beginning of the
//! next end step, destroy it if it didn't attack this turn. Activate only
//! before attackers are declared."
//!
//! CR 107.3c + CR 118.1: X is defined by the ability (the target's mana value),
//! so the active player pays {1} that many times. CR 608.2c: "If they don't
//! pay" answers that optional payment. CR 508.1d: an unpaid creature must
//! attack if able. CR 603.7a + CR 603.7c: the end-step destruction is a
//! delayed trigger; a creature that attacked survives it.
//!
//! Three players: P1 owns the Whistle and activates it during P0's turn
//! against P0's creature; P2's creature is never affected.

use engine::game::combat::{creature_must_attack, AttackTarget};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const ARCUMS_WHISTLE: &str = "{3}, {T}: Choose target non-Wall creature the active player has controlled continuously since the beginning of the turn. That player may pay {X}, where X is that creature's mana value. If they don't pay, the creature attacks this turn if able, and at the beginning of the next end step, destroy it if it didn't attack this turn. Activate only before attackers are declared.";

struct Board {
    runner: GameRunner,
    whistle: ObjectId,
    giant: ObjectId,
    distant: ObjectId,
}

fn colorless(n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, Vec::new()))
        .collect()
}

/// P0 (active) has a 3/3 of mana value 4 and `p0_mana` colorless mana; P1 has
/// the Whistle and three mana; P2 has a creature.
fn board(p0_mana: usize) -> Board {
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    let giant = sc
        .add_creature(P0, "Hill Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let whistle = sc
        .add_artifact_from_oracle(P1, "Arcum's Whistle", ARCUMS_WHISTLE)
        .id();
    let distant = sc
        .add_creature(P2, "Distant Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    sc.with_mana_pool(P0, colorless(p0_mana));
    sc.with_mana_pool(P1, colorless(3));
    let runner = sc.build();
    Board {
        runner,
        whistle,
        giant,
        distant,
    }
}

/// P0 passes priority, P1 activates the Whistle at `target`; the stack is then
/// resolved with the payment prompt answered `pay`. Returns the player asked.
fn whistle(b: &mut Board, target: ObjectId, pay: bool) -> Option<PlayerId> {
    b.runner.act(GameAction::PassPriority).expect("P0 passes");
    assert_eq!(b.runner.state().priority_player, P1);
    b.runner
        .act(GameAction::ActivateAbility {
            source_id: b.whistle,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("P1 activates the Whistle");
    let mut asked = None;
    for _ in 0..40 {
        match b.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                b.runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(target)),
                    })
                    .expect("legal target");
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                asked = Some(player);
                b.runner
                    .act(GameAction::DecideOptionalEffect { accept: pay })
                    .expect("answer the payment");
            }
            WaitingFor::Priority { .. } if b.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                b.runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    asked
}

/// Passes to the end step and through the delayed trigger, declaring
/// `attackers` when the attack declaration opens.
fn play_out_turn(b: &mut Board, attackers: &[(ObjectId, AttackTarget)]) {
    for _ in 0..80 {
        let state = b.runner.state();
        if state.phase == Phase::Cleanup || (state.turn_number > 1 && state.active_player != P0) {
            return;
        }
        if state.phase == Phase::End && state.stack.is_empty() && state.delayed_triggers.is_empty()
        {
            return;
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                b.runner.declare_attackers(attackers).expect("attack");
            }
            WaitingFor::DeclareBlockers { .. } => {
                b.runner.declare_blockers(&[]).expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                b.runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the turn did not reach its end step");
}

/// P0 declines; the giant must attack. It attacks P1 and survives the end step.
#[test]
fn unpaid_creature_that_attacks_survives_the_end_step() {
    let mut b = board(4);
    let giant = b.giant;
    assert_eq!(
        whistle(&mut b, giant, false),
        Some(P0),
        "the active player is asked"
    );
    // CR 508.1d: the giant must attack if able.
    b.runner.advance_to_combat();
    assert!(
        creature_must_attack(b.runner.state(), giant),
        "the giant attacks this turn if able"
    );
    b.runner
        .declare_attackers(&[(giant, AttackTarget::Player(P1))])
        .expect("the giant attacks");
    play_out_turn(&mut b, &[]);
    assert_eq!(b.runner.state().objects[&giant].zone, Zone::Battlefield);
    assert_eq!(b.runner.life(P1), 17);
    assert_eq!(b.runner.state().objects[&b.distant].zone, Zone::Battlefield);
}

/// P0 declines and the giant is tapped, so it can't attack: it is destroyed at
/// the beginning of the end step.
#[test]
fn unpaid_creature_that_did_not_attack_is_destroyed() {
    let mut b = board(4);
    let giant = b.giant;
    assert_eq!(whistle(&mut b, giant, false), Some(P0));
    b.runner.state_mut().objects.get_mut(&giant).unwrap().tapped = true;
    // With no creature able to attack, the declaration is skipped.
    play_out_turn(&mut b, &[]);
    assert_eq!(b.runner.state().objects[&giant].zone, Zone::Graveyard);
    assert_eq!(b.runner.state().objects[&b.distant].zone, Zone::Battlefield);
}

/// P0 pays {4} (the giant's mana value): no attack requirement and no
/// destruction.
#[test]
fn paid_creature_need_not_attack_and_survives() {
    let mut b = board(4);
    let giant = b.giant;
    assert_eq!(whistle(&mut b, giant, true), Some(P0));
    assert_eq!(
        b.runner.state().players[P0.0 as usize].mana_pool.total(),
        0,
        "X is the giant's mana value"
    );
    b.runner.advance_to_combat();
    assert!(!creature_must_attack(b.runner.state(), giant));
    b.runner
        .declare_attackers(&[])
        .expect("a paid giant need not attack");
    play_out_turn(&mut b, &[]);
    assert_eq!(b.runner.state().objects[&giant].zone, Zone::Battlefield);
}

/// Target legality: P2's creature is not controlled by the active player.
#[test]
fn non_active_players_creature_is_not_a_legal_target() {
    let mut b = board(4);
    b.runner.act(GameAction::PassPriority).expect("P0 passes");
    b.runner
        .act(GameAction::ActivateAbility {
            source_id: b.whistle,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("P1 activates the Whistle");
    let distant = b.distant;
    if let WaitingFor::TargetSelection { .. } = b.runner.state().waiting_for {
        assert!(b
            .runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(distant)),
            })
            .is_err());
    }
}
