//! Cartas da fila de cobertura do motor (sessão manual da tarde de 13/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

#[allow(dead_code)]
fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

#[allow(dead_code)]
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
    let mut keywords = Vec::new();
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

// ---------------------------------------------------------------- Humble Defector

const HUMBLE_DEFECTOR: &str = "{T}: Draw two cards. Target opponent gains control of this creature. Activate only during your turn.";

fn defector_controller(chosen: PlayerId) -> PlayerId {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    let defector = scenario
        .add_creature_from_oracle(P0, "Humble Defector", 2, 1, HUMBLE_DEFECTOR)
        .id();
    let mut runner = scenario.build();
    runner.activate(defector, 0).target_player(chosen).resolve();
    runner.advance_until_stack_empty();
    runner.state().objects[&defector].controller
}

#[test]
fn humble_defector_goes_to_the_chosen_opponent() {
    assert_eq!(defector_controller(PlayerId(2)), PlayerId(2));
    assert_eq!(defector_controller(P1), P1);
}

#[test]
fn humble_defector_has_no_coverage_gaps() {
    assert_eq!(gaps("Humble Defector", &["Creature"], HUMBLE_DEFECTOR), Vec::<String>::new());
}

// ------------------------------------------- Donate / Harmless Offering / Domineering Will

/// Casts a "<player> gains control of target permanent you control" sorcery in a
/// three-player game and returns who controls the permanent afterwards.
fn donated_to(oracle: &str, chosen: PlayerId) -> PlayerId {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe Gift", false, oracle)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[gift])
        .target_player(chosen)
        .resolve();
    runner.state().objects[&gift].controller
}

const DONATE: &str = "Target player gains control of target permanent you control.";
const HARMLESS_OFFERING: &str = "Target opponent gains control of target permanent you control.";

#[test]
fn donate_gives_the_permanent_to_the_chosen_player() {
    assert_eq!(donated_to(DONATE, PlayerId(2)), PlayerId(2));
    assert_eq!(donated_to(DONATE, P1), P1);
}

#[test]
fn harmless_offering_gives_the_permanent_to_the_chosen_opponent() {
    assert_eq!(donated_to(HARMLESS_OFFERING, PlayerId(2)), PlayerId(2));
    assert_eq!(donated_to(HARMLESS_OFFERING, P1), P1);
}

#[test]
fn donate_and_harmless_offering_have_no_coverage_gaps() {
    assert_eq!(gaps("Donate", &["Sorcery"], DONATE), Vec::<String>::new());
    assert_eq!(gaps("Harmless Offering", &["Sorcery"], HARMLESS_OFFERING), Vec::<String>::new());
}

const DOMINEERING_WILL: &str = "Target player gains control of up to three target nonattacking creatures until end of turn. Untap those creatures. They block this turn if able.";

#[test]
fn domineering_will_lends_the_creatures_to_the_chosen_player() {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P1, "Lent A", 2, 2).id();
    let b = scenario.add_creature(P1, "Lent B", 2, 2).id();
    let kept = scenario.add_creature(P1, "Kept", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Domineering Will", true, DOMINEERING_WILL)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_player(PlayerId(2))
        .target_objects(&[a, b])
        .resolve();
    let state = runner.state();
    assert_eq!(state.objects[&a].controller, PlayerId(2));
    assert_eq!(state.objects[&b].controller, PlayerId(2));
    assert_eq!(state.objects[&kept].controller, P1);
}

// ---------------------------------------------------------------- Avarice Amulet

const AVARICE_AMULET: &str = "Equipped creature gets +2/+0 and has vigilance and \"At the beginning of your upkeep, draw a card.\"\nWhenever equipped creature dies, target opponent gains control of this Equipment.\nEquip {2}";

#[test]
fn avarice_amulet_goes_to_the_chosen_opponent_when_the_creature_dies() {
    for chosen in [PlayerId(2), P1] {
        let mut scenario = GameScenario::new_n_player(3, 11);
        scenario.at_phase(Phase::PreCombatMain);
        let bearer = scenario.add_creature(P0, "Bearer", 1, 1).id();
        let amulet = scenario
            .add_artifact_from_oracle(P0, "Avarice Amulet", AVARICE_AMULET)
            .with_subtypes(vec!["Equipment"])
            .id();
        let bolt = scenario.add_bolt_to_hand(P0);
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), amulet, bearer);
        // The death trigger announces its "target opponent" as the Bolt resolves.
        runner
            .cast(bolt)
            .free_cast()
            .target_objects(&[bearer])
            .target_player(chosen)
            .resolve();
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&amulet].controller, chosen);
    }
}
