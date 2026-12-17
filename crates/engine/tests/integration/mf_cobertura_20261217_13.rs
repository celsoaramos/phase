//! Cartas da fila de cobertura do motor (rodada J, 17/12/2026, sessão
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

// ---------------------------------------------------------------------------
// Melira, Sylvok Outcast — "You can't get poison counters." (CR 122.1 +
// CR 614.17). The other two lines already played.
// ---------------------------------------------------------------------------

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

// ---------------------------------------------------------------------------
// Turn the Tables — "All combat damage that would be dealt to you this turn is
// dealt to target attacking creature instead." (CR 614.9 + CR 611.2a)
// ---------------------------------------------------------------------------


// ---------------------------------------------------------------------------
// Consuming Blob
// ---------------------------------------------------------------------------

const CONSUMING_BLOB: &str = "Consuming Blob's power is equal to the number of card types among cards in your graveyard and its toughness is equal to that number plus 1.\nAt the beginning of your end step, create a green Ooze creature token with \"This token's power is equal to the number of card types among cards in your graveyard and its toughness is equal to that number plus 1.\"";

#[test]
fn consuming_blob_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("Consuming Blob", &[], &["Creature"], &["Ooze"], CONSUMING_BLOB),
        Vec::<String>::new()
    );
}

/// The Ooze token's power and toughness at the end step, with a land and an
/// instant in the graveyard or with it empty.
fn blob_token_pt(graveyard: bool) -> (i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Consuming Blob", 0, 1, CONSUMING_BLOB);
    if graveyard {
        scenario.add_land_to_graveyard(P0, "Forest");
        scenario.add_spell_to_graveyard(P0, "Shock", true);
    }
    let mut runner = scenario.build();
    runner.advance_to_end_step();
    if format!("{:?}", runner.state().waiting_for).starts_with("DeclareAttackers") {
        runner.declare_attackers(&[]).expect("no attack");
        runner.advance_to_end_step();
    }
    assert_eq!(runner.state().phase, Phase::End, "reach guard: the end step");
    runner.advance_until_stack_empty();
    let token = runner
        .state()
        .objects
        .values()
        .find(|o| o.zone == Zone::Battlefield && o.name == "Ooze")
        .expect("the Ooze token was created");
    (token.power.unwrap_or_default(), token.toughness.unwrap_or_default())
}

/// CR 604.3: the token's power is the number of card types in your
/// graveyard and its toughness that number plus 1.
#[test]
fn consuming_blob_token_counts_card_types_in_the_graveyard() {
    assert_eq!(blob_token_pt(true), (2, 3), "land + instant = 2 types");
}

#[test]
fn consuming_blob_token_with_an_empty_graveyard_is_a_zero_one() {
    assert_eq!(blob_token_pt(false), (0, 1));
}

const BURN_AT_THE_STAKE: &str = "As an additional cost to cast this spell, tap any number of untapped creatures you control.\nBurn at the Stake deals damage to any target equal to three times the number of creatures tapped this way.";

const EXPLOSIVE_SINGULARITY: &str = "As an additional cost to cast this spell, you may tap any number of untapped creatures you control. This spell costs {1} less to cast for each creature tapped this way.\nExplosive Singularity deals 10 damage to any target.";

/// CR 601.2h: the cast payment never pays a spell's "tap any number of
/// untapped creatures you control" additional cost, so the coverage report
/// names the gap instead of calling these spells supported.
#[test]
fn unpaid_spell_tap_cost_is_a_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes("Burn at the Stake", &[], &["Sorcery"], &[], BURN_AT_THE_STAKE),
        vec!["Cost:spell_tap_effect_cost_unpaid".to_string()]
    );
    assert_eq!(
        gaps_with_subtypes("Explosive Singularity", &[], &["Sorcery"], &[], EXPLOSIVE_SINGULARITY),
        vec!["Cost:spell_tap_effect_cost_unpaid".to_string()]
    );
}

/// Control: a spell that taps creatures as an EFFECT (not a cost) stays
/// supported, and so does the counted "tapped this way" amount.
#[test]
fn tapping_as_an_effect_is_still_supported() {
    assert_eq!(
        gaps_with_subtypes(
            "Harmony of Nature",
            &[],
            &["Sorcery"],
            &[],
            "Tap any number of untapped creatures you control. You gain 4 life for each creature tapped this way."
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// Irencrag Feat
// ---------------------------------------------------------------------------

const IRENCRAG_FEAT: &str = "Add seven {R}. You can cast only one more spell this turn.";

#[test]
fn irencrag_feat_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("Irencrag Feat", &[], &["Sorcery"], &[], IRENCRAG_FEAT),
        Vec::<String>::new()
    );
}

/// Whether the first and the second spell cast after Irencrag Feat (or with
/// no Feat at all) are accepted.
fn casts_after_feat(feat: bool) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let feat_id = scenario
        .add_spell_to_hand_from_oracle(P0, "Irencrag Feat", false, IRENCRAG_FEAT)
        .with_mana_cost(free())
        .id();
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "Sift A", true, "You gain 1 life.")
        .with_mana_cost(free())
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Sift B", true, "You gain 1 life.")
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if feat {
        assert!(try_cast(&mut runner, feat_id), "Irencrag Feat is cast");
        runner.advance_until_stack_empty();
    }
    let first_ok = try_cast(&mut runner, first);
    runner.advance_until_stack_empty();
    let second_ok = try_cast(&mut runner, second);
    (first_ok, second_ok)
}

