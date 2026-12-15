//! Cartas da fila de cobertura do motor (rodada das 12h UTC de 15/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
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
// Urborg — "{T}: Target creature loses first strike or swampwalk until end of
// turn." (CR 608.2d: quem ativa escolhe qual das duas)
// ---------------------------------------------------------------------------

const URBORG: &str = "{T}: Add {B}.\n{T}: Target creature loses first strike or swampwalk until end of turn.";

#[test]
fn urborg_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Urborg", &[], &["Legendary", "Land"], &[], URBORG);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ativa Urborg no 2/2 com first strike e swampwalk e responde a escolha com a
/// opção de índice `pick`. Devolve (tem first strike, tem landwalk).
fn urborg_choose(pick: usize) -> (bool, bool) {
    use engine::types::keywords::{Keyword, KeywordKind};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let urborg = scenario.add_land_from_oracle(P0, "Urborg", URBORG).id();
    let knight = scenario
        .add_creature_from_oracle(P1, "Bog Knight", 2, 2, "First strike\nSwampwalk")
        .id();
    let mut runner = scenario.build();
    runner
        .activate(urborg, 1)
        .target_object(knight)
        .stop_at_optional()
        .try_resolve()
        .ok();
    for _ in 0..12 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        assert!(
            matches!(waiting, WaitingFor::ChooseOneOfBranch { .. }),
            "{waiting:?}"
        );
        runner
            .act(GameAction::ChooseBranch { index: pick })
            .expect("choose");
    }
    let obj = &runner.state().objects[&knight];
    (
        obj.has_keyword(&Keyword::FirstStrike),
        obj.has_keyword_kind(KeywordKind::Landwalk),
    )
}

#[test]
fn urborg_removes_only_the_chosen_keyword() {
    // Ramo 0 = perde first strike; ramo 1 = perde swampwalk. Cada escolha
    // é o controle da outra: a palavra-chave não escolhida fica.
    assert_eq!(urborg_choose(0), (false, true));
    assert_eq!(urborg_choose(1), (true, false));
}
