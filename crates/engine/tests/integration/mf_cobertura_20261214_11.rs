//! Cartas da fila de cobertura do motor (rodada das 8h de 14/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::card_type::CoreType;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
fn gaps_with_keywords(name: &str, types: &[&str], printed: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let printed: Vec<String> = printed.iter().map(|k| k.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &printed, &types, &[]);
    let mut keywords: Vec<Keyword> = printed
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

// ── Master Biomancer ──────────────────────────────────────────────────────

const MASTER_BIOMANCER: &str = "Each other creature you control enters with a number of additional +1/+1 counters on it equal to this creature's power and as a Mutant in addition to its other types.";

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

fn is_mutant(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .card_types
        .subtypes
        .iter()
        .any(|s| s == "Mutant")
}

#[test]
fn master_biomancer_has_no_coverage_gaps() {
    assert!(
        gaps("Master Biomancer", &["Creature"], MASTER_BIOMANCER).is_empty(),
        "{:?}",
        gaps("Master Biomancer", &["Creature"], MASTER_BIOMANCER)
    );
}

#[test]
fn master_biomancer_gives_counters_equal_to_its_power_and_the_mutant_type() {
    use engine::types::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let biomancer = scenario
        .add_creature_from_oracle(P0, "Master Biomancer", 2, 4, MASTER_BIOMANCER)
        .id();
    // Pumped to power 3: the count reads Biomancer's power when the other
    // creature enters, not its printed 2 nor the entering creature's power.
    scenario.with_counter(biomancer, CounterType::Plus1Plus1, 1);
    let elf = scenario.add_creature_to_hand(P0, "Elf", 1, 1).id();
    let mut runner = scenario.build();
    runner.cast(elf).free_cast().resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&elf].zone, Zone::Battlefield);
    assert_eq!(plus_counters(&runner, elf), 3);
    assert!(is_mutant(&runner, elf), "the entering creature is a Mutant");
    let elf_types = &runner.state().objects[&elf].card_types;
    assert!(
        elf_types.core_types.contains(&CoreType::Creature),
        "still a creature"
    );
    // Control: Biomancer itself is not "another" creature.
    assert_eq!(plus_counters(&runner, biomancer), 1);
    assert!(!is_mutant(&runner, biomancer));
}

#[test]
fn master_biomancer_does_not_touch_itself() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let biomancer = scenario
        .add_creature_to_hand_from_oracle(P0, "Master Biomancer", 2, 4, MASTER_BIOMANCER)
        .id();
    let mut runner = scenario.build();
    runner.cast(biomancer).free_cast().resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&biomancer].zone, Zone::Battlefield);
    assert_eq!(plus_counters(&runner, biomancer), 0);
    assert!(!is_mutant(&runner, biomancer));
}
