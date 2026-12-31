//! MagicFinder flags of 30/12/2026 (second batch), robot = seat 1, from the recorded positions.
//!
//! - 75ca71b5: Minimus Containment on its own Basalt Monolith, with Sol Ring across the table.
//! - 4e91bef0, accb88f0: Myrel cast into Nether Void, and the {3} left unpaid.
//! - 1532706f: Flare of Fortitude, paid with Aragorn, in the opponent's draw step.
//! - b9fd1dbc: Call for Aid in a duel ("You can't attack that player this turn").

use engine::game::engine::apply_as_current;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::io::Read;

const PLAYER: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);

fn restore(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

macro_rules! position {
    ($name:literal) => {
        restore(include_bytes!(concat!(
            "fixtures/scenarios/mf-flag-",
            $name,
            ".json.gz"
        )))
    };
}

fn scored(state: &GameState) -> Vec<(GameAction, f64)> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .collect()
}

fn cast_of(state: &GameState, name: &str) -> Option<GameAction> {
    scored(state)
        .into_iter()
        .map(|(action, _)| action)
        .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if state.objects[object_id].name == name))
}

fn named(state: &GameState, name: &str) -> ObjectId {
    state
        .objects
        .values()
        .find(|o| o.name == name)
        .unwrap_or_else(|| panic!("{name} is in the position"))
        .id
}

#[test]
fn minimus_containment_takes_the_opponents_rock() {
    let mut state = position!("75ca71b5-minimus-containment");
    let cast = cast_of(&state, "Minimus Containment").expect("Sol Ring is a fine target");
    apply_as_current(&mut state, cast).expect("legal");
    let mut targets: Vec<(String, f64)> = scored(&state)
        .into_iter()
        .filter_map(|(action, score)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some((state.objects[&id].name.clone(), score)),
            _ => None,
        })
        .collect();
    targets.sort_by(|a, b| b.1.total_cmp(&a.1));
    assert_eq!(targets[0].0, "Sol Ring", "{targets:?}");
}

/// With nothing of the opponent's to enchant, it stays in hand.
#[test]
fn minimus_containment_waits_without_an_opposing_target() {
    let mut state = position!("75ca71b5-minimus-containment");
    // The robot's own deck has another Sol Ring.
    let ring = *state
        .battlefield
        .iter()
        .find(|id| state.objects[*id].name == "Sol Ring")
        .expect("Sol Ring is on the battlefield");
    state.battlefield.retain(|id| *id != ring);
    let object = state.objects.get_mut(&ring).unwrap();
    object.zone = Zone::Graveyard;
    state.players[PLAYER.0 as usize].graveyard.push_back(ring);
    assert!(cast_of(&state, "Minimus Containment").is_none());
}

/// Myrel costs {2} more as a recast commander: with Nether Void's {3} the robot is short.
#[test]
fn myrel_waits_for_nether_voids_payment() {
    for state in [
        position!("4e91bef0-nether-void-t9"),
        position!("accb88f0-nether-void-t13"),
    ] {
        assert!(cast_of(&state, "Myrel, Shield of Argive").is_none());
    }
}

#[test]
fn with_the_mana_myrel_is_cast_and_paid_for() {
    let mut state = position!("4e91bef0-nether-void-t9");
    for _ in 0..4 {
        let _ = state.add_mana_to_pool(
            ROBOT,
            ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]),
        );
    }
    let cast = cast_of(&state, "Myrel, Shield of Argive").expect("affordable with the tax");
    apply_as_current(&mut state, cast).expect("legal");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut asked = false;
    for _ in 0..30 {
        if state.stack.is_empty() {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            waiting => {
                asked |= matches!(waiting, WaitingFor::UnlessPayment { .. });
                choose_action(&state, ROBOT, &config, &mut SmallRng::seed_from_u64(1))
                    .expect("an answer")
            }
        };
        apply_as_current(&mut state, action).expect("legal");
    }
    assert!(asked, "Nether Void asks for its payment");
    let myrel = named(&state, "Myrel, Shield of Argive");
    assert_eq!(state.objects[&myrel].zone, Zone::Battlefield);
}

#[test]
fn flare_of_fortitude_does_not_eat_the_commander_for_nothing() {
    let state = position!("1532706f-flare-of-fortitude");
    assert!(cast_of(&state, "Flare of Fortitude").is_none());
}

#[test]
fn call_for_aid_is_not_cast_in_a_duel() {
    let mut state = position!("b9fd1dbc-call-for-aid");
    assert!(cast_of(&state, "Call for Aid").is_none());
    // An opposing planeswalker can still be attacked by the borrowed creatures.
    let shrine = named(&state, "Historian's Boon");
    let object = state.objects.get_mut(&shrine).unwrap();
    object.card_types.core_types.push(CoreType::Planeswalker);
    object.base_card_types = object.card_types.clone();
    object.loyalty = Some(4);
    assert!(cast_of(&state, "Call for Aid").is_some());
}
