//! MagicFinder telemetry, 16-25/12/2026 ("undo: Failed to restore GameState: persisted state
//! has unsettled resolution ownership at priority"): choosing the target or mode of a "when
//! you do" trigger opens a priority window while the finished resolution's carrier waits for
//! the next action to retire it. A game saved in that window (undo, reload, crash recovery)
//! was refused. Found again by playing the preconstructed decks and restoring at every step:
//! Seven of Nine, Caesar, Nyssa of Traken, Mind's Desire and Radiant Solar.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{PersistedGameState, PersistedRestoreFinalization, WaitingFor};
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

/// Saves and restores the game the way the table does.
fn restores(runner: &GameRunner) -> Result<(), String> {
    let json = serde_json::to_string(&PersistedGameState::capture(runner.state().clone()))
        .map_err(|error| error.to_string())?;
    serde_json::from_str::<PersistedGameState>(&json)
        .map_err(|error| error.to_string())?
        .prepare_for_restore(PersistedRestoreFinalization::DeferUntilRehydrated)
        .map_err(|error| error.to_string())?
        .finalize_after_rehydration(|_| Ok(()))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

/// Seven of Nine, Tertiary Adjunct: the reflexive trigger's target is chosen after the
/// ability's own instructions are done.
#[test]
fn a_game_saved_after_targeting_a_reflexive_trigger_restores() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Plains");
    scenario.add_card_to_library_top(P0, "Forest");
    let looter = scenario
        .add_creature_from_oracle(
            P0,
            "Looter Probe",
            2,
            2,
            "{T}: Draw a card, then discard a card. When you discard a nonland card this way, put two charge counters on up to one target artifact.",
        )
        .id();
    let relic = scenario
        .add_artifact_from_oracle(P0, "Relic", "{T}: Add {C}.")
        .id();
    let spare = scenario.add_creature_to_hand(P0, "Spare", 1, 1).id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: looter,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activates the looter");
    let mut targeted = false;
    for _ in 0..20 {
        assert_eq!(
            restores(&runner),
            Ok(()),
            "waiting for {:?}",
            runner.state().waiting_for
        );
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::DiscardChoice { .. } => GameAction::SelectCards { cards: vec![spare] },
            WaitingFor::TriggerTargetSelection { .. } => {
                targeted = true;
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(relic)),
                }
            }
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("the answer is accepted");
    }
    assert!(targeted, "the reflexive trigger asked for its target");
    let charge = runner.state().objects[&relic]
        .counters
        .values()
        .sum::<u32>();
    assert_eq!(charge, 2);
}

/// Velomachus Lorehold: the free spell is cast while the ability resolves, so its target
/// prompt belongs to an unfinished resolution ("undo: Failed to deserialize GameState:
/// stack report does not match its suspended operation", nine times in the same telemetry).
#[test]
fn a_game_saved_while_targeting_a_spell_cast_during_a_resolution_restores() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let caster = scenario
        .add_creature_from_oracle(
            P0,
            "Caster Probe",
            2,
            2,
            "{T}: You may cast a spell from your hand without paying its mana cost.",
        )
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Lightning Bolt",
            true,
            "Lightning Bolt deals 3 damage to any target.",
        )
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: caster,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activates the caster");
    let mut targeted = false;
    for _ in 0..20 {
        assert_eq!(
            restores(&runner),
            Ok(()),
            "waiting for {:?}",
            runner.state().waiting_for
        );
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { .. } => GameAction::SelectCards { cards: vec![bolt] },
            WaitingFor::TargetSelection { .. } => {
                targeted = true;
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                }
            }
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("the answer is accepted");
    }
    assert!(targeted, "the free spell asked for its target");
    assert_eq!(runner.life(P1), 17);
}
