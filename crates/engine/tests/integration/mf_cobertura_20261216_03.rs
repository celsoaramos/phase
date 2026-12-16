//! Cartas da fila de cobertura do motor (rodada F, 03h UTC de 16/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::combat::AttackTarget;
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

// ---------------------------------------------------------------------------
// Pulmonic Sliver — "All Slivers have 'If this permanent would be put into a
// graveyard, you may put it on top of its owner's library instead.'"
// (CR 614.1a + CR 401.4)
// ---------------------------------------------------------------------------

const PULMONIC_SLIVER: &str = "All Sliver creatures have flying.\nAll Slivers have \"If this permanent would be put into a graveyard, you may put it on top of its owner's library instead.\"";

#[test]
fn pulmonic_sliver_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Pulmonic Sliver",
        &[],
        &["Creature"],
        &["Sliver"],
        PULMONIC_SLIVER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla Pulmonic Sliver e `victim` (Sliver ou não); destrói `victim`
/// e responde `accept` à pergunta da substituição, se houver. Devolve
/// (zona da vítima, se ela é a carta do topo do grimório, se houve pergunta).
fn pulmonic_destroy(sliver: bool, accept: bool) -> (Zone, bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Pulmonic Sliver", 3, 3, PULMONIC_SLIVER)
        .with_subtypes(vec!["Sliver"]);
    let victim = {
        let mut b = scenario.add_creature(P0, "Victim", 2, 2);
        if sliver {
            b.with_subtypes(vec!["Sliver"]);
        }
        b.id()
    };
    scenario.add_card_to_library_top(P0, "Library Filler");
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Kill", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(kill).target_object(victim).try_resolve();
    let mut asked = false;
    for _ in 0..4 {
        if let WaitingFor::ReplacementChoice { .. } = runner.state().waiting_for {
            asked = true;
            runner
                .act(GameAction::ChooseReplacement {
                    index: usize::from(!accept),
                })
                .expect("answer the replacement");
        } else {
            break;
        }
    }
    let zone = runner.state().objects[&victim].zone;
    // O topo do grimório é a frente do vetor.
    let on_top = runner.state().players[0].library.front() == Some(&victim);
    (zone, on_top, asked)
}

#[test]
fn pulmonic_sliver_puts_a_dying_sliver_on_top_of_the_library() {
    assert_eq!(pulmonic_destroy(true, true), (Zone::Library, true, true));
}

#[test]
fn pulmonic_sliver_decline_sends_the_sliver_to_the_graveyard() {
    let (zone, _, asked) = pulmonic_destroy(true, false);
    assert_eq!((zone, asked), (Zone::Graveyard, true));
}

#[test]
fn pulmonic_sliver_does_not_save_a_non_sliver() {
    let (zone, _, asked) = pulmonic_destroy(false, true);
    assert_eq!((zone, asked), (Zone::Graveyard, false));
}

// ---------------------------------------------------------------------------
// Elderscale Wurm — "As long as you have 7 or more life, damage that would
// reduce your life total to less than 7 reduces it to 7 instead."
// (CR 614.1a + CR 604.2)
// ---------------------------------------------------------------------------

const ELDERSCALE_WURM: &str = "Trample\nWhen this creature enters, if your life total is less than 7, your life total becomes 7.\nAs long as you have 7 or more life, damage that would reduce your life total to less than 7 reduces it to 7 instead.";

#[test]
fn elderscale_wurm_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Elderscale Wurm",
        &["Trample"],
        &["Creature"],
        &["Wurm"],
        ELDERSCALE_WURM,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla (ou não) o Elderscale Wurm, começa com `life` e toma
/// `damage` de uma mágica; devolve a vida final.
fn elderscale_life_after(with_wurm: bool, life: i32, damage: u32) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_life(P0, life);
    if with_wurm {
        scenario.add_creature_from_oracle(P0, "Elderscale Wurm", 7, 7, ELDERSCALE_WURM);
    }
    let burn = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Test Burn",
            true,
            &format!("Test Burn deals {damage} damage to target player."),
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(burn).target_player(P0).try_resolve();
    runner.life(P0)
}

#[test]
fn elderscale_wurm_stops_damage_at_seven() {
    assert_eq!(elderscale_life_after(true, 10, 5), 7);
}

#[test]
fn elderscale_wurm_lets_damage_above_seven_through() {
    assert_eq!(elderscale_life_after(true, 12, 3), 9);
}

#[test]
fn elderscale_wurm_does_nothing_below_seven_life() {
    assert_eq!(elderscale_life_after(true, 6, 5), 1);
}

#[test]
fn elderscale_control_without_the_wurm() {
    assert_eq!(elderscale_life_after(false, 10, 5), 5);
}

// ---------------------------------------------------------------------------
// Jeska, Thrice Reborn [0] — "Choose target creature. Until your next turn, if
// that creature would deal combat damage to one of your opponents, it deals
// triple that damage to that player instead." (CR 608.2c + CR 614.1a)
// ---------------------------------------------------------------------------

const JESKA: &str = "Jeska enters with a loyalty counter on her for each time you've cast a commander from the command zone this game.\n[0]: Choose target creature. Until your next turn, if that creature would deal combat damage to one of your opponents, it deals triple that damage to that player instead.\n[−X]: Jeska deals X damage to each of up to three targets.\nJeska, Thrice Reborn can be your commander.\nPartner";

const JESKA_ZERO: &str = "Choose target creature. Until your next turn, if that creature would deal combat damage to one of your opponents, it deals triple that damage to that player instead.";

#[test]
fn jeska_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Jeska, Thrice Reborn",
        &["Partner"],
        &["Planeswalker"],
        &["Jeska"],
        JESKA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem dois 2/2; com `cast`, escolhe o primeiro no [0] de Jeska. Os dois
/// atacam P1 (sem criaturas, sem bloqueio); devolve o dano que P1 tomou.
fn jeska_combat_damage(cast: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chosen = scenario.add_creature(P0, "Chosen Bear", 2, 2).id();
    let other = scenario.add_creature(P0, "Other Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Jeska Zero", false, JESKA_ZERO)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    if cast {
        runner
            .cast(spell)
            .target_object(chosen)
            .try_resolve()
            .expect("resolve the [0] text");
    }
    let before = runner.life(P1);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (chosen, AttackTarget::Player(P1)),
            (other, AttackTarget::Player(P1)),
        ])
        .expect("declare attackers");
    let _ = runner.combat_damage();
    before - runner.life(P1)
}

#[test]
fn jeska_zero_triples_only_the_chosen_creatures_combat_damage() {
    // 2 × 3 do escolhido + 2 do outro.
    assert_eq!(jeska_combat_damage(true), 8);
}

#[test]
fn jeska_zero_control_without_the_ability() {
    assert_eq!(jeska_combat_damage(false), 4);
}
