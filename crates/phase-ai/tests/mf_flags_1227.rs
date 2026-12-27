//! MagicFinder "jogada ruim do robô" fe690476 and f2e26a6d, 27/12/2026: Sinister Possession on
//! the robot's own creature (`effect_classify::aura_polarity`) and Moment of Craving on a 2/3
//! before attackers (`tactical_gate/mf_flags_1227.rs`).

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

/// Whether the robot still considers casting `spell`, which must be legal.
fn casts(state: &GameState, player: PlayerId, spell: ObjectId) -> bool {
    let wanted = |action: &GameAction| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell);
    assert!(legal_actions(state).iter().any(wanted), "it is legal");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

fn position(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

#[test]
fn flag_fe690476_sinister_possession_is_not_put_on_the_robots_own_creature() {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-fe690476-sinister-possession.json.gz"
    ));
    assert!(!casts(&state, P1, ObjectId(81)));
}

#[test]
fn flag_f2e26a6d_moment_of_craving_is_not_spent_on_a_creature_it_cannot_kill() {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-f2e26a6d-moment-of-craving.json.gz"
    ));
    assert!(!casts(&state, P1, ObjectId(68)));
}

#[test]
fn sinister_possession_is_cast_once_the_opponent_has_a_creature() {
    let possession = |theirs: bool| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PostCombatMain);
        scenario.add_basic_land(P0, ManaColor::Black);
        scenario.add_creature(P0, "Own Creature", 1, 1);
        if theirs {
            scenario.add_creature(P1, "Their Creature", 4, 4);
        }
        let spell = scenario
            .add_creature_to_hand(P0, "Sinister Possession", 0, 0)
            .as_enchantment()
            .with_subtypes(vec!["Aura"])
            .from_oracle_text_with_keywords(
                &["Enchant"],
                "Enchant creature\nWhenever enchanted creature attacks or blocks, its controller loses 2 life.",
            )
            .with_mana_cost(ManaCost::generic(1))
            .id();
        casts(scenario.build().state(), P0, spell)
    };
    assert!(!possession(false));
    assert!(possession(true));
}

const CRAVING: &str = "Target creature gets -2/-2 until end of turn. You gain 2 life.";

fn craving(
    phase: Phase,
    toughness: i32,
    instant: bool,
    more: impl FnOnce(&mut GameScenario),
) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    for _ in 0..2 {
        scenario.add_basic_land(P0, ManaColor::Black);
    }
    scenario.add_creature(P1, "Their Creature", 2, toughness);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Moment of Craving", instant, CRAVING)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    more(&mut scenario);
    casts(scenario.build().state(), P0, spell)
}

#[test]
fn a_shrink_is_held_only_when_it_kills_nothing() {
    let main = Phase::PreCombatMain;
    assert!(!craving(main, 3, true, |_| {}), "a 2/3 survives");
    assert!(craving(main, 2, true, |_| {}), "a 2/2 dies");
    assert!(
        craving(main, 3, false, |_| {}),
        "a sorcery may open the way for an attack"
    );
    assert!(
        !craving(Phase::PostCombatMain, 3, false, |_| {}),
        "a sorcery after combat"
    );
}

#[test]
fn a_shrink_that_kills_nothing_is_kept_when_something_else_pays_for_it() {
    let main = Phase::PreCombatMain;
    assert!(
        craving(main, 3, true, |scenario| {
            scenario.add_creature_from_oracle(
                P0,
                "Life Reward",
                1,
                1,
                "Whenever you gain life, put a +1/+1 counter on this creature.",
            );
        }),
        "the life is the point"
    );
    assert!(
        craving(main, 3, true, |scenario| {
            scenario.add_basic_land(P0, ManaColor::Red);
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    "Shock",
                    true,
                    "Shock deals 2 damage to any target.",
                )
                .with_mana_cost(ManaCost::generic(1));
        }),
        "a second spell finishes the creature"
    );
}
