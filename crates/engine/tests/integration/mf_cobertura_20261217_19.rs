//! Cartas da fila de cobertura do motor (rodada O, 17/12/2026, sessão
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
// Daredevil Dragster — "At end of combat, if this Vehicle attacked or blocked
// this combat, put a velocity counter on it. Then if it has two or more
// velocity counters on it, sacrifice it and draw two cards." (CR 508.1 +
// CR 509.1 + CR 603.4)
// ---------------------------------------------------------------------------

const DRAGSTER: &str = "At end of combat, if this Vehicle attacked or blocked this combat, put a velocity counter on it. Then if it has two or more velocity counters on it, sacrifice it and draw two cards.\nCrew 2";

#[test]
fn daredevil_dragster_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Daredevil Dragster",
        &["Crew 2"],
        &["Artifact"],
        &["Vehicle"],
        DRAGSTER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    Attacks,
    Blocks,
    StaysHome,
}

fn velocity() -> engine::types::counter::CounterType {
    engine::types::counter::CounterType::Generic("velocity".to_string())
}

/// The Dragster (animated, 4/4) with `before` velocity counters takes `role` in
/// combat. Returns (its zone, cards P0 drew, velocity counters after).
fn dragster(role: Role, before: u32) -> (Zone, usize, u32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dragster = scenario
        .add_creature_from_oracle(P0, "Daredevil Dragster", 4, 4, DRAGSTER)
        .with_subtypes(vec!["Vehicle"])
        .id();
    scenario.with_counter(dragster, velocity(), before);
    let mine = scenario.add_creature(P0, "Other Attacker", 1, 1).id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let mut runner = scenario.build();
    let hand_before = hand_size(&runner, P0);
    if role == Role::Blocks {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(theirs, AttackTarget::Player(P0))])
            .expect("the Bear attacks");
        for _ in 0..10 {
            if matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { .. }) {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass to blocks");
        }
        runner
            .declare_blockers(&[(dragster, theirs)])
            .expect("the Dragster blocks");
    } else {
        runner.advance_to_combat();
        let attacker = if role == Role::Attacks { dragster } else { mine };
        runner
            .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
            .expect("attack");
    }
    for _ in 0..60 {
        if runner.state().phase == Phase::PostCombatMain && runner.state().stack.is_empty() {
            break;
        }
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else { break };
        runner.act(action).expect("act");
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain, "reach guard: combat ended");
    let obj = &runner.state().objects[&dragster];
    (
        obj.zone,
        hand_size(&runner, P0) - hand_before,
        obj.counters.get(&velocity()).copied().unwrap_or(0),
    )
}

/// CR 508.1: attacked — first velocity counter, it stays.
#[test]
fn daredevil_dragster_gets_a_counter_after_attacking() {
    assert_eq!(dragster(Role::Attacks, 0), (Zone::Battlefield, 0, 1));
}

/// Second counter: sacrificed and two cards drawn.
#[test]
fn daredevil_dragster_cashes_in_on_the_second_counter() {
    assert_eq!(dragster(Role::Attacks, 1).0, Zone::Graveyard);
    assert_eq!(dragster(Role::Attacks, 1).1, 2);
}

/// CR 509.1: blocking counts too.
#[test]
fn daredevil_dragster_gets_a_counter_after_blocking() {
    assert_eq!(dragster(Role::Blocks, 0), (Zone::Battlefield, 0, 1));
}

/// Control: it stayed out of combat — no counter.
#[test]
fn daredevil_dragster_out_of_combat_gets_nothing() {
    assert_eq!(dragster(Role::StaysHome, 0), (Zone::Battlefield, 0, 0));
}

// ---------------------------------------------------------------------------
// Floodgate — "When this creature has flying, sacrifice it." (CR 603.8 state
// trigger on the source's own keyword)
// ---------------------------------------------------------------------------

const FLOODGATE: &str = "Defender\nWhen this creature has flying, sacrifice it.\nWhen this creature leaves the battlefield, it deals damage to each nonblue creature without flying equal to half the number of Islands you control, rounded down.";

const GIVE_FLYING: &str = "Target creature gains flying until end of turn.";
const GIVE_TRAMPLE: &str = "Target creature gains trample until end of turn.";

#[test]
fn floodgate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Floodgate", &["Defender"], &["Creature"], &["Wall"], FLOODGATE);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Floodgate gets the keyword `spell_text` grants. Returns its zone.
fn floodgate_after(spell_text: &str) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gate = scenario
        .add_creature_from_oracle(P0, "Floodgate", 0, 5, FLOODGATE)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Grant", true, spell_text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(gate).resolve();
    answer_prompts(&mut runner);
    runner.state().objects[&gate].zone
}

/// CR 603.8: gaining flying makes it sacrifice itself.
#[test]
fn floodgate_sacrifices_itself_when_it_gains_flying() {
    assert_eq!(floodgate_after(GIVE_FLYING), Zone::Graveyard);
}

/// Control: another keyword leaves it alone.
#[test]
fn floodgate_stays_with_another_keyword() {
    assert_eq!(floodgate_after(GIVE_TRAMPLE), Zone::Battlefield);
}