/// CR 101.2: after Irencrag Feat resolves, one more spell can be cast this
/// turn and the next one can't.
#[test]
fn irencrag_feat_allows_exactly_one_more_spell() {
    assert_eq!(casts_after_feat(true), (true, false));
}

#[test]
fn without_irencrag_feat_both_spells_are_cast() {
    assert_eq!(casts_after_feat(false), (true, true));
}

// ---------------------------------------------------------------------------
// The Akroan War — chapter II
// ---------------------------------------------------------------------------

const THE_AKROAN_WAR: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Gain control of target creature for as long as this Saga remains on the battlefield.\nII — Until your next turn, creatures your opponents control attack each combat if able.\nIII — Each tapped creature deals damage to itself equal to its power.";
const AKROAN_WAR_II: &str = "Until your next turn, creatures your opponents control attack each combat if able.";

#[test]
fn the_akroan_war_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("The Akroan War", &[], &["Enchantment"], &["Saga"], THE_AKROAN_WAR),
        Vec::<String>::new()
    );
}

/// Whether the opponent may skip attacking on their turn after P0's chapter
/// II effect (or with no effect at all).
fn opponent_may_skip_attack(effect: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P1, "Opponent Bear", 2, 2);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Akroan War II", true, AKROAN_WAR_II)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    if effect {
        assert!(try_cast(&mut runner, spell), "the chapter text is cast");
        runner.advance_until_stack_empty();
    }
    runner.advance_to_combat();
    assert!(
        format!("{:?}", runner.state().waiting_for).starts_with("DeclareAttackers"),
        "reach guard: P1 declares attackers, got {:?}",
        runner.state().waiting_for
    );
    runner.declare_attackers(&[]).is_ok()
}

/// CR 508.1d: under chapter II the opponent's creature must attack.
#[test]
fn akroan_war_chapter_two_forces_the_opponents_creatures_to_attack() {
    assert!(!opponent_may_skip_attack(true));
}

#[test]
fn without_the_chapter_the_opponent_may_skip_attacking() {
    assert!(opponent_may_skip_attack(false));
}

// ---------------------------------------------------------------------------
// Cone of Cold — "Until your next turn, creatures your opponents control
// enter tapped."
// ---------------------------------------------------------------------------

const CONE_OF_COLD: &str = "Roll a d20.\n1—9 | Tap all creatures your opponents control.\n10—19 | Tap all creatures your opponents control. Those creatures don't untap during their controllers' next untap steps.\n20 | Tap all creatures your opponents control. Those creatures don't untap during their controllers' next untap steps. Until your next turn, creatures your opponents control enter tapped.";
const ENTER_TAPPED_UNTIL_NEXT_TURN: &str = "Until your next turn, creatures your opponents control enter tapped.";

#[test]
fn cone_of_cold_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("Cone of Cold", &[], &["Sorcery"], &[], CONE_OF_COLD),
        Vec::<String>::new()
    );
}

/// (P0's Saproling tapped, P1's Saproling tapped) after each player creates
/// one, with or without the 20 result's enter-tapped effect.
fn saprolings_tapped(effect: bool) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let freeze = scenario
        .add_spell_to_hand_from_oracle(P0, "Cone Twenty", true, ENTER_TAPPED_UNTIL_NEXT_TURN)
        .with_mana_cost(free())
        .id();
    let tokens = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Spore Burst",
            true,
            "Each player creates a 1/1 green Saproling creature token.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if effect {
        assert!(try_cast(&mut runner, freeze), "the 20 result is cast");
        runner.advance_until_stack_empty();
        assert!(
            format!("{:?}", runner.state()).contains("UntilPlayerNextTurn"),
            "the replacement lasts until P0's next turn, not end of turn"
        );
    }
    assert!(try_cast(&mut runner, tokens));
    runner.advance_until_stack_empty();
    let tapped = |owner| {
        runner
            .state()
            .objects
            .values()
            .find(|o| o.zone == Zone::Battlefield && o.name == "Saproling" && o.controller == owner)
            .expect("each player has a Saproling")
            .tapped
    };
    (tapped(P0), tapped(P1))
}

/// CR 614.1d: the opponent's creature enters tapped; the caster's does not.
#[test]
fn cone_of_cold_twenty_taps_entering_opponent_creatures_only() {
    assert_eq!(saprolings_tapped(true), (false, true));
}

#[test]
fn without_the_effect_both_creatures_enter_untapped() {
    assert_eq!(saprolings_tapped(false), (false, false));
}
