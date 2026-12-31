//! MagicFinder flags of 04/12 and 31/12/2026 (`tactical_gate/mf_flags_1205.rs`).
//!
//! - ab5bbb83: Lightning Greaves ("Equipped creature has haste and shroud.
//!   Equip {0}") already on a 3/3 Frog Lizard token was moved, on turn 22, to a
//!   vanilla 3/3 Ape token that had been on the battlefield for two turns.
//!   Robot = seat 1. The recorded position is the Equip's target choice. The
//!   build of the flag also had the dice branch (`card/dice-rolls-mf`); its
//!   `Choose { choice_type: DieResult }` (an Endeavor in a library, unrelated)
//!   was rewritten to `OddOrEven` so the position restores without it.
//! - bcf9b278 (and report caabb95c): with creatures that have abilities the
//!   robot moved Lightning Greaves back and forth without end.

use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const GREAVES: &str = "Equipped creature has haste and shroud.\nEquip {0}";

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn engine_actions(state: &GameState) -> Vec<GameAction> {
    engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect()
}

fn inflate(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn named(state: &GameState, name: &str) -> ObjectId {
    state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == name)
        .expect("on the battlefield")
}

fn chooses(actions: &[GameAction], id: ObjectId) -> bool {
    actions.iter().any(|a| {
        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(t)) } if *t == id)
    })
}

fn activates(actions: &[GameAction], source: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

#[test]
fn flag_ab5bbb83_greaves_does_not_move_to_the_vanilla_ape() {
    let state = inflate(
        &include_bytes!("fixtures/scenarios/mf-flag-ab5bbb83-lightning-greaves.json.gz")[..],
    );
    assert!(matches!(
        state.waiting_for,
        WaitingFor::TargetSelection { .. }
    ));
    let ape = named(&state, "Ape");
    let rakdos = named(&state, "Rakdos, Lord of Riots");
    let offered = engine_actions(&state);
    assert!(chooses(&offered, ape) && chooses(&offered, rakdos));
    let actions = scored(&state, ROBOT);
    assert!(!chooses(&actions, ape), "o Ape 3/3 vanilla não ganha nada");
    assert!(chooses(&actions, rakdos), "o Rakdos segue como alvo");
}

/// The robot (P0) in its precombat main phase with a keyword-only Equipment on
/// a 3/3 host and one more creature: `other` (power, toughness, oracle).
fn board(other: (i32, i32, &str), other_sick: bool) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Host", 3, 3).id();
    let other_id = scenario
        .add_creature_from_oracle(P0, "Other", other.0, other.1, other.2)
        .id();
    let greaves = scenario
        .add_creature_from_oracle(P0, "Lightning Greaves", 0, 0, GREAVES)
        .id();
    scenario.add_creature(P1, "Bear", 2, 2);
    let runner = scenario.build();
    let mut state = runner.state().clone();
    {
        let obj = state.objects.get_mut(&greaves).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.power = None;
        obj.toughness = None;
        obj.mana_cost = ManaCost::Cost {
            shards: vec![],
            generic: 2,
        };
        obj.attached_to = Some(AttachTarget::Object(host));
    }
    state
        .objects
        .get_mut(&host)
        .unwrap()
        .attachments
        .push(greaves);
    if other_sick {
        let turn = state.turn_number;
        let obj = state.objects.get_mut(&other_id).unwrap();
        obj.summoning_sick = true;
        obj.entered_battlefield_turn = Some(turn);
    }
    engine::game::layers::mark_layers_full(&mut state);
    engine::game::layers::flush_layers(&mut state);
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (state, greaves)
}

#[test]
fn robot_does_not_reequip_onto_a_dominated_creature() {
    let (state, greaves) = board((3, 3, ""), false);
    assert!(activates(&engine_actions(&state), greaves));
    assert!(!activates(&scored(&state, P0), greaves));
}

#[test]
fn reequip_stays_open_for_a_summoning_sick_creature() {
    let (state, greaves) = board((3, 3, ""), true);
    assert!(activates(&engine_actions(&state), greaves));
    assert!(
        !gate_rejects(&state, greaves),
        "ímpeto vale para quem acabou de entrar"
    );
}

#[test]
fn reequip_stays_open_for_a_creature_with_an_ability() {
    let (state, greaves) = board((2, 2, "Flying"), false);
    assert!(!gate_rejects(&state, greaves));
}

/// Whether the tactical gate removes the Equip activation from the candidates
/// (the candidates the engine offers minus the scored ones).
fn gate_rejects(state: &GameState, greaves: ObjectId) -> bool {
    activates(&engine_actions(state), greaves) && !activates(&scored(state, P0), greaves)
}

/// Every creature the robot (`player`) puts `equipment` on until it stops equipping, taking
/// the best-scored action each time and passing for the opponent.
fn hosts_visited(state: GameState, player: PlayerId, equipment: ObjectId) -> Vec<String> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut runner = engine::game::scenario::GameRunner::from_state(state);
    let mut hosts = Vec::new();
    for _ in 0..40 {
        let state = runner.state();
        let own_window = matches!(&state.waiting_for, WaitingFor::Priority { player: p } if *p == player)
            && state.stack.is_empty();
        let wanted = |a: &GameAction| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == equipment);
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if own_window => {
                match score_candidates(state, player, &config)
                    .into_iter()
                    .map(|(action, _)| action)
                    .find(wanted)
                {
                    Some(action) => action,
                    None => return hosts,
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                score_candidates(state, player, &config)
                    .into_iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .expect("the robot answers")
                    .0
            }
        };
        let equipped = own_window;
        runner.act(action).expect("the action is legal");
        if equipped {
            hosts.push(String::new());
        }
        if let Some(AttachTarget::Object(host)) = runner.state().objects[&equipment].attached_to {
            if let Some(last) = hosts.last_mut() {
                *last = runner.state().objects[&host].name.clone();
            }
        }
    }
    panic!("the robot never stops equipping: {hosts:?}");
}

#[test]
fn flag_bcf9b278_greaves_stop_walking_between_creatures_with_abilities() {
    let state = inflate(
        &include_bytes!("fixtures/scenarios/mf-flag-bcf9b278-lightning-greaves.json.gz")[..],
    );
    assert!(matches!(state.waiting_for, WaitingFor::Priority { .. }));
    let greaves = named(&state, "Lightning Greaves");
    assert!(activates(&engine_actions(&state), greaves));
    let hosts = hosts_visited(state, ROBOT, greaves);
    assert!(hosts.len() <= 1, "one move up at most: {hosts:?}");
}

/// Report caabb95c: two creatures with abilities, neither able to use the haste.
#[test]
fn greaves_stay_on_the_better_of_two_creatures_with_abilities() {
    let (state, greaves) = board((2, 1, "Flying"), false);
    let hosts = hosts_visited(state, P0, greaves);
    assert_eq!(hosts, ["Other"], "moves up once and stays there");
}

/// The haste goes to the creature that just entered, and does not come back.
#[test]
fn greaves_give_haste_once() {
    let (state, greaves) = board((3, 3, ""), true);
    let hosts = hosts_visited(state, P0, greaves);
    assert_eq!(hosts, ["Other"]);
}
