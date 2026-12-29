//! MagicFinder flag 261651cd (29/12/2026): the robot cast Super Intelligence ("At the
//! beginning of the upkeep of enchanted creature's controller, that player draws a card.")
//! on the opponent's commander, with Balmor and Enraged Flamecaster of its own to wear it.
//! `flag_gates::boon_aura_targets_foreign_creature` and `boon_aura_reaches_only_foreign`.

use engine::game::engine::apply_as_current_for_simulation;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::player::PlayerId;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const AURA: ObjectId = ObjectId(138);
const JENOVA: ObjectId = ObjectId(199);

fn position() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-261651cd-super-intelligence.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert_eq!(state.objects[&AURA].name, "Super Intelligence");
    assert_ne!(state.objects[&JENOVA].controller, ROBOT);
    state
}

#[test]
fn flag_261651cd_super_intelligence_goes_on_its_own_creature() {
    let mut state = position();
    apply_as_current_for_simulation(
        &mut state,
        GameAction::CastSpell {
            object_id: AURA,
            card_id: CardId(138),
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    )
    .expect("the cast is legal");
    let WaitingFor::TargetSelection { target_slots, .. } = &state.waiting_for else {
        panic!(
            "the Aura asks for its creature, got {:?}",
            state.waiting_for
        );
    };
    assert!(target_slots[0]
        .legal_targets
        .contains(&TargetRef::Object(JENOVA)));

    for difficulty in [AiDifficulty::Easy, AiDifficulty::VeryHard] {
        let config = create_config(difficulty, Platform::Native);
        let mut rng = <rand::rngs::SmallRng as rand::SeedableRng>::seed_from_u64(7);
        let Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(host)),
        }) = choose_action(&state, ROBOT, &config, &mut rng)
        else {
            panic!("the robot picks a creature");
        };
        assert_eq!(state.objects[&host].controller, ROBOT, "{difficulty:?}");
    }
}

/// With creatures of its own the cast stays on the table; without any, it would only feed
/// the opponent.
#[test]
fn the_cast_needs_a_creature_of_its_own() {
    let considers = |state: &GameState| {
        let config = create_config(AiDifficulty::VeryHard, Platform::Native);
        score_candidates(state, ROBOT, &config)
            .into_iter()
            .any(|(action, score)| {
                score.is_finite()
                    && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == AURA)
            })
    };
    let mut state = position();
    assert!(considers(&state));
    for id in [ObjectId(152), ObjectId(160)] {
        assert_eq!(state.objects[&id].controller, ROBOT);
        let object = state.objects.get_mut(&id).expect("a creature");
        object.controller = PlayerId(0);
        object.base_controller = Some(PlayerId(0));
    }
    assert!(!considers(&state));
}
