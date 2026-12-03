//! MagicFinder issue #565 (telemetry, 6 players in 48 h on v0.125.0): undo failed
//! with "Failed to deserialize GameState: copiable trigger origins do not align
//! with the active base set". A token copy keeps the copiable trigger set of its
//! source together with one printed origin per slot (CR 707.2); the cast-only
//! triggers (Offspring's "if you do, when this creature enters…", "if it was
//! kicked") are then stripped from the copy (CR 601.2f + CR 702.175a), but the
//! origins were left at the old length, so the next save/undo was refused.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{
    CastPaymentMode, PersistedGameState, PersistedRestoreFinalization, WaitingFor,
};
use engine::types::mana::{ManaColor, ManaType, ManaUnit};
use engine::types::phase::Phase;

const VINELASHER_ORACLE: &str = "\
Offspring {2} (You may pay an additional {2} as you cast this spell. If you do, when this creature enters, create a 1/1 token copy of it.)\n\
Landfall — Whenever a land you control enters, this creature deals 1 damage to target opponent.";

fn fund_mana(runner: &mut GameRunner, count: usize) {
    let p0 = runner
        .state_mut()
        .players
        .iter_mut()
        .find(|p| p.id == P0)
        .unwrap();
    for _ in 0..count {
        p0.mana_pool.add(ManaUnit {
            color: ManaType::Colorless,
            source_id: engine::types::identifiers::ObjectId(0),
            pip_id: engine::types::mana::ManaPipId(0),
            supertype: None,
            source_could_produce_two_or_more_colors: false,
            restrictions: Vec::new(),
            grants: vec![],
            expiry: None,
        });
    }
}

fn pass_until_priority(runner: &mut GameRunner) {
    for _ in 0..40 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && runner.state().stack.is_empty()
        {
            break;
        }
        if runner.act(GameAction::PassPriority).is_err() {
            break;
        }
    }
}

/// The engine's own save/undo restore pipeline.
fn round_trip(runner: &GameRunner) -> Result<GameRunner, String> {
    let json = serde_json::to_string(&PersistedGameState::capture(runner.state().clone()))
        .map_err(|e| format!("serialize: {e}"))?;
    let state = serde_json::from_str::<PersistedGameState>(&json)
        .map_err(|e| format!("decode: {e}"))?
        .prepare_for_restore(PersistedRestoreFinalization::DeferUntilRehydrated)
        .map_err(|e| format!("admit: {e:?}"))?
        .finalize_after_rehydration(|_| Ok(()))
        .map_err(|e| format!("publish: {e:?}"))?;
    Ok(GameRunner::from_state(state))
}

#[test]
fn offspring_token_copy_survives_save_and_undo() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::Black);
    let spell_id = scenario
        .add_creature_to_hand_from_oracle(P0, "Iridescent Vinelasher", 1, 2, VINELASHER_ORACLE)
        .with_subtypes(vec!["Lizard", "Assassin"])
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell_id].card_id;
    fund_mana(&mut runner, 5);

    runner
        .act(GameAction::CastSpell {
            object_id: spell_id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast should start");
    loop {
        match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalCost { pay: true })
                    .expect("pay offspring");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay mana");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected waiting_for during cast: {other:?}"),
        }
    }
    pass_until_priority(&mut runner);

    let token = runner
        .state()
        .battlefield
        .iter()
        .filter_map(|id| runner.state().objects.get(id))
        .find(|o| o.is_token && o.card_types.core_types.contains(&CoreType::Creature))
        .expect("offspring token on the battlefield");
    assert_eq!(
        token.validate_trigger_definitions(),
        Ok(()),
        "the copy's printed origins follow its stripped trigger set"
    );
    let token_id = token.id;
    let landfall_slots = token.trigger_definitions.iter_all().count();
    assert_eq!(landfall_slots, 1, "the copy keeps only Landfall");

    let restored = round_trip(&runner).expect("save/undo restores the state with the token copy");
    assert_eq!(
        restored.state().objects[&token_id]
            .trigger_definitions
            .iter_all()
            .count(),
        1,
        "the restored copy still has Landfall"
    );
}
