//! Field reports of 2026-12-07 (MagicFinder table, solo vs. AI).
//!
//! - Unbreakable Formation: the main-phase addendum ("put a +1/+1 counter on
//!   each of those creatures and they gain vigilance") did nothing — only the
//!   indestructible half applied.
//! - Qala, Ajani's Pridemate: "Whenever ~ attacks, other attacking creatures
//!   you control get +X/+0 …, where X is the number of counters on ~" left the
//!   other attackers unchanged.
//! - Rise and Shine: the artifact became a 0/0 creature but never got its four
//!   +1/+1 counters, so it died to state-based actions; overloaded, it still
//!   asked for a target and animated only that one artifact.
//!
//! Qala reproduces correctly here: the field report's Qala had no counters
//! (X = 0). The test stays as a guard for the attack-trigger pump.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

const FORMATION: &str = "Creatures you control gain indestructible until end of turn.\nAddendum — If you cast this spell during your main phase, put a +1/+1 counter on each of those creatures and they gain vigilance until end of turn.";
const QALA: &str = "Whenever Qala attacks, other attacking creatures you control get +X/+0 until end of turn, where X is the number of counters on Qala.\nWhenever you gain life, put a +1/+1 counter on Qala.\n{3}{W}: You gain 1 life.";
const RISE: &str = "Target noncreature artifact you control becomes a 0/0 artifact creature. Put four +1/+1 counters on each artifact that became a creature this way.\nOverload {4}{U}{U} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")";
const STONE: &str = "{T}: Add {C}.";

fn settle(runner: &mut GameRunner) {
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OrderTriggers { .. } => {
                engine::game::triggers::drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    return;
                }
            }
            other => panic!("unexpected waiting state: {other:?}"),
        }
    }
    panic!("stack did not settle");
}

fn cast(runner: &mut GameRunner, spell: ObjectId, targets: Vec<ObjectId>) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast spell");
}

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn unbreakable_formation_addendum_counters_and_vigilance() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P0, "Bear A", 2, 2).id();
    let b = scenario.add_creature(P0, "Bear B", 3, 3).id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Unbreakable Formation", true, FORMATION)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell, vec![]);
    settle(&mut runner);

    for id in [a, b] {
        let obj = &runner.state().objects[&id];
        assert!(
            obj.has_keyword(&Keyword::Indestructible),
            "indestructible half"
        );
        assert_eq!(
            counters(&runner, id),
            1,
            "addendum: +1/+1 counter on each of those creatures"
        );
        assert!(obj.has_keyword(&Keyword::Vigilance), "addendum: vigilance");
    }
    assert_eq!(counters(&runner, theirs), 0, "only creatures you control");
    assert!(!runner.state().objects[&theirs].has_keyword(&Keyword::Vigilance));
}

#[test]
fn qala_attack_pumps_other_attackers_by_its_counters() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let qala = scenario
        .add_creature_from_oracle(P0, "Qala, Ajani's Pridemate", 3, 3, QALA)
        .with_plus_counters(2)
        .id();
    let ally = scenario.add_creature(P0, "Cat Ally", 2, 1).id();
    let home = scenario.add_creature(P0, "Stay Home", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (qala, AttackTarget::Player(P1)),
            (ally, AttackTarget::Player(P1)),
        ])
        .expect("declare attackers");
    settle(&mut runner);

    let s = runner.state();
    assert_eq!(
        s.objects[&ally].power,
        Some(4),
        "other attacker gets +2/+0 (two counters on Qala)"
    );
    assert_eq!(s.objects[&ally].toughness, Some(1));
    assert_eq!(
        s.objects[&qala].power,
        Some(5),
        "Qala itself is not pumped (3 + 2 counters)"
    );
    assert_eq!(
        s.objects[&home].power,
        Some(1),
        "non-attacker is not pumped"
    );
}

fn rise_board(n: usize) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut stones = Vec::new();
    for i in 0..n {
        stones.push(
            scenario
                .add_artifact_from_oracle(P0, &format!("Stone {i}"), STONE)
                .id(),
        );
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Rise and Shine", false, RISE)
        .id();
    (scenario.build(), spell, stones)
}

#[test]
fn rise_and_shine_target_gets_four_counters() {
    let (mut runner, spell, stones) = rise_board(2);
    cast(&mut runner, spell, vec![stones[0]]);
    if matches!(
        runner.state().waiting_for,
        WaitingFor::AlternativeCastChoice { .. }
    ) {
        runner
            .act(GameAction::ChooseAlternativeCast {
                choice: AlternativeCastDecision::Normal,
            })
            .expect("normal cast");
    }
    if let WaitingFor::TargetSelection { .. } = runner.state().waiting_for {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(stones[0])),
            })
            .expect("target the stone");
    }
    settle(&mut runner);
    let s = runner.state();
    assert!(
        s.battlefield.contains(&stones[0]),
        "the animated artifact survives"
    );
    assert_eq!(counters(&runner, stones[0]), 4);
    assert_eq!(s.objects[&stones[0]].power, Some(4));
    assert_eq!(
        counters(&runner, stones[1]),
        0,
        "untargeted artifact untouched"
    );
}

#[test]
fn rise_and_shine_overload_counters_on_each() {
    let (mut runner, spell, stones) = rise_board(2);
    let pool = &mut runner
        .state_mut()
        .players
        .iter_mut()
        .find(|p| p.id == P0)
        .expect("P0")
        .mana_pool;
    for _ in 0..6 {
        pool.add(ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]));
    }
    cast(&mut runner, spell, vec![]);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::AlternativeCastChoice { .. }
        ),
        "expected the overload choice, got {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::ChooseAlternativeCast {
            choice: AlternativeCastDecision::Alternative,
        })
        .expect("overload");
    settle(&mut runner);
    for id in stones {
        assert!(
            runner.state().battlefield.contains(&id),
            "each animated artifact survives"
        );
        assert_eq!(counters(&runner, id), 4);
        assert_eq!(runner.state().objects[&id].power, Some(4));
    }
}

#[test]
fn those_creatures_after_a_broadcast_grant_on_the_same_line() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P0, "Bear A", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe", true, "Creatures you control gain indestructible until end of turn. Put a +1/+1 counter on each of those creatures and they gain vigilance until end of turn.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell, vec![]);
    settle(&mut runner);
    let obj = &runner.state().objects[&a];
    assert_eq!(counters(&runner, a), 1, "same-line counters");
    assert!(obj.has_keyword(&Keyword::Vigilance), "same-line vigilance");
}
