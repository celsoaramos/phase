//! MagicFinder, 31/12/2026, robot = seat 1, from the position recorded with flag 6b9817c6
//! (the same game as report 4dfce8f3).

use engine::game::engine::apply_as_current;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const INTERVENTION: ObjectId = ObjectId(198);
const ARIXMETHES: ObjectId = ObjectId(200);

/// The opponent's lone 4/4 attacks; the robot controls lands only, Arixmethes among them
/// with its five slumber counters.
fn position() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        include_bytes!("fixtures/scenarios/mf-flag-6b9817c6-heroic-arixmethes.json.gz").as_slice(),
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn scored(state: &GameState, difficulty: AiDifficulty) -> Vec<(GameAction, f64)> {
    score_candidates(state, ROBOT, &create_config(difficulty, Platform::Native))
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .collect()
}

fn is_intervention(action: &GameAction) -> bool {
    matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == INTERVENTION)
}

fn casts_intervention(state: &GameState) -> bool {
    scored(state, AiDifficulty::VeryHard)
        .iter()
        .any(|(action, _)| is_intervention(action))
}

fn slumber(state: &GameState) -> u32 {
    state.objects[&ARIXMETHES]
        .counters
        .get(&CounterType::Generic("slumber".into()))
        .copied()
        .unwrap_or(0)
}

/// The robot's spell is cast and Arixmethes's trigger asks about the counter.
fn asked_about_the_counter() -> GameState {
    let mut state = position();
    let cast = engine::ai_support::legal_actions(&state)
        .into_iter()
        .find(is_intervention)
        .expect("Heroic Intervention is castable");
    apply_as_current(&mut state, cast).expect("cast");
    for _ in 0..12 {
        if matches!(state.waiting_for, WaitingFor::OptionalEffectChoice { player, .. } if player == ROBOT)
        {
            return state;
        }
        apply_as_current(&mut state, GameAction::PassPriority).expect("pass");
    }
    panic!("the trigger never asked: {:?}", state.waiting_for);
}

/// 6b9817c6: "Permanents you control gain hexproof and indestructible" with no creature that
/// combat could damage.
#[test]
fn protection_in_combat_needs_a_creature() {
    let mut state = position();
    assert!(!casts_intervention(&state));
    let last = state.objects.get_mut(&ARIXMETHES).unwrap();
    last.counters
        .insert(CounterType::Generic("slumber".into()), 1);
    assert!(
        casts_intervention(&state),
        "reach: any spell that takes the last counter wakes the 12/12"
    );
    let body = state.objects.get_mut(&ARIXMETHES).unwrap();
    body.counters.clear();
    body.card_types.core_types = vec![CoreType::Creature];
    assert!(casts_intervention(&state), "reach: a creature may block");
}

/// 4dfce8f3: "you may remove a slumber counter" is what wakes the 12/12.
#[test]
fn the_robot_wakes_arixmethes() {
    for difficulty in [
        AiDifficulty::Easy,
        AiDifficulty::Medium,
        AiDifficulty::VeryHard,
    ] {
        let mut state = asked_about_the_counter();
        assert_eq!(slumber(&state), 5);
        let options = scored(&state, difficulty);
        let score = |accept: bool| {
            let answer = GameAction::DecideOptionalEffect { accept };
            options
                .iter()
                .find(|(action, _)| *action == answer)
                .map_or(f64::NEG_INFINITY, |(_, score)| *score)
        };
        // A tie is a refusal: the robot keeps the first of two equal answers.
        assert!(score(true) > score(false), "{difficulty:?}: {options:?}");
        apply_as_current(
            &mut state,
            GameAction::DecideOptionalEffect { accept: true },
        )
        .expect("legal");
        assert_eq!(slumber(&state), 4);
    }
}
