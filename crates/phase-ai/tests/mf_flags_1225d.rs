//! MagicFinder "jogada ruim do robô" 5120b91b, 25/12/2026
//! (`tactical_gate/mf_flags_1225d.rs`): Angelic Destiny cast with only the opponent's
//! creatures to enchant. In the recorded position the robot is seat 1.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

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

#[test]
fn flag_5120b91b_angelic_destiny_does_not_go_on_the_opponents_zombie() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-5120b91b-angelic-destiny.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(!casts_the_aura(&state, P1));
}

const DESTINY: &str = "Enchant creature\nEnchanted creature gets +4/+4, has flying and first strike, and is an Angel in addition to its other types.\nWhen enchanted creature dies, return this card to its owner's hand.";

/// The Aura in hand with four Plains against an opposing 2/2, plus what `more` adds.
fn aura_in_hand(text: &str, more: impl FnOnce(&mut GameScenario)) -> GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::White);
    }
    scenario
        .add_creature_to_hand(P0, "Test Aura", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant"], text)
        .with_mana_cost(ManaCost::generic(4));
    scenario.add_creature(P1, "Zombie", 2, 2);
    more(&mut scenario);
    scenario.build().state().clone()
}

#[test]
fn a_pure_buff_is_not_given_to_the_opponent() {
    assert!(!casts_the_aura(&aura_in_hand(DESTINY, |_| {}), P0));
}

#[test]
fn the_same_aura_is_cast_with_a_creature_of_its_own() {
    let state = aura_in_hand(DESTINY, |scenario| {
        scenario.add_creature(P0, "Knight", 2, 2);
    });
    assert!(casts_the_aura(&state, P0));
}

#[test]
fn an_aura_that_restrains_its_host_still_goes_on_the_opponent() {
    let state = aura_in_hand(
        "Enchant creature\nEnchanted creature gets +1/+1 and can't attack or block.",
        |_| {},
    );
    assert!(casts_the_aura(&state, P0));
}

#[test]
fn constellation_keeps_the_cast() {
    let with = |text: &'static str| {
        aura_in_hand(DESTINY, |scenario| {
            scenario.add_enchantment_from_oracle(P0, "Observer", text);
        })
    };
    let draws = with("Whenever an enchantment you control enters, draw a card.");
    assert!(casts_the_aura(&draws, P0));
    let angels_only = with("Whenever an Angel you control enters, you gain 1 life.");
    assert!(!casts_the_aura(&angels_only, P0));
}
