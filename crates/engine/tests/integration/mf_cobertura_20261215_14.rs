//! Cartas da fila de cobertura do motor (rodada das 14h UTC de 15/12/2026,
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
// Inquisitor's Snare — "Prevent all damage target attacking or blocking
// creature would deal this turn. If that creature is black or red, destroy
// it." (CR 609.7a + CR 615.2)
// ---------------------------------------------------------------------------

const INQUISITORS_SNARE: &str = "Prevent all damage target attacking or blocking creature would deal this turn. If that creature is black or red, destroy it.";

#[test]
fn inquisitors_snare_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Inquisitor's Snare", &[], &["Instant"], &[], INQUISITORS_SNARE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 ataca com duas criaturas 3/3 (a primeira com a cor dada) e conjura a
/// Snare na primeira. Devolve (vida de P1 depois do dano, zona da primeira).
fn snare_attack(color: engine::types::mana::ManaColor) -> (i32, Zone) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let snared = scenario
        .add_creature_from_oracle(P0, "Snared Beast", 3, 3, "")
        .with_color(vec![color])
        .id();
    let other = scenario.add_creature_from_oracle(P0, "Other Beast", 3, 3, "").id();
    let snare = scenario
        .add_spell_to_hand_from_oracle(P0, "Inquisitor's Snare", true, INQUISITORS_SNARE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![
                (snared, AttackTarget::Player(P1)),
                (other, AttackTarget::Player(P1)),
            ],
            bands: vec![],
        })
        .expect("declare");
    runner.cast(snare).target_object(snared).commit();
    runner.resolve_top();
    for _ in 0..20 {
        if matches!(runner.state().phase, Phase::EndCombat | Phase::PostCombatMain) {
            break;
        }
        if matches!(runner.state().waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("no blocks");
        } else {
            runner.act(GameAction::PassPriority).expect("pass");
        }
    }
    (runner.state().players[1].life, zone_of(&runner, snared))
}

#[test]
fn inquisitors_snare_prevents_the_targets_damage_only() {
    use engine::types::mana::ManaColor;
    let (life, zone) = snare_attack(ManaColor::Green);
    // Só a outra criatura causa dano: 20 − 3.
    assert_eq!(life, 17);
    assert_eq!(zone, Zone::Battlefield, "verde não é destruída");
}

#[test]
fn inquisitors_snare_destroys_a_red_target() {
    use engine::types::mana::ManaColor;
    let (life, zone) = snare_attack(ManaColor::Red);
    assert_eq!(life, 17);
    assert_eq!(zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Gideon of the Trials — "[+1]: Until your next turn, prevent all damage target
// permanent would deal." (CR 609.7a)
// ---------------------------------------------------------------------------

const GIDEON_PLUS: &str = "[+1]: Until your next turn, prevent all damage target permanent would deal.";

#[test]
fn gideon_of_the_trials_plus_one_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Gideon of the Trials",
        &[],
        &["Legendary", "Planeswalker"],
        &["Gideon"],
        GIDEON_PLUS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn gideon_of_the_trials_plus_one_stops_the_targets_damage() {
    let pinger_text = "{T}: This creature deals 1 damage to any target.";
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gideon = scenario
        .add_planeswalker_from_oracle(P0, "Gideon of the Trials", "Gideon", 3, GIDEON_PLUS)
        .id();
    let stopped = scenario.add_creature_from_oracle(P0, "Pinger A", 1, 1, pinger_text).id();
    let free = scenario.add_creature_from_oracle(P0, "Pinger B", 1, 1, pinger_text).id();
    let mut runner = scenario.build();
    runner.activate(gideon, 0).target_object(stopped).resolve();
    // Os dois pingers mandam 1 de dano em P1.
    for pinger in [stopped, free] {
        runner.activate(pinger, 0).target_player(P1).resolve();
    }
    // Só o pinger livre causa dano (controle); o alvo do Gideon causa 0.
    assert_eq!(runner.state().players[1].life, 19);
}
