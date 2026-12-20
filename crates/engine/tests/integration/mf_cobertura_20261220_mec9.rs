//! Cobertura do motor, bloco mec9 (sessão manual de 20/12/2026): área de
//! combate. Restrições de ataque e bloqueio que leem o jogador defensor da
//! declaração proposta (CR 508.1c + CR 508.5) ou o jogador atacante
//! (CR 506.2). Cada carta tem um teste que a joga e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const GOBLIN_GOON: &str = "This creature can't attack unless you control more creatures than defending player.\nThis creature can't block unless you control more creatures than attacking player.";
const MONSTROUS_HOUND: &str = "This creature can't attack unless you control more lands than defending player.\nThis creature can't block unless you control more lands than attacking player.";

fn library(s: &mut GameScenario, players: &[PlayerId]) {
    let cards: Vec<&str> = vec!["Island"; 10];
    for player in players {
        s.with_library_top(*player, &cards);
    }
}

fn filler(s: &mut GameScenario, player: PlayerId, n: usize) {
    for i in 0..n {
        s.add_creature(player, &format!("Filler {}-{i}", player.0), 1, 1);
    }
}

/// Declares `attacker` alone against `target`; true when the engine accepts
/// the declaration and records the attack.
fn attacks(runner: &mut GameRunner, attacker: ObjectId, target: PlayerId) -> bool {
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(target))])
        .is_ok()
        && runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == attacker))
}

/// The creature is offered as an attacker at all (creature-level query), with
/// the opponents it may attack.
fn offered_targets(runner: &mut GameRunner, attacker: ObjectId) -> Option<Vec<AttackTarget>> {
    runner.advance_to_combat();
    match runner.state().waiting_for.clone() {
        WaitingFor::DeclareAttackers {
            valid_attacker_ids,
            valid_attack_targets_by_attacker,
            ..
        } => {
            if !valid_attacker_ids.contains(&attacker) {
                return None;
            }
            let mut targets = valid_attack_targets_by_attacker
                .and_then(|map| map.get(&attacker).cloned())
                .unwrap_or_default();
            targets.sort_by_key(|t| format!("{t:?}"));
            Some(targets)
        }
        other => panic!("expected the declare-attackers prompt, got {other:?}"),
    }
}

/// P0 attacks with a plain 1/1; P1's restricted creature tries to block it.
fn blocks(mut runner: GameRunner, attacker: ObjectId, blocker: ObjectId) -> bool {
    assert!(attacks(&mut runner, attacker, P1), "the attack is declared");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    runner.declare_blockers(&[(blocker, attacker)]).is_ok()
        && runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|c| c.blocker_to_attacker.contains_key(&blocker))
}

// ── Goblin Goon ─────────────────────────────────────────────────────────────

/// Three players: P0 has the Goon plus `mine` fillers, P1 `p1` creatures, P2
/// `p2` creatures.
fn goon_board(mine: usize, p1: usize, p2: usize) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    library(&mut s, &[P0, P1, P2]);
    let goon = s
        .add_creature_from_oracle(P0, "Goblin Goon", 6, 6, GOBLIN_GOON)
        .id();
    filler(&mut s, P0, mine);
    filler(&mut s, P1, p1);
    filler(&mut s, P2, p2);
    (s.build(), goon)
}

/// CR 508.1c + CR 508.5: each proposed attack is checked against ITS defending
/// player — with two creatures, the Goon may attack the opponent with one but
/// not the opponent with three.
#[test]
fn goblin_goon_attacks_only_a_defender_with_fewer_creatures() {
    let (mut runner, goon) = goon_board(1, 1, 3);
    assert_eq!(
        offered_targets(&mut runner, goon),
        Some(vec![AttackTarget::Player(P1)]),
        "offered, and only against the smaller board"
    );
    let (mut runner, goon) = goon_board(1, 1, 3);
    assert!(attacks(&mut runner, goon, P1));
    let (mut runner, goon) = goon_board(1, 1, 3);
    assert!(!attacks(&mut runner, goon, P2));
}

/// Control: "more" is strict — two creatures against two can't attack.
#[test]
fn goblin_goon_cant_attack_an_equal_board() {
    let (mut runner, goon) = goon_board(1, 2, 2);
    assert!(!attacks(&mut runner, goon, P1));
    let (mut runner, goon) = goon_board(1, 2, 2);
    assert!(
        offered_targets(&mut runner, goon)
            .unwrap_or_default()
            .is_empty(),
        "no defender can be attacked"
    );
}

/// Two players: P1 controls the Goon (+ `p1` fillers); P0 attacks with one
/// creature (+ `p0` fillers).
fn goon_blocker_board(p0: usize, p1: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s, &[P0, P1]);
    let attacker = s.add_creature(P0, "Raider", 1, 1).id();
    filler(&mut s, P0, p0);
    let goon = s
        .add_creature_from_oracle(P1, "Goblin Goon", 6, 6, GOBLIN_GOON)
        .id();
    filler(&mut s, P1, p1);
    (s.build(), attacker, goon)
}

/// CR 506.2: the attacking player is the active player — the Goon blocks when
/// its controller has more creatures than the attacker's controller.
#[test]
fn goblin_goon_blocks_when_outnumbering_the_attacking_player() {
    let (runner, attacker, goon) = goon_blocker_board(0, 1);
    assert!(blocks(runner, attacker, goon));
}

/// Control: the attacking player has more creatures, so the Goon can't block.
#[test]
fn goblin_goon_cant_block_when_outnumbered() {
    let (runner, attacker, goon) = goon_blocker_board(2, 1);
    assert!(!blocks(runner, attacker, goon));
}

// ── Monstrous Hound ─────────────────────────────────────────────────────────

fn hound_board(mine: usize, theirs: usize) -> (GameRunner, ObjectId) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    library(&mut s, &[P0, P1]);
    let hound = s
        .add_creature_from_oracle(P0, "Monstrous Hound", 6, 6, MONSTROUS_HOUND)
        .id();
    for _ in 0..mine {
        s.add_basic_land(P0, ManaColor::Red);
    }
    for _ in 0..theirs {
        s.add_basic_land(P1, ManaColor::Blue);
    }
    (s.build(), hound)
}

/// Three lands against two: the Hound attacks.
#[test]
fn monstrous_hound_attacks_with_more_lands() {
    let (mut runner, hound) = hound_board(3, 2);
    assert!(attacks(&mut runner, hound, P1));
}

/// Control: three lands against three — the Hound stays home.
#[test]
fn monstrous_hound_cant_attack_without_more_lands() {
    let (mut runner, hound) = hound_board(3, 3);
    assert!(!attacks(&mut runner, hound, P1));
}
