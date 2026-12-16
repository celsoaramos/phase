//! Cartas da fila de cobertura do motor (rodada agendada das 16h UTC de
//! 16/12/2026). Cada carta tem um teste que a JOGA e o caso de controle.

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

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn choose_object_target(runner: &mut GameRunner, target: ObjectId) {
    for _ in 0..12 {
        match runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(target)),
                    })
                    .expect("choose the target");
            }
            _ => break,
        }
    }
}

// ---------------------------------------------------------------------------
// Cartas que a triagem achou jogando no motor publicado: teste que as joga.
// ---------------------------------------------------------------------------

const WARRIORS_BLADES: &str = "When this Equipment enters, it deals 3 damage to any target and you gain 3 life.\nEquipped creature gets +2/+1.\nEquip {3}. This ability costs {1} less to activate for each +1/+1 counter on the creature it targets.";

#[test]
fn warriors_blades_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Warrior's Blades",
        &[],
        &["Artifact"],
        &["Equipment"],
        WARRIORS_BLADES,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Warrior's Blades e mira uma criatura de P1 com a resistência
/// dada. Devolve (zona da criatura, vida de P0).
fn warriors_blades(toughness: i32) -> (Zone, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Bladed", 1, toughness).id();
    let blades = scenario
        .add_artifact_to_hand_from_oracle(P0, "Warrior's Blades", WARRIORS_BLADES)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(blades)
        .target_object(victim)
        .try_resolve()
        .expect("resolve Warrior's Blades");
    answer_prompts(&mut runner);
    (zone_of(&runner, victim), runner.life(P0))
}

#[test]
fn warriors_blades_kills_a_three_toughness_creature_and_gains_three() {
    assert_eq!(warriors_blades(3), (Zone::Graveyard, 23));
}

#[test]
fn warriors_blades_does_not_kill_a_four_toughness_creature() {
    assert_eq!(warriors_blades(4), (Zone::Battlefield, 23));
}

const DIABOLIC_SERVITUDE: &str = "When this enchantment enters, return target creature card from your graveyard to the battlefield.\nWhen the creature put onto the battlefield with this enchantment dies, exile it and return this enchantment to its owner's hand.\nWhen this enchantment leaves the battlefield, exile the creature put onto the battlefield with this enchantment.";

#[test]
fn diabolic_servitude_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Diabolic Servitude",
        &[],
        &["Enchantment"],
        &[],
        DIABOLIC_SERVITUDE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn diabolic_servitude_returns_the_creature_card_from_the_graveyard() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dead = scenario.add_creature_to_graveyard(P0, "Servant", 2, 2).id();
    let land = scenario.add_land_to_graveyard(P0, "Old Land").id();
    let servitude = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Diabolic Servitude", DIABOLIC_SERVITUDE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(servitude)
        .try_resolve()
        .expect("resolve Diabolic Servitude");
    choose_object_target(&mut runner, dead);
    answer_prompts(&mut runner);
    assert_eq!(
        zone_of(&runner, dead),
        Zone::Battlefield,
        "a criatura volta"
    );
    assert_eq!(runner.state().objects[&dead].controller, P0);
    // Controle: a carta que não é criatura fica no cemitério.
    assert_eq!(zone_of(&runner, land), Zone::Graveyard, "o terreno fica");
}

const SEE_THE_TRUTH: &str = "Look at the top three cards of your library. Put one of those cards into your hand and the rest on the bottom of your library in any order. If this spell was cast from anywhere other than your hand, put each of those cards into your hand instead.";

#[test]
fn see_the_truth_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("See the Truth", &[], &["Sorcery"], &[], SEE_THE_TRUTH);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Conjurada da mão, See the Truth põe UMA das três cartas na mão; as outras
/// duas vão para o fundo (não as três, que é o caso de fora da mão).
#[test]
fn see_the_truth_from_hand_keeps_only_one_card() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut top = Vec::new();
    for i in 0..4 {
        top.push(scenario.add_card_to_library_top(P0, &format!("Truth {i}")));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "See the Truth", false, SEE_THE_TRUTH)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    runner
        .cast(spell)
        .try_resolve()
        .expect("resolve See the Truth");
    answer_prompts(&mut runner);
    let looked: Vec<ObjectId> = top[1..].to_vec(); // as três do topo
    let in_hand = looked
        .iter()
        .filter(|id| zone_of(&runner, **id) == Zone::Hand)
        .count();
    assert_eq!(in_hand, 1, "uma das três vai para a mão");
    // A mão perdeu See the Truth e ganhou uma carta.
    assert_eq!(runner.state().players[0].hand.len(), hand_before);
    // Controle: a quarta carta (fora das três do topo) segue no grimório.
    assert_eq!(zone_of(&runner, top[0]), Zone::Library);
    let library = &runner.state().players[0].library;
    let rest: Vec<&ObjectId> = looked
        .iter()
        .filter(|id| zone_of(&runner, **id) == Zone::Library)
        .collect();
    assert_eq!(rest.len(), 2);
    for id in rest {
        let pos = library.iter().position(|x| x == id).unwrap();
        let top_pos = library.iter().position(|x| *x == top[0]).unwrap();
        assert!(
            (pos as i64 - top_pos as i64).abs() > 0,
            "as outras duas foram para o fundo"
        );
    }
}

