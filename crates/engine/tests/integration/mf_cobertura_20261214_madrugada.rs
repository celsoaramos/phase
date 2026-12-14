//! Cartas da fila de cobertura do motor (sessão manual de 13–14/12/2026, 23h30–1h30).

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
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
#[allow(dead_code)]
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

/// Answers every pending prompt, preferring an action that names `pick`.
#[allow(dead_code)]
fn answer_prompts_picking(runner: &mut GameRunner, pick: engine::types::identifiers::ObjectId) {
    for _ in 0..16 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let want = format!("{pick:?}");
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&want))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = action else { break };
        runner.act(action).expect("answer the prompt");
    }
}

/// Makes `player` the active player with priority in the current step.
#[allow(dead_code)]
fn hand_turn_to(runner: &mut GameRunner, player: PlayerId) {
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = engine::types::game_state::WaitingFor::Priority { player };
}

#[allow(dead_code)]
fn play_land(runner: &mut GameRunner, land: engine::types::identifiers::ObjectId) {
    use engine::types::actions::GameAction;
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is playable");
    runner.advance_until_stack_empty();
}


// ---------------------------------------------------------------- Deepway Navigator

const DEEPWAY_NAVIGATOR: &str = "Flash\nWhen this creature enters, untap each other Merfolk you control.\nAs long as you attacked with three or more Merfolk this turn, Merfolk you control get +1/+0.";

/// P0 controls the Navigator, three 1/1 Merfolk and a 1/1 Goblin, and attacks
/// with `merfolk` of the Merfolk plus the Goblin. Returns (power of the
/// Navigator, which stays home, and of the Goblin) after attackers are declared.
fn deepway_navigator(merfolk: usize) -> (i32, i32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let navigator = scenario
        .add_creature_from_oracle(P0, "Deepway Navigator", 2, 2, DEEPWAY_NAVIGATOR)
        .with_subtypes(vec!["Merfolk", "Wizard"])
        .id();
    let fish: Vec<_> = (0..3)
        .map(|i| {
            scenario
                .add_creature(P0, &format!("Merfolk {i}"), 1, 1)
                .with_subtypes(vec!["Merfolk"])
                .id()
        })
        .collect();
    let goblin = scenario
        .add_creature(P0, "Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let mut attacks: Vec<_> = fish
        .iter()
        .take(merfolk)
        .map(|id| (*id, AttackTarget::Player(P1)))
        .collect();
    attacks.push((goblin, AttackTarget::Player(P1)));
    runner.declare_attackers(&attacks).expect("attack");
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    (
        state.objects[&navigator].power.unwrap_or_default(),
        state.objects[&goblin].power.unwrap_or_default(),
    )
}

#[test]
fn deepway_navigator_pumps_merfolk_after_three_merfolk_attack() {
    assert_eq!(deepway_navigator(3), (3, 1));
    assert_eq!(deepway_navigator(2), (2, 1));
}

#[test]
fn deepway_navigator_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Deepway Navigator", &["Creature", "Merfolk", "Wizard"], &["Flash"], DEEPWAY_NAVIGATOR),
        Vec::<String>::new()
    );
}
