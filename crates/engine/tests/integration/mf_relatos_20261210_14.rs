//! Relatos da mesa de 10/12/2026, rodada das 14h (MagicFinder).
//!
//! * Henrika, Infernal Seer (relato 707cfde8): "Each creature you control with
//!   flying, deathtouch, and/or lifelink gets +1/+0" virava "com voar E toque
//!   mortífero" — o "and/or" parava a lista de palavras-chave e o vínculo com a
//!   vida sumia. Qualquer uma das três basta.
//! * On the Shoulders of Giants (relato e3f2cec4): "Historic creatures you
//!   control have flying" lia "Historic" como subtipo e não dava voar a ninguém.
//!   CR 700.6: lendário, artefato ou Saga.
//! * Banner of Kinship copiado (relato 05d70f5a): a ficha cópia não perguntava o
//!   tipo de criatura ao entrar. CR 707.2 + CR 614.12: o "as enters" copiado vale
//!   para a ficha.

use engine::game::keywords::has_keyword;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::AbilityKind;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

const HENRIKA: &str = "Flying, deathtouch, lifelink\n{1}{B}{B}: Each creature you control with flying, deathtouch, and/or lifelink gets +1/+0 until end of turn.";
const SHOULDERS: &str =
    "Historic creatures you control have flying. (Artifacts, legendaries, and Sagas are historic.)";
const BANNER_OF_KINSHIP: &str = "As this artifact enters, choose a creature type. This artifact enters with a fellowship counter on it for each creature you control of the chosen type.\nCreatures you control of the chosen type get +1/+1 for each fellowship counter on this artifact.";
const COPIER: &str = "{0}: Create a token that's a copy of target artifact you control.";

fn mana(n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]))
        .collect()
}

fn activated_index(runner: &engine::game::scenario::GameRunner, id: ObjectId) -> usize {
    runner.state().objects[&id]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("activated ability")
}

#[test]
fn henrika_pumps_creatures_with_any_of_flying_deathtouch_lifelink() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let henrika = scenario
        .add_creature_from_oracle(P0, "Henrika, Infernal Seer", 1, 3, HENRIKA)
        .id();
    let flier = scenario
        .add_creature(P0, "Flier", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    let lifelinker = scenario
        .add_creature(P0, "Lifelinker", 2, 2)
        .with_keyword(Keyword::Lifelink)
        .id();
    let plain = scenario.add_creature(P0, "Plain Bear", 2, 2).id();
    let theirs = scenario
        .add_creature(P1, "Their Flier", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    scenario.with_mana_pool(P0, mana(3));
    let mut runner = scenario.build();

    let index = activated_index(&runner, henrika);
    let outcome = runner.activate(henrika, index).resolve();
    let power = |id: ObjectId| outcome.state().objects[&id].power.unwrap_or_default();
    assert_eq!(power(henrika), 2, "Henrika has all three");
    assert_eq!(power(flier), 3, "flying alone qualifies");
    assert_eq!(power(lifelinker), 3, "lifelink alone qualifies");
    assert_eq!(power(plain), 2, "no keyword, no pump");
    assert_eq!(power(theirs), 2, "only creatures you control");
}

#[test]
fn on_the_shoulders_of_giants_gives_flying_to_historic_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "On the Shoulders of Giants", SHOULDERS);
    let legend = scenario
        .add_creature(P0, "Legend", 2, 2)
        .as_legendary()
        .id();
    let golem = scenario
        .add_creature(P0, "Golem", 2, 2)
        .as_artifact_creature()
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let their_legend = scenario
        .add_creature(P1, "Their Legend", 2, 2)
        .as_legendary()
        .id();
    let mut runner = scenario.build();
    evaluate_layers(runner.state_mut());

    let flies = |id: ObjectId| has_keyword(&runner.state().objects[&id], &Keyword::Flying);
    assert!(flies(legend), "a legendary creature is historic");
    assert!(flies(golem), "an artifact creature is historic");
    assert!(!flies(bear), "a nonhistoric creature does not fly");
    assert!(!flies(their_legend), "only creatures you control");
}

#[test]
fn copied_banner_of_kinship_chooses_a_creature_type_as_it_enters() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let banner = scenario
        .add_artifact_from_oracle(P0, "Banner of Kinship", BANNER_OF_KINSHIP)
        .id();
    let copier = scenario.add_artifact_from_oracle(P0, "Copier", COPIER).id();
    scenario
        .add_creature(P0, "Elf One", 1, 1)
        .with_subtypes(vec!["Elf"]);
    scenario
        .add_creature(P0, "Elf Two", 1, 1)
        .with_subtypes(vec!["Elf"]);
    scenario
        .add_creature(P0, "Merfolk", 1, 1)
        .with_subtypes(vec!["Merfolk"]);
    let mut runner = scenario.build();

    let index = activated_index(&runner, copier);
    let outcome = runner
        .activate(copier, index)
        .target_object(banner)
        .choose_option("Elf")
        .resolve();
    let state = outcome.state();
    let copies: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| *id != banner && state.objects[id].name == "Banner of Kinship")
        .collect();
    assert_eq!(copies.len(), 1, "one Banner copy entered");
    assert_eq!(
        outcome.counters(copies[0], CounterType::Generic("fellowship".to_string())),
        2,
        "CR 614.12: the copy chose Elf as it entered and counted the two Elves"
    );
}

#[test]
fn cast_banner_of_kinship_counts_the_chosen_type() {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut builder =
        scenario.add_artifact_to_hand_from_oracle(P0, "Banner of Kinship", BANNER_OF_KINSHIP);
    builder.with_mana_cost(ManaCost::Cost {
        generic: 5,
        shards: vec![],
    });
    let banner = builder.id();
    scenario
        .add_creature(P0, "Elf One", 1, 1)
        .with_subtypes(vec!["Elf"]);
    scenario
        .add_creature(P0, "Elf Two", 1, 1)
        .with_subtypes(vec!["Elf"]);
    scenario.with_mana_pool(P0, mana(5));
    let mut runner = scenario.build();
    let outcome = runner.cast(banner).choose_option("Elf").resolve();
    assert_eq!(
        outcome.counters(banner, CounterType::Generic("fellowship".to_string())),
        2
    );
}
