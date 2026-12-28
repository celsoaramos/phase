//! MagicFinder "jogada ruim do robô" f0c7d441, 28/12/2026: Chaos Warp on the robot's own
//! Indulgent Aristocrat with the opponent's commander and Sol Ring also legal. Cruel
//! Celebrant's "dies" trigger excused it, though nothing dies (`tactical_gate/mf_flags_1225.rs`).

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

/// Controllers of the targets the robot still considers.
fn considered(state: &GameState, player: PlayerId) -> Vec<PlayerId> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .filter_map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some(state.objects[&id].controller),
            _ => None,
        })
        .collect()
}

#[test]
fn flag_f0c7d441_chaos_warp_is_not_aimed_at_the_robots_own_creature() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-f0c7d441-chaos-warp.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    let targets = considered(&state, P1);
    assert!(!targets.is_empty());
    assert!(targets.iter().all(|&player| player == P0), "{targets:?}");
}

/// A trigger the removal does set off still leaves the robot's own permanent on offer.
#[test]
fn own_targets_stay_on_offer_when_the_removal_sets_off_a_trigger() {
    const WARP: &str = "The owner of target permanent shuffles it into their library, then reveals the top card of their library. If it's a permanent card, they put it onto the battlefield.";
    const DESTROY: &str = "Destroy target creature.";
    const DIES: &str = "Whenever another creature you control dies, draw a card.";
    const LEAVES: &str =
        "Whenever another creature you control leaves the battlefield, draw a card.";
    let considers_own = |removal: &str, trigger: &str| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_basic_land(P0, ManaColor::Red);
        scenario.with_library_top(P0, &["Island"; 5]);
        scenario.add_creature_from_oracle(P0, "Watcher", 1, 1, trigger);
        scenario.add_creature(P0, "Own Creature", 1, 1);
        scenario.add_creature(P1, "Their Creature", 2, 2);
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Removal", true, removal)
            .with_mana_cost(ManaCost::generic(1))
            .id();
        let mut runner = scenario.build();
        let cast = legal_actions(runner.state())
            .into_iter()
            .find(|action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell))
            .expect("castable");
        runner.act(cast).expect("cast");
        considered(runner.state(), P0).contains(&P0)
    };
    assert!(!considers_own(WARP, DIES));
    assert!(considers_own(WARP, LEAVES));
    assert!(considers_own(DESTROY, DIES));
}
