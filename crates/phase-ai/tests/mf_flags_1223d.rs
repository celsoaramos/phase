//! `tactical_gate/mf_flags_1223d.rs` (MagicFinder flag 3ec9b8c0, 30/10/2026). Goblin
//! Bombardment, attacking with Dalkovan Packbeasts: the robot sacrificed the Packbeasts
//! and kept three Mobilize Warriors that leave at the end step.

use engine::game::engine::apply;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const BOMBARDMENT: ObjectId = ObjectId(96);
const PACKBEASTS: ObjectId = ObjectId(120);
const ELEMENTAL: ObjectId = ObjectId(131);

/// The flagged position, at the sacrifice the Bombardment asks for.
fn at_the_payment() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-3ec9b8c0-packbeasts.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let mut state = load_saved_game_state(&raw).expect("position restores");
    for action in [
        GameAction::ActivateAbility {
            source_id: BOMBARDMENT,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
        GameAction::ChooseTarget {
            target: Some(TargetRef::Object(ELEMENTAL)),
        },
    ] {
        apply(&mut state, ROBOT, action).expect("legal step");
    }
    let WaitingFor::PayCost { choices, .. } = &state.waiting_for else {
        panic!("expected the sacrifice, got {:?}", state.waiting_for);
    };
    assert_eq!(choices.len(), 4, "the Packbeasts and three Warriors");
    state
}

fn may_sacrifice_packbeasts(state: &GameState) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let scored = score_candidates(state, ROBOT, &config);
    assert!(!scored.is_empty(), "the payment always has an answer");
    scored
        .iter()
        .any(|(action, _)| matches!(action, GameAction::SelectCards { cards } if cards.contains(&PACKBEASTS)))
}

#[test]
fn a_token_leaving_at_the_end_step_is_sacrificed_first() {
    assert!(!may_sacrifice_packbeasts(&at_the_payment()));
}

#[test]
fn tokens_that_stay_leave_the_choice_open() {
    let mut state = at_the_payment();
    state.delayed_triggers.clear();
    assert!(may_sacrifice_packbeasts(&state));
}

#[test]
fn an_attack_that_adds_up_to_lethal_leaves_the_choice_open() {
    let mut state = at_the_payment();
    state.players[0].life = 3;
    assert!(may_sacrifice_packbeasts(&state));
}