const FEALTY_TO_THE_REALM: &str = "Enchant creature\nWhen this Aura enters, you become the monarch.\nThe monarch controls enchanted creature.\nEnchanted creature attacks each combat if able and can't attack you.";

#[test]
fn fealty_to_the_realm_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Fealty to the Realm",
        &[],
        &["Enchantment"],
        &["Aura"],
        FEALTY_TO_THE_REALM,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn fealty_to_the_realm_makes_the_caster_monarch_and_steals_the_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Subject", 3, 3).id();
    let other = scenario.add_creature(P1, "Bystander", 2, 2).id();
    let aura = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Fealty to the Realm", FEALTY_TO_THE_REALM)
        .with_subtypes(vec!["Aura"])
        .with_keyword(Keyword::Enchant(
            engine::types::ability::TargetFilter::Typed(
                engine::types::ability::TypedFilter::creature(),
            ),
        ))
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert_eq!(runner.state().monarch, None);
    assert!(try_cast(&mut runner, aura), "announce the Aura");
    choose_object_target(&mut runner, victim);
    answer_prompts(&mut runner);
    assert_eq!(
        zone_of(&runner, aura),
        Zone::Battlefield,
        "a Aura fica no campo"
    );
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(
        runner.state().monarch,
        Some(P0),
        "quem conjurou vira o monarca"
    );
    assert_eq!(
        runner.state().objects[&victim].controller,
        P0,
        "o monarca controla"
    );
    // Controle: a criatura sem a Aura segue com o dono.
    assert_eq!(runner.state().objects[&other].controller, P1);
}

const DESTROY_CREATURE: &str = "Destroy target creature.";

const UMBRA_MYSTIC: &str = "Auras attached to permanents you control have umbra armor. (If an enchanted permanent you control would be destroyed, instead remove all damage from it and destroy an Aura attached to it.)";

#[test]
fn umbra_mystic_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Umbra Mystic",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
        UMBRA_MYSTIC,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla Umbra Mystic e uma criatura (com ou sem Aura); P1 destrói a
/// criatura. Devolve (zona da criatura, zona da Aura se houver).
fn umbra_mystic(with_aura: bool) -> (Zone, Option<Zone>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Umbra Mystic", 2, 2, UMBRA_MYSTIC);
    let host = scenario.add_creature(P0, "Host", 2, 2).id();
    let aura = with_aura.then(|| {
        scenario
            .add_enchantment_from_oracle(P0, "Plain Aura", "Enchant creature")
            .with_subtypes(vec!["Aura"])
            .id()
    });
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P1, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if let Some(aura) = aura {
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
        engine::game::layers::evaluate_layers(runner.state_mut());
    }
    runner.act(GameAction::PassPriority).expect("P0 passes");
    runner
        .cast(destroy)
        .target_object(host)
        .try_resolve()
        .expect("resolve the destroy spell");
    answer_prompts(&mut runner);
    (zone_of(&runner, host), aura.map(|a| zone_of(&runner, a)))
}

#[test]
fn umbra_mystic_saves_the_enchanted_creature_and_destroys_the_aura() {
    assert_eq!(
        umbra_mystic(true),
        (Zone::Battlefield, Some(Zone::Graveyard))
    );
}

#[test]
fn umbra_mystic_does_not_save_a_creature_without_aura() {
    assert_eq!(umbra_mystic(false), (Zone::Graveyard, None));
}

const SUPPER_FOR_SPIDERS: &str = "Put onto the battlefield under your control all creature cards in your opponents' graveyards that were put there from the battlefield this turn. They are Food artifacts with \"{2}, {T}, Sacrifice this artifact: You gain 3 life.\" (They lose all other types and subtypes.)";

#[test]
fn supper_for_spiders_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Supper for Spiders",
        &[],
        &["Instant"],
        &[],
        SUPPER_FOR_SPIDERS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 destrói uma criatura de P1 neste turno e conjura Supper for Spiders.
/// A criatura que morreu agora volta para P0 como Comida (artefato, não
/// criatura); a que já estava no cemitério antes fica lá.
#[test]
fn supper_for_spiders_takes_only_what_died_this_turn_as_food() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Fresh Corpse", 3, 3).id();
    let old = scenario
        .add_creature_to_graveyard(P1, "Old Corpse", 2, 2)
        .id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let supper = scenario
        .add_spell_to_hand_from_oracle(P0, "Supper for Spiders", true, SUPPER_FOR_SPIDERS)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(destroy)
        .target_object(victim)
        .try_resolve()
        .expect("resolve the destroy spell");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, victim), Zone::Graveyard);
    runner
        .cast(supper)
        .try_resolve()
        .expect("resolve Supper for Spiders");
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    let food = &state.objects[&victim];
    assert_eq!(
        food.zone,
        Zone::Battlefield,
        "a criatura desta rodada volta"
    );
    assert_eq!(food.controller, P0);
    assert!(
        food.card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Artifact),
        "vira artefato: {:?}",
        food.card_types
    );
    assert!(
        !food
            .card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Creature),
        "deixa de ser criatura: {:?}",
        food.card_types
    );
    assert!(food.card_types.subtypes.iter().any(|s| s == "Food"));
    // Controle: a que já estava no cemitério no começo do turno fica lá.
    assert_eq!(state.objects[&old].zone, Zone::Graveyard);
}
