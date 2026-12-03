//! Jogadas ruins do robô de 02/12/2026 (rotina de relatos de 03/12).

use engine::game::scenario::{GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use rand::rngs::SmallRng;
use rand::SeedableRng;

fn ai_choose_at_all_difficulties(
    state: &engine::types::game_state::GameState,
) -> Vec<(AiDifficulty, GameAction)> {
    [
        AiDifficulty::Easy,
        AiDifficulty::Medium,
        AiDifficulty::Hard,
        AiDifficulty::VeryHard,
    ]
    .into_iter()
    .map(|difficulty| {
        let config = create_config(difficulty, Platform::Native);
        let mut rng = SmallRng::seed_from_u64(42);
        let action =
            choose_action(state, P0, &config, &mut rng).expect("AI should return an action");
        (difficulty, action)
    })
    .collect()
}

// ── Dredge with a near-empty library (jogada ruim de 02/12/2026) ────────

/// The Gitrog Monster + The Necrobloom: the AI accepted every dredge with 6 and then 2 cards
/// left in its library and milled itself out. Accepting a dredge that leaves fewer than
/// ten cards is refused; the AI declines and draws normally.
fn dredge_offer_state(library: usize) -> engine::types::game_state::GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_to_graveyard(P0, "Dredger", 1, 1)
        .from_oracle_text_with_keywords(&["Dredge"], "Dredge 2");
    for i in 0..library {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let probe = scenario
        .add_spell_to_hand_from_oracle(P0, "Draw Probe", true, "Draw a card.")
        .id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![])],
    );
    let mut runner = scenario.build();
    runner.cast(probe).resolve();
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::ReplacementChoice { .. }
        ) {
            break;
        }
        let _ = runner.act(GameAction::PassPriority);
    }
    assert_eq!(
        engine::game::replacement::pending_optional_dredge_value(runner.state()),
        Some(2),
        "reach-guard: the draw parked on the dredge accept/decline, got {:?}",
        runner.state().waiting_for
    );
    runner.state().clone()
}

#[test]
fn declines_dredge_that_would_mill_the_library_out() {
    let state = dredge_offer_state(4);
    for (difficulty, action) in ai_choose_at_all_difficulties(&state) {
        assert_eq!(
            action,
            GameAction::ChooseReplacement { index: 1 },
            "{difficulty:?} must decline the dredge with 4 cards in its library"
        );
    }
}

// ── Sacrifice outlet that only grows itself (jogadas ruins de 02/12/2026) ──

const SPAWNING_PIT: &str = "Sacrifice a creature: Put a charge counter on this artifact.\n{1}, \
Remove two charge counters from this artifact: Create a 2/2 colorless Spawn artifact creature \
token.";

/// Spawning Pit: with nothing threatening its creatures, the AI sacrificed its commander and
/// every creature at the opponent's upkeep for charge counters it never spent.
#[test]
fn does_not_sacrifice_creatures_to_grow_spawning_pit_for_nothing() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let pit = scenario
        .add_artifact_from_oracle(P0, "Spawning Pit", SPAWNING_PIT)
        .id();
    scenario.add_creature(P0, "Omnath", 5, 5);
    scenario.add_creature(P0, "Grizzly Bears", 2, 2);
    let state = scenario.build().state().clone();
    assert!(
        engine::ai_support::legal_actions(&state)
            .iter()
            .any(|action| matches!(
                action,
                GameAction::ActivateAbility { source_id, ability_index: 0, .. } if *source_id == pit
            )),
        "reach-guard: the sacrifice ability is legal"
    );
    for (difficulty, action) in ai_choose_at_all_difficulties(&state) {
        assert!(
            !matches!(
                action,
                GameAction::ActivateAbility { source_id, ability_index: 0, .. } if source_id == pit
            ),
            "{difficulty:?} sacrificed a creature to grow Spawning Pit: {action:?}"
        );
    }
}
