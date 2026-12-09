//! MagicFinder (relato 6fb69b35, 09/12/2026): o robô baixava Chrome Mox e recusava
//! a impressão com Lightning Bolt na mão — um Mox que nunca gera mana.

use engine::game::scenario::{GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use rand::rngs::SmallRng;
use rand::SeedableRng;

// ── Imprint (relato de 09/12/2026) ───────────────────────────────────────

/// Chrome Mox's only mana ability reads the exiled card's colors (CR 607.2a,
/// linked abilities). Declining the imprint leaves a permanent that can never
/// produce mana, so with a qualifying card in hand the AI must accept.
#[test]
fn chrome_mox_imprints_a_qualifying_card_from_hand() {
    for difficulty in [AiDifficulty::Medium, AiDifficulty::VeryHard] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let mox = scenario
            .add_artifact_to_hand_from_oracle(
                P0,
                "Chrome Mox",
                "Imprint — When this artifact enters, you may exile a nonartifact, nonland card from your hand.\n{T}: Add one mana of any of the exiled card's colors.",
            )
            .with_mana_cost(ManaCost::zero())
            .id();
        for _ in 0..2 {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    "Lightning Bolt",
                    true,
                    "Lightning Bolt deals 3 damage to any target.",
                )
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![engine::types::mana::ManaCostShard::Red],
                    generic: 0,
                })
                .with_color(vec![ManaColor::Red]);
        }
        scenario.add_land_to_hand(P0, "Mountain");
        let mut runner = scenario.build();
        let _ = runner.cast(mox).commit().stop_at_optional().resolve();
        for _ in 0..6 {
            if matches!(
                runner.state().waiting_for,
                WaitingFor::OptionalEffectChoice { .. }
            ) {
                break;
            }
            runner.pass_both_players();
        }
        assert!(
            matches!(
                runner.state().waiting_for,
                WaitingFor::OptionalEffectChoice { .. }
            ),
            "expected the imprint prompt, got {:?}",
            runner.state().waiting_for
        );
        for platform in [Platform::Native, Platform::Wasm] {
            let config = create_config(difficulty, platform);
            for seed in 0..4u64 {
                let mut rng = SmallRng::seed_from_u64(seed);
                let action = choose_action(runner.state(), P0, &config, &mut rng)
                    .expect("AI should return an action");
                assert_eq!(
                    action,
                    GameAction::DecideOptionalEffect { accept: true },
                    "{difficulty:?}/{platform:?}/seed {seed} declined Chrome Mox's imprint with Lightning Bolt in hand"
                );
            }
        }
    }
}
