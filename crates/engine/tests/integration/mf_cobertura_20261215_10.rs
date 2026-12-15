//! Cartas da fila de cobertura do motor (rodada das 10h UTC de 15/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::game_object::MergeKind;
use engine::game::merge::MergeSide;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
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

/// Casts `mutator` for its mutate cost onto `host`, puts it on top and resolves
/// everything (the "whenever this creature mutates" trigger included).
fn mutate_onto(runner: &mut GameRunner, mutator: ObjectId, host: ObjectId, mana: ManaType) {
    fund(runner, mana, 6);
    runner
        .cast(mutator)
        .alternative_cast(AlternativeCastDecision::Alternative)
        .target_object(host)
        .commit();
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::MutateMergeChoice { .. } => {
                runner
                    .act(GameAction::ChooseMutateMergeSide {
                        side: MergeSide::Top,
                    })
                    .expect("mutate on top");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    answer_prompts(runner);
}

// ---------------------------------------------------------------------------
// Mutar — "where X is the number of times this creature has mutated"
// (CR 702.140 + CR 730.2). Huntmaster Liger, Insatiable Hemophage, Auspicious
// Starrix e Archipelagore.
// ---------------------------------------------------------------------------

const LIGER: &str = "Mutate {2}{W} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, other creatures you control get +X/+X until end of turn, where X is the number of times this creature has mutated.";
const HEMOPHAGE: &str = "Mutate {2}{B} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nDeathtouch\nWhenever this creature mutates, each opponent loses X life and you gain X life, where X is the number of times this creature has mutated.";
const STARRIX: &str = "Mutate {5}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, exile cards from the top of your library until you exile X permanent cards, where X is the number of times this creature has mutated. Put those permanent cards onto the battlefield.";
const ARCHIPELAGORE: &str = "Mutate {5}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, tap up to X target creatures, where X is the number of times this creature has mutated. Those creatures don't untap during their controller's next untap step.";

#[test]
fn mutate_count_cards_have_no_coverage_gaps() {
    for (name, oracle, sub) in [
        ("Huntmaster Liger", LIGER, "Cat"),
        ("Insatiable Hemophage", HEMOPHAGE, "Nightmare"),
        ("Auspicious Starrix", STARRIX, "Elemental"),
        ("Archipelagore", ARCHIPELAGORE, "Leviathan"),
    ] {
        let gaps = gaps_with_subtypes(name, &["Mutate"], &["Creature"], &[sub], oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

fn liger_board() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario
        .add_creature(P0, "Host Beast", 2, 2)
        .with_subtypes(vec!["Beast"])
        .id();
    let other = scenario
        .add_creature(P0, "Other Beast", 1, 1)
        .with_subtypes(vec!["Beast"])
        .id();
    let liger = scenario
        .add_creature_to_hand_from_oracle(P0, "Huntmaster Liger", 3, 4, LIGER)
        .from_oracle_text_with_keywords(&["Mutate"], LIGER)
        .with_subtypes(vec!["Cat"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 3,
        })
        .id();
    let hemo = scenario
        .add_creature_to_hand_from_oracle(P0, "Insatiable Hemophage", 3, 3, HEMOPHAGE)
        .from_oracle_text_with_keywords(&["Mutate"], HEMOPHAGE)
        .with_subtypes(vec!["Nightmare"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 3,
        })
        .id();
    (scenario.build(), host, other, liger, hemo)
}

/// Primeira mutação: X = 1, a outra criatura ganha +1/+1.
#[test]
fn huntmaster_liger_first_mutation_gives_plus_one() {
    let (mut runner, host, other, liger, _) = liger_board();
    mutate_onto(&mut runner, liger, host, ManaType::White);
    let pile = &runner.state().objects[&host];
    assert_eq!(pile.merge_kind, Some(MergeKind::Mutate), "reach guard");
    assert_eq!(pile.merged_components.len(), 2, "reach guard: two cards");
    assert_eq!(power_of(&runner, other), 2, "1/1 + X(1) = 2");
}

/// Segunda mutação sobre a mesma pilha: X = 2 no gatilho dela (o Hemophage
/// conta as duas), e o Liger por baixo dispara de novo com X = 2.
#[test]
fn second_mutation_counts_two() {
    let (mut runner, host, other, liger, hemo) = liger_board();
    mutate_onto(&mut runner, liger, host, ManaType::White);
    assert_eq!(power_of(&runner, other), 2, "reach guard: first mutation");
    let life_before = runner.state().players[1].life;
    mutate_onto(&mut runner, hemo, host, ManaType::Black);
    assert_eq!(
        runner.state().objects[&host].merged_components.len(),
        3,
        "reach guard: three cards"
    );
    assert_eq!(
        runner.state().players[1].life,
        life_before - 2,
        "Hemophage: the pile has mutated twice"
    );
    assert_eq!(power_of(&runner, other), 4, "1/1 + 1 (first) + 2 (second)");
}

/// Controle: o Liger conjurado normalmente não muta e não dá bônus a ninguém.
#[test]
fn huntmaster_liger_cast_normally_does_not_trigger() {
    let (mut runner, _host, other, liger, _) = liger_board();
    fund(&mut runner, ManaType::White, 4);
    runner
        .cast(liger)
        .alternative_cast(AlternativeCastDecision::Normal)
        .resolve();
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, liger), Zone::Battlefield);
    assert_eq!(power_of(&runner, other), 1, "no mutation, no bonus");
}
