//! Relatos da mesa, rodada de 23/12/2026 19h.

use super::support::shared_card_db;
use engine::game::combat::{refresh_combat_declaration_waiting_for, AttackTarget};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::game_state::{PersistedGameState, PersistedRestoreFinalization, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// The engine-wasm `restoreState` sequence: printed faces, then the combat prompt.
fn restored(runner: &GameRunner) -> GameRunner {
    let db = shared_card_db().expect("fixture loads");
    let json = serde_json::to_string(&PersistedGameState::capture(runner.state().clone()))
        .expect("state serializes");
    let state = serde_json::from_str::<PersistedGameState>(&json)
        .expect("persisted state decodes")
        .prepare_for_restore(PersistedRestoreFinalization::DeferUntilRehydrated)
        .expect("persisted state is admissible")
        .finalize_after_rehydration(|state| {
            engine::game::printed_cards::rehydrate_game_from_card_db_with_finalization(
                state,
                db,
                engine::game::printed_cards::CardDbRehydrationFinalization::Defer,
            );
            refresh_combat_declaration_waiting_for(state);
            Ok(())
        })
        .expect("restored state is publishable");
    GameRunner::from_state(state)
}

fn may_attack(runner: &GameRunner, id: ObjectId) -> bool {
    match &runner.state().waiting_for {
        WaitingFor::DeclareAttackers {
            valid_attacker_ids, ..
        } => valid_attacker_ids.contains(&id),
        other => panic!("expected the attack declaration, got {other:?}"),
    }
}

/// Surrak and Goreclaw (relato 23e4aa0b): after a restore (undo, reload) at the
/// attack declaration, the creature with granted haste was left out of the attackers.
#[test]
fn granted_haste_survives_a_restore_at_the_attack_declaration() {
    let db = shared_card_db().expect("fixture loads");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_real_card(P0, "Surrak and Goreclaw", Zone::Battlefield, db);
    let bear = scenario.add_real_card(P0, "Grizzly Bears", Zone::Hand, db);
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, bear, false, vec![]); 2],
    );
    let mut runner = scenario.build();
    runner.cast(bear).resolve();
    runner.advance_until_stack_empty();
    runner.advance_to_combat();
    assert!(may_attack(&runner, bear), "haste works before the restore");
    let mut runner = restored(&runner);
    assert!(may_attack(&runner, bear), "and after it");
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("legal attack");
}
