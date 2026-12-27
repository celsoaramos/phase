//! `tactical_gate/mf_flags_1227c.rs` (MagicFinder flag 3d54d9de, 27/12/2026): Skullclamp
//! moved from one Goblin to the next for {1} each time, with nothing dying.

use engine::ai_support::legal_actions;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const CLAMP: &str =
    "Equipped creature gets +1/-1.\nWhenever equipped creature dies, draw two cards.\nEquip {1}";

/// Whether the robot still considers the Equip, which must be legal.
fn equips(state: &GameState, player: PlayerId, equipment: ObjectId) -> bool {
    let wanted = |action: &GameAction| matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == equipment);
    assert!(legal_actions(state).iter().any(wanted), "it is legal");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

/// The position was recorded at the host choice. Moria Marauder (double strike) is the one
/// creature that does more with the power than the Goblin token wearing the clamp.
#[test]
fn flag_3d54d9de_skullclamp_stops_walking_between_goblins() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-3d54d9de-skullclamp.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let mut state = load_saved_game_state(&raw).expect("position restores");
    assert!(matches!(
        state.waiting_for,
        WaitingFor::TargetSelection { .. }
    ));
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let hosts: Vec<_> = score_candidates(&state, P1, &config)
        .into_iter()
        .map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => state.objects[&id].name.clone(),
            other => panic!("not a host choice: {other:?}"),
        })
        .collect();
    assert_eq!(hosts, ["Moria Marauder"]);

    // Once it is there, no other creature is worth another {1}.
    let marauder = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == "Moria Marauder")
        .unwrap();
    let clamp = ObjectId(127);
    engine::game::effects::attach::attach_to(&mut state, clamp, marauder);
    engine::game::layers::mark_layers_full(&mut state);
    engine::game::layers::flush_layers(&mut state);
    state.waiting_for = WaitingFor::Priority { player: P1 };
    state.priority_player = P1;
    assert!(!equips(&state, P1, clamp));
}

/// P0 in its main phase with Skullclamp on a printed `host` and one more creature, `other`.
fn board(host: (i32, i32), other: (i32, i32), adjust: impl Fn(&mut GameState, ObjectId)) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::White);
    // Drawing two from an empty library loses the game.
    for _ in 0..10 {
        scenario.add_card_to_library_top(P0, "Library card");
    }
    let host = scenario.add_creature(P0, "Host", host.0, host.1).id();
    scenario.add_creature(P0, "Other", other.0, other.1);
    let clamp = scenario
        .add_creature_from_oracle(P0, "Skullclamp", 0, 0, CLAMP)
        .id();
    scenario.add_creature(P1, "Bear", 2, 2);
    let mut state = scenario.build().state().clone();
    let object = state.objects.get_mut(&clamp).unwrap();
    object.card_types.core_types = vec![CoreType::Artifact];
    object.card_types.subtypes = vec!["Equipment".to_string()];
    object.base_card_types = object.card_types.clone();
    object.power = None;
    object.toughness = None;
    object.base_power = None;
    object.base_toughness = None;
    object.mana_cost = ManaCost::generic(1);
    object.attached_to = Some(AttachTarget::Object(host));
    state
        .objects
        .get_mut(&host)
        .unwrap()
        .attachments
        .push(clamp);
    engine::game::layers::mark_layers_full(&mut state);
    engine::game::layers::flush_layers(&mut state);
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    adjust(&mut state, host);
    equips(&state, P0, clamp)
}

#[test]
fn skullclamp_does_not_move_to_a_body_that_only_does_the_same() {
    assert!(!board((2, 2), (2, 2), |_, _| {}), "equal bodies");
    assert!(!board((2, 2), (3, 3), |_, _| {}), "a bigger body to lose");
}

#[test]
fn skullclamp_moves_when_the_penalty_kills_or_the_body_is_smaller() {
    assert!(board((2, 2), (4, 1), |_, _| {}), "X/1 dies: two cards");
    assert!(board((4, 4), (2, 2), |_, _| {}), "a smaller body to lose");
}

#[test]
fn skullclamp_leaves_a_host_that_cannot_act() {
    assert!(board((2, 2), (3, 3), |state, host| {
        state.objects.get_mut(&host).unwrap().tapped = true;
    }));
}
