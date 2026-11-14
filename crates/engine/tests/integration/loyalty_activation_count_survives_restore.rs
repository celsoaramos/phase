//! CR 606.3: a planeswalker's loyalty abilities can be activated only once per
//! turn. Relato da mesa (08/12/2026, Liliana, Dreadhorde General): the robot
//! activated +1 and then -4 in the same main phase. The mesa saves the engine
//! state (`exportState`) and restores it (undo, crash recovery, reload); the
//! per-object `loyalty_activations_this_turn` count must survive that round
//! trip, or the restored planeswalker offers a second loyalty activation.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::ability::{
    AbilityCost, AbilityDefinition, AbilityKind, Effect, QuantityExpr, TargetFilter,
};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, PersistedGameState};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

fn walker_after_one_activation() -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let draw = || Effect::Draw {
        count: QuantityExpr::Fixed { value: 1 },
        target: TargetFilter::Controller,
    };
    let pw = scenario
        .add_creature(P0, "Restore Walker", 0, 0)
        .as_planeswalker_with_loyalty("Test", 6)
        .with_ability_definition(
            AbilityDefinition::new(AbilityKind::Activated, draw())
                .cost(AbilityCost::Loyalty { amount: 1 })
                .sorcery_speed(),
        )
        .with_ability_definition(
            AbilityDefinition::new(AbilityKind::Activated, draw())
                .cost(AbilityCost::Loyalty { amount: -4 })
                .sorcery_speed(),
        )
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: pw,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the +1 activates");
    runner.resolve_top();
    assert!(runner.state().stack.is_empty(), "the +1 resolved");
    (runner, pw)
}

fn loyalty_activations_offered(state: &GameState, pw: ObjectId) -> usize {
    legal_actions(state)
        .iter()
        .filter(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == pw))
        .count()
}

#[test]
fn second_loyalty_activation_is_refused_live() {
    let (runner, pw) = walker_after_one_activation();
    assert_eq!(runner.state().objects[&pw].loyalty_activations_this_turn, 1);
    assert_eq!(loyalty_activations_offered(runner.state(), pw), 0);
}

#[test]
fn loyalty_activation_count_survives_trusted_restore() {
    let (runner, pw) = walker_after_one_activation();
    let json = serde_json::to_string(&PersistedGameState::capture(runner.state().clone()))
        .expect("the state serializes");
    let restored = serde_json::from_str::<PersistedGameState>(&json)
        .expect("the save decodes")
        .into_game_state()
        .expect("the save restores");
    assert_eq!(
        restored.objects[&pw].loyalty_activations_this_turn, 1,
        "CR 606.3: the count survives"
    );
    assert_eq!(
        loyalty_activations_offered(&restored, pw),
        0,
        "no second loyalty activation after restore"
    );
}
