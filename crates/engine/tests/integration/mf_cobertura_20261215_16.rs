//! Cartas da fila de cobertura do motor (rodada das 16h UTC de 15/12/2026,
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
// Karfell Harbinger — "{T}: Add {U}. Spend this mana only to foretell a card
// from your hand or cast an instant or sorcery spell." (CR 106.6 + CR 116.2h)
// ---------------------------------------------------------------------------

const KARFELL_HARBINGER: &str = "{T}: Add {U}. Spend this mana only to foretell a card from your hand or cast an instant or sorcery spell.";
const CREATURE_ONLY_MANA: &str = "{T}: Add {U}. Spend this mana only to cast creature spells.";

#[test]
fn karfell_harbinger_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Karfell Harbinger",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
        KARFELL_HARBINGER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 só tem duas criaturas que geram {U} com o texto dado. Devolve
/// (o foretell está disponível, a mágica instantânea {U}{U} sai, a criatura
/// {U}{U} sai) — cada uma testada numa mesa nova.
fn spend_with(mana_text: &str) -> (bool, bool, bool) {
    let uu = ManaCost::Cost {
        shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
        generic: 0,
    };
    let build = |what: u8| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for name in ["Mana Wizard A", "Mana Wizard B"] {
            scenario.add_creature_from_oracle(P0, name, 1, 1, mana_text);
        }
        let card = match what {
            0 => scenario
                .add_spell_to_hand(P0, "Foretold Lesson", false)
                .with_mana_cost(ManaCost::generic(7))
                .with_keyword(Keyword::Foretell(ManaCost::generic(1)))
                .id(),
            1 => scenario
                .add_spell_to_hand_from_oracle(P0, "Quick Insight", true, "You gain 1 life.")
                .with_mana_cost(uu.clone())
                .id(),
            _ => scenario
                .add_creature_to_hand_from_oracle(P0, "Blue Bear", 2, 2, "")
                .with_mana_cost(uu.clone())
                .id(),
        };
        (scenario.build(), card)
    };
    let (runner, card) = build(0);
    let foretell = engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::Foretell { object_id, .. } if *object_id == card));
    let (mut runner, card) = build(1);
    let instant = try_cast(&mut runner, card);
    let (mut runner, card) = build(2);
    let creature = try_cast(&mut runner, card);
    (foretell, instant, creature)
}

#[test]
fn karfell_harbinger_mana_pays_foretell_and_instants_but_not_creatures() {
    assert_eq!(spend_with(KARFELL_HARBINGER), (true, true, false));
}

#[test]
fn creature_only_mana_does_not_pay_foretell() {
    // Controle: a restrição de criatura não abre o foretell nem a instantânea.
    assert_eq!(spend_with(CREATURE_ONLY_MANA), (false, false, true));
}

// ---------------------------------------------------------------------------
// Unblinking Observer — "{T}: Add {U}. Spend this mana only to pay a disturb
// cost or cast an instant or sorcery spell." (CR 106.6 + CR 702.146a)
// ---------------------------------------------------------------------------

const UNBLINKING_OBSERVER: &str =
    "{T}: Add {U}. Spend this mana only to pay a disturb cost or cast an instant or sorcery spell.";

#[test]
fn unblinking_observer_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Unblinking Observer",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
        UNBLINKING_OBSERVER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem o Observer e uma Planície. Lunarch Veteran (perturbar {1}{W}) está no
/// cemitério e uma criatura {1}{W} na mão. Devolve (perturbar saiu, a criatura
/// da mão saiu), cada um numa mesa nova.
fn unblinking_pays() -> Option<(bool, bool)> {
    use engine::game::scenario_db::GameScenarioDbExt;
    let db = crate::support::shared_card_db()?;
    let build = || {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(P0, "Unblinking Observer", 1, 3, UNBLINKING_OBSERVER);
        scenario.add_basic_land(P0, engine::types::mana::ManaColor::White);
        let veteran = scenario.add_real_card(P0, "Lunarch Veteran", Zone::Graveyard, db);
        let knight = scenario
            .add_creature_to_hand_from_oracle(P0, "White Knight", 2, 2, "")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::White],
                generic: 1,
            })
            .id();
        (scenario.build(), veteran, knight)
    };
    let (mut runner, veteran, _) = build();
    let attempt = runner
        .cast(veteran)
        .casting_variant(engine::types::game_state::CastingVariant::Disturb)
        .try_resolve();
    let disturbed = attempt.is_ok() && runner.state().objects[&veteran].zone == Zone::Battlefield;
    let (mut runner, _, knight) = build();
    let knight_cast = try_cast(&mut runner, knight);
    Some((disturbed, knight_cast))
}

#[test]
fn unblinking_observer_mana_pays_disturb_but_not_a_creature() {
    let Some(result) = unblinking_pays() else {
        return;
    };
    assert_eq!(result, (true, false));
}

