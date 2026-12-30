//! `tactical_gate/mf_flags_1223.rs` (MagicFinder flags of 22/12/2026).
//! 3ae630d7: Wizard's Staff activated a fourth time while already on Vivi Ornitier, the
//! robot's only Wizard. 806d90ce: Serra's Emissary naming Artifact against a creature.

use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const PLAIN: &str = "Equipped creature gets +1/+1.\nEquip {1}";
const CLAMP: &str = "Equipped creature gets +1/-1.\nEquip {1}";

fn inflate(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn offered(state: &GameState) -> Vec<GameAction> {
    engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect()
}

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn activates(actions: &[GameAction], source: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

fn names(actions: &[GameAction]) -> Vec<&str> {
    actions
        .iter()
        .filter_map(|a| match a {
            GameAction::ChooseOption { choice } => Some(choice.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn flag_3ae630d7_wizards_staff_stays_on_vivi() {
    let state = inflate(include_bytes!(
        "fixtures/scenarios/mf-flag-3ae630d7-wizards-staff.json.gz"
    ));
    let staff = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == "Wizard's Staff")
        .expect("Wizard's Staff in play");
    assert!(activates(&offered(&state), staff), "the engine offers it");
    assert!(!activates(&scored(&state, ROBOT), staff));
}

#[test]
fn flag_806d90ce_serras_emissary_names_creature() {
    let state = inflate(include_bytes!(
        "fixtures/scenarios/mf-flag-806d90ce-serras-emissary.json.gz"
    ));
    assert!(names(&offered(&state)).contains(&"Artifact"));
    assert_eq!(names(&scored(&state, ROBOT)), ["Creature"]);
}

#[test]
fn emissary_choice_stays_open_without_an_opposing_creature() {
    let mut state = inflate(include_bytes!(
        "fixtures/scenarios/mf-flag-806d90ce-serras-emissary.json.gz"
    ));
    let creatures: Vec<_> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let object = &state.objects[id];
            object.controller != ROBOT && object.card_types.core_types.contains(&CoreType::Creature)
        })
        .collect();
    assert!(!creatures.is_empty());
    for id in creatures {
        state.battlefield.retain(|other| *other != id);
        state.objects.get_mut(&id).unwrap().zone = Zone::Exile;
        state.exile.push_back(id);
    }
    assert!(names(&scored(&state, ROBOT)).len() > 1);
}

/// The robot (P0) in its main phase with `oracle` attached to a creature of `host` size
/// and another creature of `other` size, and the mana to equip.
fn board(oracle: &str, host: (i32, i32), other: Option<(i32, i32)>) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::White);
    let host = scenario.add_creature(P0, "Host", host.0, host.1).id();
    if let Some((power, toughness)) = other {
        scenario.add_creature(P0, "Other", power, toughness);
    }
    let equipment = scenario
        .add_creature_from_oracle(P0, "Test Blade", 0, 0, oracle)
        .id();
    scenario.add_creature(P1, "Bear", 2, 2);
    let mut state = scenario.build().state().clone();
    let object = state.objects.get_mut(&equipment).unwrap();
    object.card_types.core_types = vec![CoreType::Artifact];
    object.card_types.subtypes = vec!["Equipment".to_string()];
    object.base_card_types = object.card_types.clone();
    object.power = None;
    object.toughness = None;
    object.base_power = None;
    object.base_toughness = None;
    object.mana_cost = ManaCost::generic(1);
    object.attached_to = Some(AttachTarget::Object(host));
    let host = state.objects.get_mut(&host).unwrap();
    host.attachments.push(equipment);
    engine::game::layers::mark_layers_full(&mut state);
    engine::game::layers::flush_layers(&mut state);
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (state, equipment)
}

/// The engine offers the Equip and the AI drops it.
fn rejected(state: &GameState, equipment: ObjectId) -> bool {
    assert!(activates(&offered(state), equipment), "precondition");
    !activates(&scored(state, P0), equipment)
}

#[test]
fn equipment_stays_on_the_bigger_creature() {
    let (state, blade) = board(PLAIN, (4, 4), Some((2, 2)));
    assert!(rejected(&state, blade));
}

#[test]
fn equipment_may_move_when_the_bonus_is_what_makes_the_host_bigger() {
    let (state, blade) = board(PLAIN, (2, 2), Some((3, 3)));
    assert!(!rejected(&state, blade), "3/3 is the better body");
    let (state, blade) = board(PLAIN, (3, 3), Some((3, 3)));
    assert!(
        !rejected(&state, blade),
        "equal bodies are left to the search"
    );
}

#[test]
fn skullclamp_shape_may_move_to_the_small_creature() {
    let (state, clamp) = board(CLAMP, (4, 4), Some((1, 1)));
    assert!(!rejected(&state, clamp));
}

#[test]
fn equipment_may_leave_a_tapped_host() {
    let (mut state, blade) = board(PLAIN, (4, 4), Some((2, 2)));
    let host = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == "Host")
        .unwrap();
    state.objects.get_mut(&host).unwrap().tapped = true;
    assert!(!rejected(&state, blade));
}
