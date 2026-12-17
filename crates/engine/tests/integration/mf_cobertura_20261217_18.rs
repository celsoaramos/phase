//! Cartas da fila de cobertura do motor (rodada N, 17/12/2026, sessão
//! manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..24 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // "Up to N" card choices: take as many as allowed.
        let widest = actions
            .iter()
            .filter_map(|a| match a {
                GameAction::SelectCards { cards } => Some((cards.len(), a.clone())),
                _ => None,
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, a)| a);
        let Some(action) = widest.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn hand_size(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
}

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}


fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}






// ---------------------------------------------------------------------------
// Syrix, Carrier of the Flame — "At the beginning of each end step, if a
// creature card left your graveyard this turn, target Phoenix you control deals
// damage equal to its power to any target." (CR 603.4 + CR 404.1)
// ---------------------------------------------------------------------------

const SYRIX: &str = "Flying, haste\nAt the beginning of each end step, if a creature card left your graveyard this turn, target Phoenix you control deals damage equal to its power to any target.\nWhenever another Phoenix you control dies, you may cast this card from your graveyard.";

const RAISE: &str = "Return target creature card from your graveyard to your hand.";

#[test]
fn syrix_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Syrix, Carrier of the Flame",
        &["Flying", "Haste"],
        &["Creature"],
        &["Phoenix"],
        SYRIX,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Syrix in play; when `raise` is set, a creature card is returned from the
/// graveyard to hand first. Returns (P1 life, whether the end-step trigger fired).
fn syrix_end_step(raise: bool) -> (i32, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Syrix, Carrier of the Flame", 3, 3, SYRIX)
        .with_subtypes(vec!["Phoenix"]);
    let dead = scenario.add_creature_to_graveyard(P0, "Dead Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Raise the Bear", false, RAISE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if raise {
        runner.cast(spell).target_object(dead).resolve();
        assert_eq!(
            runner.state().objects[&dead].zone,
            Zone::Hand,
            "reach guard: the creature card left the graveyard"
        );
    }
    runner.advance_to_end_step();
    let mut saw_trigger = false;
    for _ in 0..30 {
        saw_trigger |= !runner.state().stack.is_empty();
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains("PlayerId(1)"))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    assert_eq!(runner.state().phase, Phase::End, "reach guard: still in the end step");
    (runner.state().players[1].life, saw_trigger)
}

/// CR 603.4: a creature card left the graveyard — Syrix deals 3 to the opponent.
#[test]
fn syrix_deals_damage_after_a_creature_card_left_the_graveyard() {
    assert_eq!(syrix_end_step(true), (17, true));
}

/// Control: nothing left the graveyard — the trigger does not fire.
#[test]
fn syrix_stays_quiet_when_no_creature_card_left_the_graveyard() {
    assert_eq!(syrix_end_step(false), (20, false));
}
