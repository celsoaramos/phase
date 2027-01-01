//! MagicFinder flag of 31/12/2026: the attack that kills its own controller.
//!
//! - 179c05d9: at 21 life the robot (seat 1) swung with 23 creatures into a
//!   Revenge of Ravens its opponent controlled, doubled by Isshin, Two Heavens
//!   as One. Forty-six life lost to triggers before blocks. The combat replay
//!   gave up on the 60-trigger stack and left the heuristic's attack standing.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use rand::rngs::SmallRng;
use rand::SeedableRng;
use std::io::Read;

/// Revenge of Ravens {3}{B} — verbatim Oracle text.
const REVENGE: &str = "Whenever a creature attacks you or a planeswalker you control, that creature's controller loses 1 life and you gain 1 life.";

fn choose(state: &GameState, player: PlayerId) -> GameAction {
    let config = create_config(AiDifficulty::VeryHard, Platform::Wasm).into_measurement(7);
    choose_action(state, player, &config, &mut SmallRng::seed_from_u64(7)).expect("AI should act")
}

fn attackers(action: &GameAction) -> usize {
    match action {
        GameAction::DeclareAttackers { attacks, .. } => attacks.len(),
        other => panic!("expected DeclareAttackers, got {other:?}"),
    }
}

/// `tokens` 2/2s for the robot at `life`, an empty board for the opponent.
fn board(tokens: usize, life: i32, ravens: usize) -> GameRunner {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_life(P0, life);
    s.with_life(P1, 60);
    for _ in 0..tokens {
        s.add_creature(P0, "Soldier", 2, 2);
    }
    for _ in 0..ravens {
        s.add_enchantment_from_oracle(P1, "Revenge of Ravens", REVENGE);
    }
    let mut r = s.build();
    r.advance_to_combat();
    assert!(
        matches!(r.state().waiting_for, WaitingFor::DeclareAttackers { player, .. } if player == P0)
    );
    r
}

/// Life left once the declaration's triggers have resolved.
fn life_after_declaring(r: &mut GameRunner, action: GameAction) -> i32 {
    r.act(action).expect("attack is legal");
    for _ in 0..200 {
        match &r.state().waiting_for {
            WaitingFor::Priority { .. } if !r.state().stack.is_empty() => {
                r.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::OrderTriggers { triggers, .. } => {
                let order = (0..triggers.len()).collect();
                r.act(GameAction::OrderTriggers { order }).expect("order");
            }
            _ => break,
        }
    }
    r.state().players[P0.0 as usize].life
}

#[test]
fn never_declares_more_attackers_than_its_life_pays_for() {
    let mut r = board(24, 21, 2);
    let action = choose(r.state(), P0);
    assert!(
        life_after_declaring(&mut r, action.clone()) > 0,
        "attacked with {} creatures and died to the triggers",
        attackers(&action)
    );
}

#[test]
fn same_board_without_the_enchantment_still_swings_wide() {
    let r = board(24, 21, 0);
    assert!(attackers(&choose(r.state(), P0)) >= 12);
}

#[test]
fn flag_179c05d9_survives_its_own_attack() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-179c05d9-revenge.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let mut state = load_saved_game_state(&raw).expect("position restores");
    for _ in 0..8 {
        if matches!(state.waiting_for, WaitingFor::DeclareAttackers { .. }) {
            break;
        }
        engine::game::engine::apply_as_current(&mut state, GameAction::PassPriority).expect("pass");
    }
    let action = choose(&state, P1);
    engine::game::engine::apply_as_current(&mut state, action.clone()).expect("attack is legal");
    // Isshin doubles each trigger: 21 life pays for at most ten attackers.
    assert!(attackers(&action) <= 10, "{} attackers", attackers(&action));
}
