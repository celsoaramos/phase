//! Relatos da mesa, rodada de 26/12/2026 14h UTC: criatura que ataca se puder diante de
//! Ghostly Prison (o turno não andava).

use engine::game::combat::{AttackTarget, CombatRequirement};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

const GHOSTLY_PRISON: &str = "Creatures can't attack you unless their controller pays {2} for \
each creature they control that's attacking you.";
const JUGGERNAUT: &str = "This creature attacks each combat if able.";
const ARCHANGEL_OF_TITHES: &str = "Flying\n\
As long as this creature is untapped, creatures can't attack you or planeswalkers you control \
unless their controller pays {1} for each of those creatures.\n\
As long as this creature is attacking, creatures can't block unless their controller pays {1} \
for each of those creatures.";
const MUST_BLOCK: &str = "This creature blocks each combat if able.";

fn attack_badge(runner: &GameRunner, id: ObjectId) -> Option<CombatRequirement> {
    match &runner.state().waiting_for {
        WaitingFor::DeclareAttackers {
            attacker_constraints,
            valid_attacker_ids,
            ..
        } => {
            assert!(valid_attacker_ids.contains(&id), "it may still attack");
            attacker_constraints.get(&id).cloned()
        }
        other => panic!("expected the attack declaration, got {other:?}"),
    }
}

fn no_attack(runner: &mut GameRunner) -> Result<(), String> {
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![],
            bands: vec![],
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

fn juggernaut_board(prison: bool, planeswalker: bool) -> (GameRunner, ObjectId, Option<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let juggernaut = scenario
        .add_creature_from_oracle(P0, "Juggernaut", 5, 3, JUGGERNAUT)
        .id();
    if prison {
        scenario.add_enchantment_from_oracle(P1, "Ghostly Prison", GHOSTLY_PRISON);
    }
    let walker = planeswalker.then(|| {
        scenario
            .add_planeswalker_from_oracle(P1, "Jace Beleren", "Jace", 3, "")
            .id()
    });
    let mut runner = scenario.build();
    runner.advance_to_combat();
    (runner, juggernaut, walker)
}

/// CR 508.1d: the tax is never required, so the declaration is not marked as mandatory.
#[test]
fn a_taxed_attack_is_not_shown_as_required() {
    let (mut runner, juggernaut, _) = juggernaut_board(true, false);
    assert_eq!(attack_badge(&runner, juggernaut), None);

    // Declining the tax comes back to a declaration that still carries no requirement.
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(juggernaut, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("a taxed attack may be proposed");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::CombatTaxPayment { .. }
    ));
    runner
        .act(GameAction::PayCombatTax { accept: false })
        .expect("the tax may be declined");
    assert_eq!(attack_badge(&runner, juggernaut), None);
    no_attack(&mut runner).expect("attacking with nothing is legal");
}

/// Control: without the tax the requirement is shown and enforced.
#[test]
fn a_free_attack_is_still_required() {
    let (mut runner, juggernaut, _) = juggernaut_board(false, false);
    assert!(matches!(
        attack_badge(&runner, juggernaut),
        Some(CombatRequirement::MustAttack { .. })
    ));
    no_attack(&mut runner).expect_err("Juggernaut has to attack");
}

/// Ghostly Prison only protects the player: a planeswalker can be attacked for free, so the
/// requirement stands.
#[test]
fn a_free_planeswalker_keeps_the_requirement() {
    let (mut runner, juggernaut, walker) = juggernaut_board(true, true);
    assert!(matches!(
        attack_badge(&runner, juggernaut),
        Some(CombatRequirement::MustAttack { .. })
    ));
    no_attack(&mut runner).expect_err("the planeswalker can be attacked for free");
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(juggernaut, AttackTarget::Planeswalker(walker.unwrap()))],
            bands: vec![],
        })
        .expect("attacking the planeswalker satisfies the requirement");
}

fn block_badge(tax: bool) -> (GameRunner, Option<CombatRequirement>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let attacker = if tax {
        scenario
            .add_creature_from_oracle(P0, "Archangel of Tithes", 3, 5, ARCHANGEL_OF_TITHES)
            .id()
    } else {
        scenario.add_creature(P0, "Hill Giant", 3, 3).id()
    };
    let ground = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let blocker = scenario
        .add_creature_from_oracle(P1, "Eager Guard", 2, 2, MUST_BLOCK)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (attacker, AttackTarget::Player(P1)),
            (ground, AttackTarget::Player(P1)),
        ])
        .expect("both attack");
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("priority may be passed");
    }
    let badge = match &runner.state().waiting_for {
        WaitingFor::DeclareBlockers {
            blocker_constraints,
            valid_block_targets,
            ..
        } => {
            assert!(
                valid_block_targets.contains_key(&blocker),
                "it may still block"
            );
            blocker_constraints.get(&blocker).cloned()
        }
        other => panic!("expected the block declaration, got {other:?}"),
    };
    (runner, badge)
}

/// CR 509.1c: the block-side twin (Archangel of Tithes attacking).
#[test]
fn a_taxed_block_is_not_shown_as_required() {
    let no_block = GameAction::DeclareBlockers {
        assignments: vec![],
    };
    let (mut taxed, badge) = block_badge(true);
    assert_eq!(badge, None);
    taxed
        .act(no_block.clone())
        .expect("blocking with nothing is legal");

    let (mut free, badge) = block_badge(false);
    assert!(matches!(badge, Some(CombatRequirement::MustBlock { .. })));
    free.act(no_block).expect_err("the guard has to block");
}
