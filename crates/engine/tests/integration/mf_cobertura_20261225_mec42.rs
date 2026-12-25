//! Faixa C cobertura (mec42): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

/// Coverage gaps of the face assembled from the Oracle text.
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
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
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

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

// --- Thief of Blood ------------------------------------------------------------

const THIEF_OF_BLOOD: &str = "Flying\nAs this creature enters, remove all counters from all permanents. This creature enters with a +1/+1 counter on it for each counter removed this way.";

/// Three players; P1 has a creature with two +1/+1 counters and P2 an artifact
/// with three charge counters when `countered`. Returns the Thief's counters,
/// and the counters left on the other permanents.
fn thief_enters(countered: bool) -> (u32, u32) {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let thief = sc
        .add_creature_to_hand_from_oracle(P0, "Thief of Blood", 1, 1, THIEF_OF_BLOOD)
        .with_subtypes(vec!["Vampire"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 4,
        })
        .id();
    let bear = sc.add_creature(P1, "Countered Bear", 2, 2).id();
    let relic = sc.add_artifact_from_oracle(p2, "Charged Relic", "").id();
    if countered {
        sc.with_counter(bear, CounterType::Plus1Plus1, 2);
        sc.with_counter(relic, CounterType::Generic("charge".to_string()), 3);
    }
    let mut runner = sc.build();
    runner.cast(thief).resolve();
    let left: u32 = [bear, relic]
        .iter()
        .map(|id| runner.state().objects[id].counters.values().sum::<u32>())
        .sum();
    (plus_counters(&runner, thief), left)
}

/// CR 614.1c + CR 122.1: the Thief takes every counter on every permanent
/// as it enters — two +1/+1 and three charge counters make five +1/+1.
#[test]
fn thief_of_blood_removes_all_counters_and_enters_with_that_many() {
    assert_eq!(thief_enters(true), (5, 0));
}

/// Control: with no counters on the battlefield it enters with none.
#[test]
fn thief_of_blood_without_counters_enters_with_none() {
    assert_eq!(thief_enters(false), (0, 0));
}

#[test]
fn thief_of_blood_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Thief of Blood",
            &["Flying"],
            &["Creature"],
            &["Vampire"],
            THIEF_OF_BLOOD
        ),
        Vec::<String>::new()
    );
}