// ---------------------------------------------------------------------------
// So Tiny — "Enchanted creature gets -2/-0. It gets -6/-0 instead as long as
// its controller has seven or more cards in their graveyard." (CR 613.4c)
// ---------------------------------------------------------------------------

const SO_TINY: &str = "Flash\nEnchant creature\nEnchanted creature gets -2/-0. It gets -6/-0 instead as long as its controller has seven or more cards in their graveyard.";

#[test]
fn so_tiny_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "So Tiny",
        &["Flash", "Enchant"],
        &["Enchantment"],
        &["Aura"],
        SO_TINY,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla So Tiny presa a uma criatura 8/4 de P1. P1 tem `theirs` cartas
/// no cemitério e P0 tem `mine`. Devolve o poder da criatura.
fn so_tiny_power(theirs: usize, mine: usize) -> i32 {
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P1, "Big Target", 8, 4).id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "So Tiny", SO_TINY)
        .id();
    for i in 0..theirs {
        scenario.add_creature_to_graveyard(P1, &format!("Their Dead {i}"), 1, 1);
    }
    for i in 0..mine {
        scenario.add_creature_to_graveyard(P0, &format!("My Dead {i}"), 1, 1);
    }
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(host));
    state.objects.get_mut(&host).unwrap().attachments.push(aura);
    state.layers_dirty.mark_full();
    engine::game::layers::flush_layers(runner.state_mut());
    runner.state().objects[&host].power.unwrap()
}

#[test]
fn so_tiny_gives_minus_six_when_the_creatures_controller_has_seven_in_graveyard() {
    assert_eq!(so_tiny_power(7, 0), 2);
}

#[test]
fn so_tiny_gives_minus_two_with_six_cards_in_graveyard() {
    assert_eq!(so_tiny_power(6, 0), 6);
}

#[test]
fn so_tiny_reads_the_enchanted_creatures_controller_not_the_auras() {
    // Controle: é o cemitério de P1 (dono da criatura) que conta, não o de P0.
    assert_eq!(so_tiny_power(0, 7), 6);
}

// ---------------------------------------------------------------------------
// Reclaim the Wastes — "Search your library for a basic land card, reveal it,
// put it into your hand, then shuffle. If this spell was kicked, search your
// library for two basic land cards instead of one." (CR 614.15 + CR 702.33d)
// ---------------------------------------------------------------------------

const RECLAIM_THE_WASTES: &str = "Kicker {3} (You may pay an additional {3} as you cast this spell.)\nSearch your library for a basic land card, reveal it, put it into your hand, then shuffle. If this spell was kicked, search your library for two basic land cards instead of one.";

#[test]
fn reclaim_the_wastes_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Reclaim the Wastes",
        &["Kicker"],
        &["Sorcery"],
        &[],
        RECLAIM_THE_WASTES,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Conjura Reclaim the Wastes (kicker pago ou não) com quatro Florestas e três
/// Florestas básicas no grimório; escolhe o máximo na busca. Devolve quantos
/// terrenos básicos foram para a mão e quantas buscas houve.
fn reclaim_lands_to_hand(kick: bool) -> (usize, usize) {
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let spell = scenario
        .add_spell_to_hand(P0, "Reclaim the Wastes", false)
        .from_oracle_text_with_keywords(&["Kicker"], RECLAIM_THE_WASTES)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 0,
        })
        .id();
    let mut lands = Vec::new();
    for i in 0..3 {
        let id = scenario
            .add_land_to_library_top(P0, &format!("Forest {i}"))
            .with_subtypes(vec!["Forest"])
            .id();
        lands.push(id);
    }
    let mut runner = scenario.build();
    for id in &lands {
        let obj = runner.state_mut().objects.get_mut(id).unwrap();
        obj.card_types
            .supertypes
            .push(engine::types::card_type::Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Reclaim the Wastes");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::OptionalCostChoice { .. }
    ) {
        runner
            .act(GameAction::DecideOptionalCost {
                index: usize::from(!kick),
            })
            .expect("decide kicker");
    }
    runner.resolve_top();
    let mut searches = 0;
    for _ in 0..4 {
        let WaitingFor::SearchChoice { cards, count, .. } = runner.state().waiting_for.clone()
        else {
            break;
        };
        searches += 1;
        let pick: Vec<_> = cards.into_iter().take(count).collect();
        runner
            .act(GameAction::SelectCards { cards: pick })
            .expect("pick lands");
    }
    let in_hand = lands
        .iter()
        .filter(|id| runner.state().objects[*id].zone == Zone::Hand)
        .count();
    (in_hand, searches)
}

#[test]
fn reclaim_the_wastes_kicked_finds_two_basic_lands_in_one_search() {
    assert_eq!(reclaim_lands_to_hand(true), (2, 1));
}

#[test]
fn reclaim_the_wastes_unkicked_finds_one_basic_land() {
    assert_eq!(reclaim_lands_to_hand(false), (1, 1));
}
