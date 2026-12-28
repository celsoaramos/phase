//! MagicFinder flag of 29/11/2026.
//!
//! - 046ddbaf: Wildwood Scourge ({X}{G}, 0/0, "This creature enters with X
//!   +1/+1 counters on it.") cast on turn 1 with a single Forest: the only
//!   affordable X is 0, so it entered as a 0/0 and died (CR 704.5f). Robot =
//!   seat 1.
//! - e0ce9caf (04/12): Goldvein Hydra ({X}{G}, 0/0, vigilance, trample, haste;
//!   "When this creature dies, create … Treasure tokens equal to its power")
//!   cast on turn 1 with a single land. The combat keywords and the dies
//!   trigger (power 0 → no Treasure) made the gate fail open.

use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaPipId, ManaType, ManaUnit};
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiConfig, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);

fn load() -> GameState {
    inflate(&include_bytes!("fixtures/scenarios/mf-flag-046ddbaf-wildwood-scourge.json.gz")[..])
}

fn inflate(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

/// VeryHard without the whole-turn simulation. That layer runs against the clock and,
/// when it finishes, leaves only the line it chose: on a fast machine the scored list
/// stops saying which casts the gate let through.
fn gate_config() -> AiConfig {
    let mut config = create_config(AiDifficulty::VeryHard, Platform::Native);
    config.turn_simulation = false;
    config
}

fn casts(state: &GameState, action: &GameAction, name: &str) -> bool {
    match action {
        GameAction::CastSpell { object_id, .. } => {
            state.objects.get(object_id).is_some_and(|o| o.name == name)
        }
        _ => false,
    }
}

#[test]
fn flag_046ddbaf_x_zero_zero_toughness_creature_is_held() {
    let state = load();
    let offered = engine::ai_support::build_decision_context(&state)
        .candidates
        .iter()
        .any(|c| casts(&state, &c.action, "Wildwood Scourge"));
    assert!(offered, "o motor oferece conjurar a Wildwood Scourge");
    let config = gate_config();
    let scored: Vec<GameAction> = score_candidates(&state, ROBOT, &config)
        .into_iter()
        .map(|(a, _)| a)
        .collect();
    assert!(
        !scored.iter().any(|a| casts(&state, a, "Wildwood Scourge")),
        "com X = 0 ela entra 0/0 e morre: {scored:?}"
    );
}

#[test]
fn flag_046ddbaf_reach_guard_x_one_affordable_still_casts() {
    let mut state = load();
    // One floating colorless mana next to the Forest makes X = 1 affordable.
    state.players[ROBOT.0 as usize].mana_pool.add(ManaUnit {
        color: ManaType::Colorless,
        source_id: ObjectId(0),
        pip_id: ManaPipId(0),
        supertype: None,
        source_could_produce_two_or_more_colors: false,
        restrictions: Vec::new(),
        grants: Vec::new(),
        expiry: None,
    });
    let config = gate_config();
    let scored: Vec<GameAction> = score_candidates(&state, ROBOT, &config)
        .into_iter()
        .map(|(a, _)| a)
        .collect();
    assert!(
        scored.iter().any(|a| casts(&state, a, "Wildwood Scourge")),
        "com X = 1 ela entra 1/1 e o gate não segura: {scored:?}"
    );
}

#[test]
fn flag_e0ce9caf_goldvein_hydra_x_zero_is_held() {
    let state =
        inflate(&include_bytes!("fixtures/scenarios/mf-flag-e0ce9caf-goldvein-hydra.json.gz")[..]);
    let offered = engine::ai_support::build_decision_context(&state)
        .candidates
        .iter()
        .any(|c| casts(&state, &c.action, "Goldvein Hydra"));
    assert!(offered, "o motor oferece conjurar a Goldvein Hydra");
    let config = gate_config();
    let scored: Vec<GameAction> = score_candidates(&state, ROBOT, &config)
        .into_iter()
        .map(|(a, _)| a)
        .collect();
    assert!(
        !scored.iter().any(|a| casts(&state, a, "Goldvein Hydra")),
        "com X = 0 ela entra 0/0, morre e não cria Tesouro: {scored:?}"
    );
}

/// Flag 3981fd0f (28/12): Shivan Devastator ({X}{R}, 0/0) cast on turn 2 with a single
/// Mountain. The opponent's Temple of Enlightenment "enters tapped", a replacement that
/// only speaks of itself, made the gate fail open.
#[test]
fn flag_3981fd0f_shivan_devastator_x_zero_is_held() {
    let state = inflate(
        &include_bytes!("fixtures/scenarios/mf-flag-3981fd0f-shivan-devastator.json.gz")[..],
    );
    let offered = engine::ai_support::build_decision_context(&state)
        .candidates
        .iter()
        .any(|c| casts(&state, &c.action, "Shivan Devastator"));
    assert!(offered, "o motor oferece conjurar o Shivan Devastator");
    let considered = |state: &GameState| {
        let config = gate_config();
        score_candidates(state, ROBOT, &config)
            .into_iter()
            .any(|(action, _)| casts(state, &action, "Shivan Devastator"))
    };
    assert!(!considered(&state), "com X = 0 ele entra 0/0 e morre");

    // Reach guard: with X = 1 affordable the gate steps aside.
    let mut richer = state.clone();
    richer.players[ROBOT.0 as usize].mana_pool.add(ManaUnit {
        color: ManaType::Colorless,
        source_id: ObjectId(0),
        pip_id: ManaPipId(0),
        supertype: None,
        source_could_produce_two_or_more_colors: false,
        restrictions: Vec::new(),
        grants: Vec::new(),
        expiry: None,
    });
    assert!(considered(&richer), "com X = 1 ele entra 1/1");
}
