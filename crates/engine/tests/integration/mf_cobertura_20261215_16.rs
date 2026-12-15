//! Cartas da fila de cobertura do motor (rodada das 16h UTC de 15/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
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

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn fund(runner: &mut GameRunner, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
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

// ---------------------------------------------------------------------------
// Karfell Harbinger — "{T}: Add {U}. Spend this mana only to foretell a card
// from your hand or cast an instant or sorcery spell." (CR 106.6 + CR 116.2h)
// ---------------------------------------------------------------------------

const KARFELL_HARBINGER: &str = "{T}: Add {U}. Spend this mana only to foretell a card from your hand or cast an instant or sorcery spell.";
const CREATURE_ONLY_MANA: &str = "{T}: Add {U}. Spend this mana only to cast creature spells.";

#[test]
fn karfell_harbinger_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Karfell Harbinger",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
        KARFELL_HARBINGER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 só tem duas criaturas que geram {U} com o texto dado. Devolve
/// (o foretell está disponível, a mágica instantânea {U}{U} sai, a criatura
/// {U}{U} sai) — cada uma testada numa mesa nova.
fn spend_with(mana_text: &str) -> (bool, bool, bool) {
    let uu = ManaCost::Cost {
        shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
        generic: 0,
    };
    let build = |what: u8| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for name in ["Mana Wizard A", "Mana Wizard B"] {
            scenario.add_creature_from_oracle(P0, name, 1, 1, mana_text);
        }
        let card = match what {
            0 => scenario
                .add_spell_to_hand(P0, "Foretold Lesson", false)
                .with_mana_cost(ManaCost::generic(7))
                .with_keyword(Keyword::Foretell(ManaCost::generic(1)))
                .id(),
            1 => scenario
                .add_spell_to_hand_from_oracle(P0, "Quick Insight", true, "You gain 1 life.")
                .with_mana_cost(uu.clone())
                .id(),
            _ => scenario
                .add_creature_to_hand_from_oracle(P0, "Blue Bear", 2, 2, "")
                .with_mana_cost(uu.clone())
                .id(),
        };
        (scenario.build(), card)
    };
    let (runner, card) = build(0);
    let foretell = engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::Foretell { object_id, .. } if *object_id == card));
    let (mut runner, card) = build(1);
    let instant = try_cast(&mut runner, card);
    let (mut runner, card) = build(2);
    let creature = try_cast(&mut runner, card);
    (foretell, instant, creature)
}

#[test]
fn karfell_harbinger_mana_pays_foretell_and_instants_but_not_creatures() {
    assert_eq!(spend_with(KARFELL_HARBINGER), (true, true, false));
}

#[test]
fn creature_only_mana_does_not_pay_foretell() {
    // Controle: a restrição de criatura não abre o foretell nem a instantânea.
    assert_eq!(spend_with(CREATURE_ONLY_MANA), (false, false, true));
}
