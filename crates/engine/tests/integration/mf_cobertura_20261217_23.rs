//! Cartas da fila de cobertura do motor (bloco R, 17/12/2026, sessão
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
// Loamcrafter Faun — "When this creature enters, you may discard one or more
// land cards. When you do, return up to that many target nonland permanent
// cards from your graveyard to your hand." O "one or more" não era lido.
// ---------------------------------------------------------------------------

const FAUN: &str = "When this creature enters, you may discard one or more land cards. When you do, return up to that many target nonland permanent cards from your graveyard to your hand.";

/// Conjura a Faun com 2 terrenos e 1 mágica na mão e 3 permanentes no
/// cemitério; descarta `discard` terrenos (0 = recusa). Devolve quantas
/// cartas do cemitério voltaram para a mão.
fn faun_returns(discard: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let faun = s
        .add_creature_to_hand_from_oracle(P0, "Loamcrafter Faun", 4, 4, FAUN)
        .with_mana_cost(free())
        .id();
    let lands: Vec<ObjectId> = (0..2)
        .map(|i| s.add_land_to_hand(P0, &format!("Terreno {i}")).id())
        .collect();
    s.add_creature_to_hand(P0, "Criatura na mão", 1, 1);
    let grave: Vec<ObjectId> = (0..3)
        .map(|i| s.add_creature_to_graveyard(P0, &format!("Morta {i}"), 2, 2).id())
        .collect();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, faun), "conjura");
    for _ in 0..40 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            if st.stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let actions = engine::ai_support::legal_actions(st);
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept, .. } if *accept == (discard > 0)))
            .or_else(|| {
                actions.iter().find(|a| matches!(a, GameAction::SelectCards { cards }
                    if cards.len() == discard && cards.iter().all(|c| lands.contains(c))))
            })
            .or_else(|| {
                actions
                    .iter()
                    .filter(|a| matches!(a, GameAction::SelectTargets { .. }))
                    .max_by_key(|a| match a {
                        GameAction::SelectTargets { targets } => targets.len(),
                        _ => 0,
                    })
            })
            .or_else(|| actions.first())
            .cloned()
            .expect("an action");
        runner.act(pick).expect("ação aceita");
    }
    let st = runner.state();
    let discarded = lands
        .iter()
        .filter(|l| st.objects[*l].zone == Zone::Graveyard)
        .count();
    assert_eq!(discarded, discard, "descartou o pedido");
    grave.iter().filter(|g| st.objects[*g].zone == Zone::Hand).count()
}

#[test]
fn loamcrafter_faun_returns_up_to_the_number_discarded() {
    assert_eq!(faun_returns(2), 2);
    assert_eq!(faun_returns(1), 1);
}

#[test]
fn loamcrafter_faun_declining_returns_nothing() {
    assert_eq!(faun_returns(0), 0);
}

#[test]
fn loamcrafter_faun_has_no_gap() {
    let gaps = gaps_with_subtypes("Loamcrafter Faun", &[], &["Creature"], &["Satyr", "Druid"], FAUN);
    assert!(gaps.is_empty(), "{gaps:?}");
}
