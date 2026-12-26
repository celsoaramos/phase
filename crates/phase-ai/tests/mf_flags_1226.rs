//! MagicFinder "jogada ruim do robô" 2b328b94, 26/12/2026
//! (`tactical_gate/mf_flags_1226.rs`): Aether Meltdown (-4/-0) cast on a lone 1/1. The
//! recorded position does not restore on this engine (it predates the ability onset
//! record), so the board is rebuilt here.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

fn casts_the_aura(state: &GameState, player: PlayerId) -> bool {
    let wanted = |action: &GameAction| {
        matches!(action, GameAction::CastSpell { object_id, .. }
            if state.objects[object_id].card_types.subtypes.iter().any(|s| s == "Aura"))
    };
    assert!(
        engine::ai_support::legal_actions(state).iter().any(wanted),
        "the cast is legal"
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

const MELTDOWN: &str =
    "Enchant creature\nWhen this Aura enters, you get {E}{E}.\nEnchanted creature gets -4/-0.";

/// The Aura in hand with four Islands against an opposing creature of `power`.
fn aura_against(text: &str, power: i32, more: impl FnOnce(&mut GameScenario)) -> GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    scenario
        .add_creature_to_hand(P0, "Test Aura", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant"], text)
        .with_mana_cost(ManaCost::generic(2));
    scenario.add_creature(P1, "Attacker", power, 4);
    more(&mut scenario);
    scenario.build().state().clone()
}

#[test]
fn flag_2b328b94_it_waits_for_a_creature_worth_shrinking() {
    assert!(!casts_the_aura(&aura_against(MELTDOWN, 1, |_| {}), P0));
    assert!(casts_the_aura(&aura_against(MELTDOWN, 5, |_| {}), P0));
}

#[test]
fn an_aura_that_does_more_than_shrink_is_kept() {
    for text in [
        "Enchant creature\nEnchanted creature gets -2/-0 and can't block.",
        "Enchant creature\nWhen this Aura enters, draw a card.\nEnchanted creature gets -4/-0.",
    ] {
        assert!(casts_the_aura(&aura_against(text, 1, |_| {}), P0), "{text}");
    }
}

#[test]
fn constellation_keeps_the_cast() {
    let state = aura_against(MELTDOWN, 1, |scenario| {
        scenario.add_enchantment_from_oracle(
            P0,
            "Observer",
            "Whenever an enchantment you control enters, draw a card.",
        );
    });
    assert!(casts_the_aura(&state, P0));
}

/// Flag f8323015: Collision Course with only the robot's own Vehicle and artifact to aim at.
#[test]
fn collision_course_does_not_hit_its_own_vehicle() {
    let course = |opposing_creature: bool| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for _ in 0..3 {
            scenario.add_basic_land(P0, ManaColor::Red);
        }
        scenario
            .add_creature(P0, "Glidecar", 3, 4)
            .as_artifact()
            .with_subtypes(vec!["Vehicle"]);
        if opposing_creature {
            scenario.add_creature(P1, "Target", 3, 1);
        }
        let spell = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Collision Course",
                false,
                "Choose one —\n• Collision Course deals X damage to target creature, where X is the number of permanents you control that are creatures and/or Vehicles.\n• Destroy target artifact.",
            )
            .with_mana_cost(ManaCost::generic(2))
            .id();
        let state = scenario.build().state().clone();
        let config = create_config(AiDifficulty::VeryHard, Platform::Native);
        score_candidates(&state, P0, &config)
            .iter()
            .any(|(action, score)| {
                score.is_finite()
                    && matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell)
            })
    };
    assert!(!course(false));
    assert!(course(true));
}
