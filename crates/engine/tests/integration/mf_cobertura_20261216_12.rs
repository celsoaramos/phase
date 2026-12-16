//! Cartas da fila de cobertura do motor (rodada H, 12h UTC de 16/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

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

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

// ---------------------------------------------------------------------------
// Chandra, Fire of Kaladesh — "If Chandra has dealt 3 or more damage this
// turn, exile her, then return her to the battlefield transformed …"
// (CR 120.1 + CR 603.4 + CR 201.5).
// ---------------------------------------------------------------------------

const CHANDRA: &str = "Whenever you cast a red spell, untap Chandra.\n{T}: Chandra deals 1 damage to target player or planeswalker. If Chandra has dealt 3 or more damage this turn, exile her, then return her to the battlefield transformed under her owner's control.";

#[test]
fn chandra_fire_of_kaladesh_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Chandra, Fire of Kaladesh",
        &[],
        &["Creature"],
        &["Human", "Shaman"],
        CHANDRA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ativa a habilidade de {T} da Chandra três vezes no mesmo turno (desvirando-a
/// entre uma e outra) e devolve a encarnação dela depois de cada ativação.
fn chandra_incarnations() -> Vec<u64> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chandra = scenario
        .add_creature_from_oracle(P0, "Chandra, Fire of Kaladesh", 2, 2, CHANDRA)
        .id();
    let mut runner = scenario.build();
    attach_roaring_flame(&mut runner, chandra);
    let mut seen = Vec::new();
    for _ in 0..3 {
        runner.state_mut().objects.get_mut(&chandra).unwrap().tapped = false;
        runner
            .act(GameAction::ActivateAbility {
                source_id: chandra,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activate Chandra");
        answer_prompts(&mut runner);
        seen.push(runner.state().objects[&chandra].incarnation);
    }
    let obj = &runner.state().objects[&chandra];
    assert_eq!(obj.zone, Zone::Battlefield, "Chandra volta ao campo");
    assert!(obj.transformed, "Chandra volta transformada");
    assert_eq!(obj.name, "Chandra, Roaring Flame");
    seen
}

/// O verso planeswalker da Chandra (a carta de teste vem só com a frente).
fn attach_roaring_flame(runner: &mut GameRunner, chandra: ObjectId) {
    use engine::game::game_object::BackFaceData;
    use engine::types::card::LayoutKind;
    use engine::types::card_type::{CardType, CoreType};
    use engine::types::mana::ManaColor;
    runner.state_mut().objects.get_mut(&chandra).unwrap().back_face = Some(BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Chandra, Roaring Flame".to_string(),
        power: None,
        toughness: None,
        loyalty: Some(4),
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types: vec![CoreType::Planeswalker],
            subtypes: vec!["Chandra".to_string()],
        },
        mana_cost: ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![ManaColor::Red],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: Some(LayoutKind::Transform),
        parse_warnings: vec![],
    });
}

#[test]
fn chandra_leaves_and_returns_only_after_the_third_damage() {
    let seen = chandra_incarnations();
    assert_eq!(seen[0], seen[1], "1 e 2 de dano: Chandra fica: {seen:?}");
    assert_ne!(
        seen[1], seen[2],
        "3 de dano: Chandra é exilada e volta (objeto novo): {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// Skull Raid — "If fewer than two cards were discarded this way, you draw
// cards equal to the difference." (CR 608.2c)
// ---------------------------------------------------------------------------

const SKULL_RAID: &str = "Target opponent discards two cards. If fewer than two cards were discarded this way, you draw cards equal to the difference.";

#[test]
fn skull_raid_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Skull Raid", &[], &["Sorcery"], &[], SKULL_RAID);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Skull Raid com `opponent_hand` cartas na mão de P1. Devolve
/// quantas cartas P0 comprou.
fn skull_raid_draws(opponent_hand: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..opponent_hand {
        scenario.add_card_to_hand(P1, &format!("Opp Card {i}"));
    }
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Library {i}"));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Skull Raid", false, SKULL_RAID)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let before = hand_size(&runner, P0) - 1;
    assert!(try_cast(&mut runner, spell), "cast Skull Raid");
    answer_prompts(&mut runner);
    hand_size(&runner, P0) - before
}

#[test]
fn skull_raid_draws_the_difference_when_the_opponent_discards_one() {
    assert_eq!(skull_raid_draws(1), 1);
    assert_eq!(skull_raid_draws(0), 2);
}

#[test]
fn skull_raid_draws_nothing_when_two_cards_were_discarded() {
    assert_eq!(skull_raid_draws(3), 0);
}

// ---------------------------------------------------------------------------
// "If you would lose the game, instead …" (CR 104.3 + CR 614.1a) — the
// replacement is a stub in the engine, so coverage must report it.
// ---------------------------------------------------------------------------

#[test]
fn lose_the_game_replacement_is_reported_as_a_gap() {
    let gaps = gaps_with_subtypes(
        "Lich's Mirror",
        &[],
        &["Artifact"],
        &[],
        "If you would lose the game, instead shuffle your hand, your graveyard, and all permanents you own into your library, then draw seven cards and your life total becomes 20.",
    );
    assert!(
        gaps.iter().any(|g| g == "Replacement:game_end_stub"),
        "gaps: {gaps:?}"
    );
}

#[test]
fn ordinary_replacement_is_not_reported_as_game_end_gap() {
    let gaps = gaps_with_subtypes(
        "Test Shield",
        &[],
        &["Enchantment"],
        &[],
        "If a source would deal damage to you, prevent 1 of that damage.",
    );
    assert!(
        !gaps.iter().any(|g| g == "Replacement:game_end_stub"),
        "gaps: {gaps:?}"
    );
}
