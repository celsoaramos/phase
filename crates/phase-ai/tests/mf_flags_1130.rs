//! Mass untap with nothing of the robot's to untap (`tactical_gate/mf_flags_1130.rs`,
//! MagicFinder flag 508dfe7c): in the opponent's upkeep, with only lands on its
//! side, the robot cast Dramatic Reversal.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const REVERSAL: &str = "Untap all nonland permanents you control.";

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn offers_cast(actions: &[GameAction], spell: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell))
}

fn engine_offers(state: &GameState, spell: ObjectId) -> bool {
    let actions: Vec<GameAction> = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect();
    offers_cast(&actions, spell)
}

/// The robot (P0) with two Islands and Dramatic Reversal in hand, in the
/// opponent's upkeep. `tapped_rock` adds a tapped mana rock of the robot's.
fn board(tapped_rock: bool) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    scenario.add_basic_land(P0, ManaColor::Blue);
    scenario.add_basic_land(P0, ManaColor::Blue);
    let rock = tapped_rock.then(|| {
        scenario
            .add_artifact_from_oracle(P0, "Mind Stone", "{T}: Add {C}.")
            .id()
    });
    scenario.add_basic_land(P1, ManaColor::Green);
    let reversal = scenario
        .add_spell_to_hand_from_oracle(P0, "Dramatic Reversal", true, REVERSAL)
        .id();
    let runner = scenario.build();
    let mut state = runner.state().clone();
    if let Some(rock) = rock {
        state.objects.get_mut(&rock).unwrap().tapped = true;
    }
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    let card = state.objects.get_mut(&reversal).unwrap();
    card.mana_cost = engine::types::mana::ManaCost::Cost {
        shards: vec![engine::types::mana::ManaCostShard::Blue],
        generic: 1,
    };
    (state, reversal)
}

#[test]
fn robot_does_not_cast_mass_untap_with_nothing_tapped() {
    let (state, reversal) = board(false);
    assert!(
        engine_offers(&state, reversal),
        "o motor oferece a conjuração"
    );
    assert!(
        !offers_cast(&scored(&state, P0), reversal),
        "sem permanente não-terreno do robô, desvirar todas não faz nada"
    );
}

#[test]
fn robot_may_cast_mass_untap_with_a_tapped_rock() {
    let (state, reversal) = board(true);
    assert!(engine_offers(&state, reversal));
    assert!(
        offers_cast(&scored(&state, P0), reversal),
        "a pedra de mana do robô está virada: o gate não recusa"
    );
}
