//! Cartas da fila de cobertura do motor (rodada M, 17/12/2026, sessão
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
// Spirit of Resistance — "As long as you control a permanent of each color,
// prevent all damage that would be dealt to you." (CR 105.1 + CR 615.1)
// ---------------------------------------------------------------------------

const SPIRIT_OF_RESISTANCE: &str = "As long as you control a permanent of each color, prevent all damage that would be dealt to you.";

#[test]
fn spirit_of_resistance_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Spirit of Resistance",
            &[],
            &["Enchantment"],
            &[],
            SPIRIT_OF_RESISTANCE
        ),
        Vec::<String>::new()
    );
}

/// P0 controls Spirit of Resistance (colorless here) and one creature of each
/// of `colors`, then casts a spell that deals 3 damage to themself. Returns
/// P0's life afterwards (starting from 20).
fn spirit_life_after_burn(colors: &[engine::types::mana::ManaColor]) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Spirit of Resistance", SPIRIT_OF_RESISTANCE);
    for (n, color) in colors.iter().enumerate() {
        scenario
            .add_creature(P0, &format!("Colored Bear {n}"), 2, 2)
            .with_color(vec![*color]);
    }
    let burn = scenario
        .add_spell_to_hand_from_oracle(P0, "Self Burn", false, "Self Burn deals 3 damage to you.")
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let before = runner.state().players[0].life;
    assert_eq!(before, 20, "reach guard: P0 starts at 20 life");
    assert!(try_cast(&mut runner, burn), "the burn spell is cast");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert!(
        runner.state().stack.is_empty(),
        "reach guard: the burn spell resolved"
    );
    runner.state().players[0].life
}

/// CR 105.1: a permanent of each of the five colors — the 3 damage is prevented.
#[test]
fn spirit_of_resistance_prevents_damage_with_all_five_colors() {
    use engine::types::mana::ManaColor::*;
    assert_eq!(
        spirit_life_after_burn(&[White, Blue, Black, Red, Green]),
        20
    );
}

/// Four colors only — the damage is dealt.
#[test]
fn spirit_of_resistance_lets_damage_through_with_four_colors() {
    use engine::types::mana::ManaColor::*;
    assert_eq!(spirit_life_after_burn(&[White, Blue, Black, Red]), 17);
}

// ---------------------------------------------------------------------------
// Urdnan, Dromoka Warrior — "Whenever you attack, target attacking creature
// with a +1/+1 counter on it gains first strike until end of turn. If that
// creature has two or more +1/+1 counters on it, it gains double strike until
// end of turn instead." (CR 122.1 + CR 608.2c)
// ---------------------------------------------------------------------------

const URDNAN: &str = "When Urdnan enters, put a +1/+1 counter on target creature.\nWhenever you attack, target attacking creature with a +1/+1 counter on it gains first strike until end of turn. If that creature has two or more +1/+1 counters on it, it gains double strike until end of turn instead.";

#[test]
fn urdnan_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Urdnan, Dromoka Warrior",
            &[],
            &["Legendary", "Creature"],
            &["Dragon", "Warrior"],
            URDNAN
        ),
        Vec::<String>::new()
    );
}

/// Urdnan stays home; a Bear with `counters` +1/+1 counters attacks and is the
/// only legal target. Returns (first strike, double strike) on the Bear once
/// the attack trigger resolved.
fn urdnan_grant(counters: u32) -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Urdnan, Dromoka Warrior", 5, 5, URDNAN);
    let bear = scenario
        .add_creature(P0, "Grizzly Bears", 2, 2)
        .with_plus_counters(counters)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("the Bear attacks");
    let mut saw_trigger = false;
    for _ in 0..30 {
        saw_trigger |= !runner.state().stack.is_empty();
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            if runner.state().stack.is_empty() {
                if saw_trigger {
                    break;
                }
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&format!("{bear:?}")))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    assert!(
        saw_trigger,
        "reach guard: Urdnan's attack trigger went on the stack"
    );
    let obj = &runner.state().objects[&bear];
    (
        obj.has_keyword(&Keyword::FirstStrike),
        obj.has_keyword(&Keyword::DoubleStrike),
    )
}

/// CR 608.2c: two +1/+1 counters — double strike instead of first strike.
#[test]
fn urdnan_grants_double_strike_to_a_creature_with_two_counters() {
    assert_eq!(urdnan_grant(2), (false, true));
}

/// One counter — first strike only.
#[test]
fn urdnan_grants_first_strike_to_a_creature_with_one_counter() {
    assert_eq!(urdnan_grant(1), (true, false));
}

// ---------------------------------------------------------------------------
// Bring Low — "Bring Low deals 3 damage to target creature. If that creature
// has a +1/+1 counter on it, Bring Low deals 5 damage to it instead." (same
// counter gate as Urdnan)
// ---------------------------------------------------------------------------

const BRING_LOW: &str = "Bring Low deals 3 damage to target creature. If that creature has a +1/+1 counter on it, Bring Low deals 5 damage to it instead.";

/// Bring Low on a 6/6 with `counters` +1/+1 counters. Returns the damage marked.
fn bring_low_damage(counters: u32) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario
        .add_creature(P1, "Big Target", 6, 6)
        .with_plus_counters(counters)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Bring Low", true, BRING_LOW)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(target).resolve();
    runner.state().objects[&target].damage_marked
}

#[test]
fn bring_low_deals_five_to_a_creature_with_a_counter() {
    assert_eq!(bring_low_damage(1), 5);
}

#[test]
fn bring_low_deals_three_to_a_creature_without_counters() {
    assert_eq!(bring_low_damage(0), 3);
}
