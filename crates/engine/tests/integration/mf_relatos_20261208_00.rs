//! Field reports of 2026-12-08 (MagicFinder table, solo vs. AI).
//!
//! - Fists of Flame on Speedball, New Warrior: four cards drawn that turn
//!   (the Fists draw included), but the creature did not get +4/+0.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

const FISTS: &str = "Draw a card. Until end of turn, target creature gains trample and gets +1/+0 for each card you've drawn this turn.";
const SPEEDBALL: &str = "Whenever a player casts a spell that targets Speedball, he gets +2/+2 until end of turn. You may choose new targets for that spell.";

fn settle(runner: &mut GameRunner) {
    for _ in 0..60 {
        let w = runner.state().waiting_for.clone();
        match w {
            WaitingFor::OrderTriggers { .. } => {
                engine::game::triggers::drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    return;
                }
            }
            other => {
                let legal = engine::ai_support::legal_actions(runner.state());
                eprintln!("waiting: {other:?}\nlegal: {legal:?}");
                let decline = legal
                    .iter()
                    .find(|a| format!("{a:?}").contains("false"))
                    .or_else(|| legal.first())
                    .cloned()
                    .expect("some legal action");
                runner.act(decline).expect("answer");
            }
        }
    }
    panic!("stack did not settle");
}

fn run(oracle: Option<&str>) -> (i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = match oracle {
        Some(text) => scenario
            .add_creature_from_oracle(P0, "Speedball, New Warrior", 1, 1, text)
            .id(),
        None => scenario.add_creature(P0, "Bear", 1, 1).id(),
    };
    scenario.add_creature(P1, "Their Bear", 2, 2);
    scenario.with_library_top(P0, &["A", "B", "C"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Fists of Flame", false, FISTS)
        .id();
    let mut runner = scenario.build();
    {
        let st = runner.state_mut();
        st.players
            .iter_mut()
            .find(|p| p.id == P0)
            .unwrap()
            .cards_drawn_this_turn = 3;
        let pool = &mut st
            .players
            .iter_mut()
            .find(|p| p.id == P0)
            .unwrap()
            .mana_pool;
        pool.add(ManaUnit::new(ManaType::Red, ObjectId(0), false, Vec::new()));
        pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            Vec::new(),
        ));
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![target],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    settle(&mut runner);
    let obj = &runner.state().objects[&target];
    (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0))
}

#[test]
fn fists_of_flame_counts_every_draw_this_turn() {
    // 3 earlier draws + the Fists draw = +4/+0.
    assert_eq!(run(None), (5, 1));
}

#[test]
fn fists_of_flame_on_speedball_counts_every_draw_this_turn() {
    // +2/+2 from Speedball's trigger, +4/+0 from Fists.
    assert_eq!(run(Some(SPEEDBALL)), (7, 3));
}
