//! Relato da mesa, rodada de 25/12/2026 19h UTC.
//!
//! Biomantic Mastery: "Draw a card for each creature target player controls, then draw a card for
//! each creature another target player controls." Only one of the two players was counted, and
//! each "target" asked for two players (Theft of Dreams and Tamiyo asked twice as well).

use engine::game::perf_counters::take_cost_snapshot;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const BIOMANTIC_MASTERY: &str =
    "Draw a card for each creature target player controls, then draw a \
card for each creature another target player controls.";
const P2: PlayerId = PlayerId(2);

/// Cards P0 draws casting the spell at `targets`; `creatures[i]` creatures for player `i`.
fn drawn(creatures: &[usize], targets: &[PlayerId]) -> Option<usize> {
    let mut scenario = if creatures.len() > 2 {
        GameScenario::new_n_player(creatures.len() as u8, 7)
    } else {
        GameScenario::new()
    };
    scenario.at_phase(Phase::PreCombatMain);
    for (seat, count) in creatures.iter().enumerate() {
        for _ in 0..*count {
            scenario.add_creature(PlayerId(seat as u8), "Bear", 2, 2);
        }
    }
    scenario.with_library_top(P0, &["Island"; 20]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Biomantic Mastery", false, BIOMANTIC_MASTERY)
        .id();
    let mut runner = scenario.build();
    let library = runner.state().players[0].library.len();
    runner
        .cast(spell)
        .target_players(targets)
        .try_resolve()
        .ok()?;
    Some(library - runner.state().players[0].library.len())
}

#[test]
fn both_target_players_are_counted_in_either_order() {
    assert_eq!(drawn(&[3, 2], &[P1, P0]), Some(5));
    assert_eq!(drawn(&[3, 2], &[P0, P1]), Some(5));
}

#[test]
fn a_player_who_is_not_a_target_is_not_counted() {
    assert_eq!(drawn(&[3, 1, 2], &[P1, P2]), Some(3));
    assert_eq!(drawn(&[3, 1, 2], &[P2, P0]), Some(5));
}

/// CR 601.2c: "another target player" is a different player.
#[test]
fn the_same_player_is_not_a_legal_second_target() {
    assert_eq!(drawn(&[3, 2], &[P0, P0]), None);
}

/// CR 115.1: one "target" in the text is one target, so one question.
#[test]
fn each_target_phrase_asks_for_one_player() {
    let slots = |text: &str| {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Draw Spell", false, text)
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { target_slots, .. } => target_slots.len(),
            other => panic!("expected target selection, got {other:?}"),
        }
    };
    assert_eq!(slots(BIOMANTIC_MASTERY), 2);
    assert_eq!(
        slots("Draw a card for each tapped creature target opponent controls."),
        1
    );
    assert_eq!(
        slots("Draw a card for each tapped creature target player controls."),
        1
    );
}

/// Relato 96be54cf: with 60+ permanents each priority window took half a minute on a phone. The
/// auto-pass question simulated every mana source although an activated ability already answered it.
#[test]
fn a_meaningful_action_answers_auto_pass_without_simulating_the_mana_sources() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    for _ in 0..20 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    scenario.add_creature_from_oracle(
        P0,
        "Pinger",
        1,
        1,
        "{1}: Pinger deals 1 damage to any target.",
    );
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.active_player = P1;
    let actions = engine::ai_support::legal_actions(state);
    assert!(actions
        .iter()
        .any(|action| matches!(action, GameAction::ActivateAbility { .. })));
    let copies = take_cost_snapshot().state_copies;
    assert!(!engine::ai_support::auto_pass_recommended(state, &actions));
    let copies = take_cost_snapshot().state_copies - copies;
    assert!(copies < 5, "{copies} copies of the game for one answer");
}
