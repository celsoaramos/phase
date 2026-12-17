//! Cartas da fila de cobertura do motor (rodada P, 17/12/2026, sessão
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
// Planar Nexus — "This land is every nonbasic land type." (CR 205.3i + CR 604.3)
// ---------------------------------------------------------------------------

const PLANAR_NEXUS: &str = "This land is every nonbasic land type. (Nonbasic land types include Cave, Desert, Gate, Lair, Locus, Mine, Power-Plant, Sphere, Tower, and Urza's.)\n{T}: Add {C}.\n{1}, {T}: Add one mana of any color.";

#[test]
fn planar_nexus_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Planar Nexus", &[], &["Land"], &[], PLANAR_NEXUS);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Hand size after "Draw a card for each <subtype> you control" with `land` on
/// the battlefield (minus the starting hand).
fn draws_for_each(land_text: Option<&str>, subtype: &str) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    match land_text {
        Some(text) => {
            scenario.add_land_from_oracle(P0, "Planar Nexus", text);
        }
        None => {
            scenario.add_land(P0, "Wastes");
        }
    }
    for i in 0..6 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let spell = scenario
        .add_spell_to_hand(P0, "Census", false)
        .from_oracle_text(&format!("Draw a card for each {subtype} you control."))
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let before = hand_size(&runner, P0);
    assert!(try_cast(&mut runner, spell), "cast");
    answer_prompts(&mut runner);
    hand_size(&runner, P0) + 1 - before
}

/// It is a Gate, a Desert, a Locus and an Urza's land — one card each.
#[test]
fn planar_nexus_counts_as_each_nonbasic_land_type() {
    for subtype in ["Gate", "Desert", "Locus", "Urza's", "Sphere"] {
        assert_eq!(draws_for_each(Some(PLANAR_NEXUS), subtype), 1, "{subtype}");
    }
}

/// Control: it is NOT a basic land type, and a plain land is no Gate.
#[test]
fn planar_nexus_is_not_a_basic_land_type() {
    assert_eq!(draws_for_each(Some(PLANAR_NEXUS), "Forest"), 0);
    assert_eq!(draws_for_each(None, "Gate"), 0);
}
