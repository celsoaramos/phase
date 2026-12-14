//! Adapt on an already-adapted creature (`tactical_gate/mf_flags_1203.rs`,
//! MagicFinder flags a026d40a and 991b00fa): in the opponent's upkeep the robot
//! activated Evolution Witness ("{1}{G}: Adapt 2.") with two +1/+1 counters on it.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const WITNESS: &str = "{1}{G}: Adapt 2.\nWhenever one or more +1/+1 counters are put on this creature, return target permanent card from your graveyard to your hand.";

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn offers_activation(actions: &[GameAction], source: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

fn engine_offers(state: &GameState, source: ObjectId) -> bool {
    let actions: Vec<GameAction> = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect();
    offers_activation(&actions, source)
}

/// The robot (P0) with Evolution Witness and three Forests, in the opponent's
/// upkeep. `counters` +1/+1 counters already on the Witness.
fn board(counters: u32) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let witness = scenario
        .add_creature_from_oracle(P0, "Evolution Witness", 2, 1, WITNESS)
        .id();
    scenario.add_basic_land(P1, ManaColor::Green);
    let runner = scenario.build();
    let mut state = runner.state().clone();
    if counters > 0 {
        state
            .objects
            .get_mut(&witness)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, counters);
    }
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (state, witness)
}

#[test]
fn robot_does_not_adapt_an_adapted_creature() {
    let (state, witness) = board(2);
    assert!(engine_offers(&state, witness), "o motor oferece a ativação");
    assert!(
        !offers_activation(&scored(&state, P0), witness),
        "com marcador +1/+1, adaptar não põe nada"
    );
}

#[test]
fn robot_may_adapt_without_counters() {
    let (state, witness) = board(0);
    assert!(engine_offers(&state, witness));
    assert!(
        offers_activation(&scored(&state, P0), witness),
        "sem marcador, adaptar põe dois: o gate não recusa"
    );
}
