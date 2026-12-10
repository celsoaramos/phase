//! Relatos da mesa de 10/12/2026 (MagicFinder).
//!
//! Drakuseth, Maw of Flames (relato e1b9d958): "deals 4 damage to any target and
//! 3 damage to each of up to two other targets" causava 3 de dano em TODAS as
//! criaturas — o segundo trecho virava dano em massa. CR 115.4 + CR 601.2c: são
//! até dois alvos anunciados, cada um diferente do primeiro.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

use super::rules::AttackTarget;

fn dmg(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

const DRAKUSETH_ORACLE: &str = "Flying\nWhenever Drakuseth attacks, Drakuseth deals 4 damage to any target and 3 damage to each of up to two other targets.";

fn choose_targets(runner: &mut GameRunner, picks: &[TargetRef], first: TargetRef) {
    let mut queue: Vec<TargetRef> = picks.to_vec();
    queue.reverse();
    let mut slots_seen = 0;
    while let WaitingFor::TriggerTargetSelection {
        target_slots,
        selection,
        ..
    } = runner.state().waiting_for.clone()
    {
        slots_seen += 1;
        assert!(
            slots_seen <= 4,
            "Drakuseth must ask for at most three targets"
        );
        let _ = &target_slots;
        if selection.current_slot > 0 {
            // CR 115.4: "other targets" — the first target is not offered again.
            assert!(
                !selection.current_legal_targets.contains(&first),
                "the 4-damage target must not be legal for the 3-damage slots"
            );
        }
        let next = queue.pop();
        runner
            .act(GameAction::ChooseTarget { target: next })
            .expect("choosing Drakuseth's target should succeed");
    }
    assert!(
        queue.is_empty(),
        "every planned target must have been chosen"
    );
}

#[test]
fn drakuseth_deals_three_only_to_up_to_two_other_targets() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drakuseth = scenario
        .add_creature(P0, "Drakuseth, Maw of Flames", 7, 7)
        .with_subtypes(vec!["Dragon"])
        .from_oracle_text_with_keywords(&["Flying"], DRAKUSETH_ORACLE)
        .id();
    let own: ObjectId = scenario.add_creature(P0, "Own Bystander", 5, 5).id();
    let a = scenario.add_creature(P1, "Target A", 6, 6).id();
    let b = scenario.add_creature(P1, "Target B", 6, 6).id();
    let c = scenario.add_creature(P1, "Target C", 6, 6).id();
    let untouched = scenario.add_creature(P1, "Untouched", 6, 6).id();
    let mut runner = scenario.build();

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(drakuseth, AttackTarget::Player(P1))])
        .expect("Drakuseth must be a legal attacker");
    let first = TargetRef::Object(a);
    choose_targets(
        &mut runner,
        &[first.clone(), TargetRef::Object(b), TargetRef::Object(c)],
        first,
    );
    runner.advance_until_stack_empty();

    assert_eq!(dmg(&runner, a), 4, "the any-target takes 4");
    assert_eq!(dmg(&runner, b), 3, "the first other target takes 3");
    assert_eq!(dmg(&runner, c), 3, "the second other target takes 3");
    assert_eq!(
        dmg(&runner, untouched),
        0,
        "an unchosen creature takes nothing"
    );
    assert_eq!(
        dmg(&runner, own),
        0,
        "Drakuseth's controller's creature takes nothing"
    );
    assert_eq!(dmg(&runner, drakuseth), 0, "Drakuseth takes nothing");
}

#[test]
fn drakuseth_may_choose_no_other_targets() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drakuseth = scenario
        .add_creature(P0, "Drakuseth, Maw of Flames", 7, 7)
        .with_subtypes(vec!["Dragon"])
        .from_oracle_text_with_keywords(&["Flying"], DRAKUSETH_ORACLE)
        .id();
    let a = scenario.add_creature(P1, "Target A", 6, 6).id();
    let b = scenario.add_creature(P1, "Bystander B", 6, 6).id();
    let mut runner = scenario.build();

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(drakuseth, AttackTarget::Player(P1))])
        .expect("Drakuseth must be a legal attacker");
    let first = TargetRef::Object(a);
    choose_targets(&mut runner, std::slice::from_ref(&first), first.clone());
    runner.advance_until_stack_empty();

    assert_eq!(dmg(&runner, a), 4);
    assert_eq!(
        dmg(&runner, b),
        0,
        "up to two: zero other targets hits nobody else"
    );
}
