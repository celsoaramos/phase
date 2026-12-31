//! `tactical_gate/mf_flags_1229.rs` (MagicFinder flags 3d154ab2 and f56b7c0c, 28/12/2026):
//! a Fog in the robot's own upkeep, and Academic Dispute on the opponent's creature in the
//! opponent's own turn. Each marked position, plus the boards where the card has work to do.

use engine::game::combat::{AttackerInfo, CombatState};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::{choose_action, score_candidates};
use std::io::Read;

const HUMAN: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);
const RESPITE: ObjectId = ObjectId(163);
const MECHANAUT: ObjectId = ObjectId(95);
const DISPUTE: ObjectId = ObjectId(120);
const ASPIRANT: ObjectId = ObjectId(49);

fn position(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert_eq!(state.phase, Phase::Upkeep);
    assert_eq!(state.priority_player, ROBOT);
    state
}

fn respite() -> GameState {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-3d154ab2-blessed-respite.json.gz"
    ));
    assert_eq!(state.objects[&RESPITE].name, "Blessed Respite");
    assert_eq!(state.active_player, ROBOT);
    state
}

fn dispute() -> GameState {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-f56b7c0c-academic-dispute.json.gz"
    ));
    assert_eq!(state.objects[&DISPUTE].name, "Academic Dispute");
    assert_eq!(state.objects[&ASPIRANT].controller, HUMAN);
    assert_eq!(state.active_player, HUMAN);
    state
}

/// Whether the cast survives the gate, whatever its score.
fn considers_casting(state: &GameState, spell: ObjectId) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .any(|(action, score)| {
            score.is_finite()
                && matches!(action, GameAction::CastSpell { object_id, .. } if object_id == spell)
        })
}

fn passes(state: &GameState) -> bool {
    [AiDifficulty::Easy, AiDifficulty::VeryHard]
        .into_iter()
        .all(|difficulty| {
            let config = create_config(difficulty, Platform::Native);
            let mut rng = <rand::rngs::SmallRng as rand::SeedableRng>::seed_from_u64(7);
            choose_action(state, ROBOT, &config, &mut rng) == Some(GameAction::PassPriority)
        })
}

#[test]
fn flag_3d154ab2_no_fog_before_anybody_attacks() {
    let state = respite();
    assert!(!considers_casting(&state, RESPITE));
    assert!(passes(&state));
}

/// Reach guard: with an attacker declared the Fog is a real choice, and a graveyard worth
/// shuffling away keeps the other half of the card alive.
#[test]
fn a_fog_with_an_attacker_or_a_full_graveyard_is_still_considered() {
    let mut state = respite();
    state.active_player = HUMAN;
    state.phase = Phase::DeclareAttackers;
    state.combat = Some(CombatState {
        attackers: vec![AttackerInfo::attacking_player(MECHANAUT, ROBOT)],
        ..Default::default()
    });
    assert!(considers_casting(&state, RESPITE), "an attack to prevent");

    // In its own upkeep the robot now holds the spell for the main phase, graveyard or not;
    // the opponent's upkeep has no such later window.
    let mut state = respite();
    state.active_player = HUMAN;
    let human = &mut state.players[0];
    for _ in 0..6 {
        let card = human.library.pop_back().expect("a library card");
        human.graveyard.push_back(card);
        state.objects.get_mut(&card).expect("the card").zone = Zone::Graveyard;
    }
    assert!(considers_casting(&state, RESPITE), "a graveyard to undo");
}

#[test]
fn flag_f56b7c0c_an_attacker_is_not_told_to_block() {
    let state = dispute();
    assert!(!considers_casting(&state, DISPUTE));
    assert!(passes(&state));
}

/// Reach guard: on the opponent's turn, a creature of the robot's can take the reach.
#[test]
fn a_dispute_that_can_change_a_block_is_still_considered() {
    let mut state = dispute();
    state.phase = Phase::BeginCombat;
    assert!(!considers_casting(&state, DISPUTE), "still an attacker");
    let id = *state.players[1]
        .library
        .iter()
        .find(|id| {
            state.objects[*id]
                .card_types
                .core_types
                .contains(&CoreType::Creature)
        })
        .expect("a creature in the robot's library");
    state.players[1].library.retain(|card| *card != id);
    state.battlefield.push_back(id);
    state.objects.get_mut(&id).expect("the creature").zone = Zone::Battlefield;
    assert!(
        considers_casting(&state, DISPUTE),
        "a blocker to give reach"
    );
}
