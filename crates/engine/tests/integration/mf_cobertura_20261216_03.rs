//! Cartas da fila de cobertura do motor (rodada F, 03h UTC de 16/12/2026,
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
// Anthem of Rakdos — "Hellbent — As long as you have no cards in hand, if a
// source you control would deal damage to a permanent or player, it deals
// double that damage to that permanent or player instead." (CR 614.1a)
// ---------------------------------------------------------------------------

const ANTHEM_OF_RAKDOS: &str = "Whenever a creature you control attacks, it gets +2/+0 until end of turn and this enchantment deals 1 damage to you.\nHellbent — As long as you have no cards in hand, if a source you control would deal damage to a permanent or player, it deals double that damage to that permanent or player instead.";

#[test]
fn anthem_of_rakdos_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Anthem of Rakdos",
        &[],
        &["Enchantment"],
        &[],
        ANTHEM_OF_RAKDOS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// O dono do Anthem é P0. `caster` conjura "3 de dano no outro jogador" com
/// `extra` cartas sobrando na mão do dono do Anthem. Devolve o dano causado.
fn anthem_bolt_damage(caster: engine::types::player::PlayerId, extra: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Anthem of Rakdos", ANTHEM_OF_RAKDOS);
    let victim = if caster == P0 { P1 } else { P0 };
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            caster,
            "Test Bolt",
            true,
            "This spell deals 3 damage to target player.",
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    for i in 0..extra {
        scenario
            .add_spell_to_hand_from_oracle(P0, &format!("Kept {i}"), true, "Draw a card.")
            .id();
    }
    let mut runner = scenario.build();
    {
        let st = runner.state_mut();
        st.active_player = caster;
        st.priority_player = caster;
        st.waiting_for = WaitingFor::Priority { player: caster };
    }
    let before = runner.state().players[victim.0 as usize].life;
    runner
        .cast(bolt)
        .target_player(victim)
        .try_resolve()
        .expect("bolt resolves");
    before - runner.state().players[victim.0 as usize].life
}

#[test]
fn anthem_of_rakdos_doubles_your_damage_with_an_empty_hand() {
    assert_eq!(anthem_bolt_damage(P0, 0), 6);
}

#[test]
fn anthem_of_rakdos_does_nothing_with_a_card_in_hand() {
    assert_eq!(anthem_bolt_damage(P0, 1), 3);
}

#[test]
fn anthem_of_rakdos_does_not_double_an_opponents_source() {
    assert_eq!(anthem_bolt_damage(P1, 0), 3);
}
