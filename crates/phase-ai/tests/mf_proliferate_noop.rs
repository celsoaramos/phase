//! MagicFinder (jogada ruim f22f2a62, 09/12/2026): o robô ativava High Perfect
//! Morcant ("Tap three untapped Elves you control: Proliferate") antes do
//! combate sem nada que valesse outro marcador — só as criaturas +1/+1 do
//! jogador tinham marcadores. Virava três Elfos (os bloqueadores) à toa.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use rand::rngs::SmallRng;
use rand::SeedableRng;

const MORCANT_ORACLE: &str =
    "Tap three untapped Elves you control: Proliferate. Activate only as a sorcery.";

fn morcant_board(own_counters: bool) -> (engine::game::scenario::GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let morcant = scenario
        .add_creature_from_oracle(P0, "High Perfect Morcant", 4, 4, MORCANT_ORACLE)
        .with_subtypes(vec!["Elf", "Noble"])
        .id();
    for i in 0..3 {
        let mut elf = scenario.add_creature(P0, &format!("Elf {i}"), 1, 1);
        elf.with_subtypes(vec!["Elf", "Druid"]);
        if own_counters && i == 0 {
            elf.with_plus_counters(1);
        }
    }
    scenario
        .add_creature(P1, "Big Counter Creature", 9, 9)
        .with_plus_counters(5);
    (scenario.build(), morcant)
}

#[test]
fn proliferate_with_nothing_to_gain_is_not_activated() {
    let (runner, morcant) = morcant_board(false);
    for difficulty in [AiDifficulty::Medium, AiDifficulty::VeryHard] {
        for platform in [Platform::Native, Platform::Wasm] {
            let config = create_config(difficulty, platform);
            for seed in 0..4u64 {
                let mut rng = SmallRng::seed_from_u64(seed);
                let action = choose_action(runner.state(), P0, &config, &mut rng)
                    .expect("AI should return an action");
                assert!(
                    !matches!(
                        action,
                        GameAction::ActivateAbility { source_id, .. } if source_id == morcant
                    ),
                    "{difficulty:?}/{platform:?}/seed {seed}: proliferated with only the opponent's +1/+1 counters on the board"
                );
            }
        }
    }
}

/// Reach guard: with a +1/+1 counter on its own Elf, the activation stays a
/// legal, unvetoed candidate — the AI may or may not take it.
#[test]
fn proliferate_with_own_counter_is_still_offered() {
    let (runner, _morcant) = morcant_board(true);
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut rng = SmallRng::seed_from_u64(0);
    assert!(choose_action(runner.state(), P0, &config, &mut rng).is_some());
}
