//! MagicFinder coverage, lane C (mec58): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Inferno Trap
// ---------------------------------------------------------------------------

const INFERNO_TRAP: &str = "If you've been dealt damage by two or more creatures this turn, you may pay {R} rather than pay this spell's mana cost.\nInferno Trap deals 4 damage to target creature.";

struct TrapBoard {
    runner: GameRunner,
    trap: ObjectId,
    mountains: Vec<ObjectId>,
    target: ObjectId,
}

/// Three players. P1 is the active player and attacks `defender` with
/// `attackers` different 2/2 creatures; combat damage is dealt, and then P0
/// (Inferno Trap in hand, four Mountains) holds priority after combat. P2
/// controls the 4/4 the Trap aims at.
fn inferno_trap_after_combat(attackers: usize, defender: PlayerId) -> TrapBoard {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::PreCombatMain);
    let attacker_ids: Vec<ObjectId> = (0..attackers)
        .map(|i| s.add_creature(P1, &format!("Raider {i}"), 2, 2).id())
        .collect();
    let target = s.add_creature(P2, "Hill Giant Elder", 4, 4).id();
    let mountains = (0..4)
        .map(|_| s.add_basic_land(P0, ManaColor::Red))
        .collect();
    let trap = s
        .add_spell_to_hand_from_oracle(P0, "Inferno Trap", true, INFERNO_TRAP)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 3,
        })
        .id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.advance_to_combat();
    let attacks: Vec<_> = attacker_ids
        .iter()
        .map(|&a| (a, AttackTarget::Player(defender)))
        .collect();
    runner
        .declare_attackers(&attacks)
        .expect("P1 declares its attackers");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass priority into the declare-blockers step");
    }
    if runner.waiting_for_kind() == "DeclareBlockers" {
        runner.declare_blockers(&[]).expect("no blocks");
    }
    runner.combat_damage();
    // CR 117.3d: the players pass in turn order until P0 holds priority with
    // an empty stack after combat.
    for _ in 0..4 {
        if runner.state().waiting_for == (WaitingFor::Priority { player: P0 }) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass to P0");
    }
    assert_eq!(
        runner.state().waiting_for,
        WaitingFor::Priority { player: P0 },
        "P0 holds priority after combat"
    );
    assert!(runner.state().stack.is_empty());
    TrapBoard {
        runner,
        trap,
        mountains,
        target,
    }
}

fn tapped_mountains(b: &TrapBoard) -> usize {
    b.mountains
        .iter()
        .filter(|m| b.runner.state().objects[*m].tapped)
        .count()
}

fn cast_trap(b: &mut TrapBoard) {
    let target = b.target;
    b.runner
        .cast(b.trap)
        .target_objects(&[target])
        .accept_optional()
        .resolve();
}

/// CR 118.9 + CR 120.1: two different creatures dealt P0 damage this turn, so
/// the {R} alternative cost is offered — one Mountain is tapped — and the
/// Trap deals 4 damage to the 4/4, which dies.
#[test]
fn inferno_trap_costs_r_after_two_creatures_dealt_you_damage() {
    let mut b = inferno_trap_after_combat(2, P0);
    assert_eq!(b.runner.state().players[0].life, 16, "two 2/2s hit P0");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        1,
        "two creatures dealt P0 damage, so only {{R}} is paid"
    );
    assert_eq!(
        b.runner.state().objects[&b.target].zone,
        Zone::Graveyard,
        "4 damage destroys the 4/4"
    );
}

/// Control: one creature dealt P0 damage, so the gate is false and the full
/// {3}{R} is paid.
#[test]
fn inferno_trap_one_creature_pays_the_full_cost() {
    let mut b = inferno_trap_after_combat(1, P0);
    assert_eq!(b.runner.state().players[0].life, 18, "one 2/2 hit P0");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        4,
        "one creature is not two or more, so the full {{3}}{{R}} is paid"
    );
    assert_eq!(b.runner.state().objects[&b.target].zone, Zone::Graveyard);
}

/// Control: two creatures dealt damage to ANOTHER player (P2) this turn; P0
/// was dealt none, so the gate reads only damage dealt to the Trap's caster.
#[test]
fn inferno_trap_damage_to_another_player_does_not_count() {
    let mut b = inferno_trap_after_combat(2, P2);
    assert_eq!(b.runner.state().players[0].life, 20, "P0 was not hit");
    assert_eq!(b.runner.state().players[2].life, 16, "P2 was hit twice");
    cast_trap(&mut b);
    assert_eq!(
        tapped_mountains(&b),
        4,
        "damage to P2 does not open P0's alternative cost"
    );
}

