//! Cartas da fila de cobertura do motor (rodada K, 17/12/2026, sessão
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

const MOUNT_VELUS_MANTICORE: &str = "At the beginning of combat on your turn, you may discard a card. When you do, this creature deals X damage to any target, where X is the number of card types the discarded card has.";

#[test]
fn mount_velus_manticore_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Mount Velus Manticore",
            &[],
            &["Creature"],
            &["Manticore"],
            MOUNT_VELUS_MANTICORE
        ),
        Vec::<String>::new()
    );
}

/// The damage the opponent takes at the beginning of combat. `discard`:
/// `None` declines; `Some(true)` discards an artifact creature card,
/// `Some(false)` an instant card.
fn manticore_damage(discard: Option<bool>) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Mount Velus Manticore", 5, 4, MOUNT_VELUS_MANTICORE);
    match discard {
        Some(true) => {
            scenario
                .add_creature_to_hand_from_oracle(P0, "Clockwork Beast", 2, 2, "")
                .as_artifact_creature();
        }
        _ => {
            scenario.add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.");
        }
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    for _ in 0..16 {
        let waiting = runner.state().waiting_for.clone();
        if let WaitingFor::Priority { .. } = waiting {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| {
                matches!(a, GameAction::DecideOptionalEffect { accept } if *accept == discard.is_some())
            })
            .or_else(|| actions.iter().find(|a| format!("{a:?}").contains("Player(PlayerId(1))")))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal answer");
        runner.act(action).expect("answer the prompt");
    }
    20 - runner.state().players[1].life
}

/// CR 205.2a: X is the number of card types of the discarded card.
#[test]
fn mount_velus_manticore_deals_damage_equal_to_the_discarded_cards_types() {
    assert_eq!(manticore_damage(Some(true)), 2, "artifact creature = 2 types");
    assert_eq!(manticore_damage(Some(false)), 1, "instant = 1 type");
}

#[test]
fn without_discarding_the_manticore_deals_no_damage() {
    assert_eq!(manticore_damage(None), 0);
}
