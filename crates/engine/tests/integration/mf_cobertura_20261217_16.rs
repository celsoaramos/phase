//! Cartas da fila de cobertura do motor (rodada das 16h UTC de 17/12/2026).
//! A triagem achou estas cartas jogando no motor publicado: cada uma tem um
//! teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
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

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn to_end_step(runner: &mut GameRunner) {
    runner.advance_to_end_step();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        runner.declare_attackers(&[]).expect("no attack");
        runner.advance_to_end_step();
    }
    assert_eq!(
        runner.state().phase,
        Phase::End,
        "reach guard: the end step"
    );
    runner.advance_until_stack_empty();
}

fn pass_to_blockers(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass priority into the declare-blockers step");
    }
}

/// Answers prompts, choosing the action that names `id` whenever one exists
/// (a target choice), and the first legal action otherwise.
fn answer_naming(runner: &mut GameRunner, id: ObjectId) {
    let needle = format!("ObjectId({})", id.0);
    for _ in 0..24 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let named = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&needle))
            .cloned();
        let Some(action) = named.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..6 {
        answer_prompts(runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
}

fn counters_of(runner: &GameRunner, id: ObjectId, kind: CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Regenerations Restored
// ---------------------------------------------------------------------------

const REGENERATIONS_RESTORED: &str = "Vanishing 12 (This enchantment enters with twelve time counters on it. At the beginning of your upkeep, remove a time counter from it. When the last is removed, sacrifice it.)\nWhenever one or more time counters are removed from this enchantment, scry 1 and you gain 1 life. Then if this enchantment has no time counters on it, exile it. When you do, take an extra turn after this one.";

#[test]
fn regenerations_restored_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Regenerations Restored",
        &["Vanishing:12"],
        &["Enchantment"],
        &[],
        REGENERATIONS_RESTORED,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0's upkeep with `time` time counters on Regenerations Restored. Returns
/// (counters left, life gained, its zone, extra turns queued).
fn regenerations_restored(time: u32) -> (u32, i32, Zone, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.with_library_top(P0, &["Filler", "Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    let saga = scenario
        .add_creature(P0, "Regenerations Restored", 0, 0)
        .as_enchantment()
        .from_oracle_text_with_keywords(&["Vanishing"], REGENERATIONS_RESTORED)
        .id();
    scenario.with_counter(saga, CounterType::Time, time);
    let mut runner = scenario.build();
    let life = runner.state().players[0].life;
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    settle(&mut runner);
    let st = runner.state();
    let zone = st.objects.get(&saga).map(|o| o.zone).unwrap_or(Zone::Exile);
    let left = st
        .objects
        .get(&saga)
        .and_then(|o| o.counters.get(&CounterType::Time).copied())
        .unwrap_or(0);
    (left, st.players[0].life - life, zone, st.extra_turns.len())
}

/// CR 702.63a: the upkeep removes a time counter; the removal trigger
/// scries 1 and gains 1 life, and with counters left nothing else happens.
#[test]
fn regenerations_restored_removes_a_counter_and_gains_one_life() {
    assert_eq!(regenerations_restored(12), (11, 1, Zone::Battlefield, 0));
}

/// Control: removing the last counter takes it off the battlefield (exiled
/// for the extra turn or sacrificed by vanishing, by trigger order — the
/// ordered case is covered in `counter_removed_last_counter_threshold.rs`).
#[test]
fn regenerations_restored_last_counter_leaves_the_battlefield() {
    let (left, life, zone, _) = regenerations_restored(1);
    assert_eq!((left, life), (0, 1));
    assert_ne!(zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Angel's Trumpet
// ---------------------------------------------------------------------------

const ANGELS_TRUMPET: &str = "All creatures have vigilance.\nAt the beginning of each player's end step, tap all untapped creatures that player controls that didn't attack this turn. This artifact deals damage to the player equal to the number of creatures tapped this way.";

#[test]
fn angels_trumpet_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Angel's Trumpet", &[], &["Artifact"], &[], ANGELS_TRUMPET);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controls two creatures, none attacks; `pre_tapped` taps them before
/// the end step. Returns (P0's life lost, both tapped, vigilance granted).
fn angels_trumpet(pre_tapped: bool) -> (i32, bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Angel's Trumpet", ANGELS_TRUMPET);
    let a = scenario.add_creature(P0, "Bear A", 2, 2).id();
    let b = scenario.add_creature(P0, "Bear B", 2, 2).id();
    let mut runner = scenario.build();
    if pre_tapped {
        for id in [a, b] {
            runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
        }
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let vigilance = runner.state().objects[&a].has_keyword(&Keyword::Vigilance);
    let life = runner.state().players[0].life;
    to_end_step(&mut runner);
    settle(&mut runner);
    let st = runner.state();
    (
        life - st.players[0].life,
        st.objects[&a].tapped && st.objects[&b].tapped,
        vigilance,
    )
}

/// The end-step trigger taps both idle creatures and deals 2 to P0.
#[test]
fn angels_trumpet_taps_idle_creatures_and_deals_that_much() {
    assert_eq!(angels_trumpet(false), (2, true, true));
}

/// Control: creatures already tapped aren't tapped "this way": no damage.
#[test]
fn angels_trumpet_already_tapped_creatures_deal_nothing() {
    assert_eq!(angels_trumpet(true), (0, true, true));
}

// ---------------------------------------------------------------------------
// Way of the Mind Sculptor
// ---------------------------------------------------------------------------

const WAY_OF_THE_MIND_SCULPTOR: &str = "When Way of the Mind Sculptor enters, empower Jace 5. (Put five loyalty counters on a Jace token you control. If you don't control one, first create a blue Jace planeswalker token with \"[−1]: Surveil 1\" and \"[−3]: Draw a card.\")\nWhenever you activate a loyalty ability, if you removed two or more loyalty counters to activate it, draw a card.";

#[test]
fn way_of_the_mind_sculptor_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Way of the Mind Sculptor",
        &[],
        &["Legendary", "Enchantment"],
        &[],
        WAY_OF_THE_MIND_SCULPTOR,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts Way of the Mind Sculptor, then activates the Jace token's loyalty
/// ability `ability`. Returns (Jace's loyalty after entering, cards drawn by
/// the activation and its trigger).
fn way_of_the_mind_sculptor(ability: usize) -> (Option<u32>, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler 1", "Filler 2", "Filler 3", "Filler 4"]);
    let way = scenario
        .add_enchantment_to_hand_from_oracle(
            P0,
            "Way of the Mind Sculptor",
            WAY_OF_THE_MIND_SCULPTOR,
        )
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, way), "cast Way of the Mind Sculptor");
    settle(&mut runner);
    let jace = runner
        .state()
        .objects
        .values()
        .find(|o| {
            o.zone == Zone::Battlefield
                && o.controller == P0
                && o.card_types.subtypes.iter().any(|s| s == "Jace")
        })
        .map(|o| o.id)
        .expect("the Jace token was created");
    let loyalty = runner.state().objects[&jace].loyalty;
    let hand = runner.state().players[0].hand.len();
    runner
        .act(GameAction::ActivateAbility {
            source_id: jace,
            ability_index: ability,
            payment_mode: Default::default(),
        })
        .expect("activate Jace");
    settle(&mut runner);
    (loyalty, runner.state().players[0].hand.len() - hand)
}

/// The Jace token enters with 5 loyalty; its −3 draws a card and removing
/// three counters triggers the Way: two cards.
#[test]
fn way_of_the_mind_sculptor_minus_three_draws_twice() {
    assert_eq!(way_of_the_mind_sculptor(1), (Some(5), 2));
}

/// Control: the −1 (surveil 1) removes a single counter: no extra card.
#[test]
fn way_of_the_mind_sculptor_minus_one_draws_nothing() {
    assert_eq!(way_of_the_mind_sculptor(0), (Some(5), 0));
}

// ---------------------------------------------------------------------------
// Ruric Thar, Magecrusher
// ---------------------------------------------------------------------------

const RURIC_THAR: &str = "This spell can't be countered.\nReach, vigilance, trample\nRuric Thar has hexproof as long as they haven't dealt combat damage yet. (They can't be the target of spells or abilities your opponents control.)";

#[test]
fn ruric_thar_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Ruric Thar, Magecrusher",
        &["Reach", "Vigilance", "Trample"],
        &["Legendary", "Creature"],
        &["Ogre", "Warrior"],
        RURIC_THAR,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ruric Thar has hexproof until it deals combat damage, then loses it.
/// Returns (hexproof before combat, hexproof after the damage).
#[test]
fn ruric_thar_loses_hexproof_after_dealing_combat_damage() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ruric = scenario
        .add_creature_from_oracle(P0, "Ruric Thar, Magecrusher", 7, 7, RURIC_THAR)
        .id();
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(
        runner.state().objects[&ruric].has_keyword(&Keyword::Hexproof),
        "control: hexproof before any combat damage"
    );
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ruric, AttackTarget::Player(P1))])
        .expect("declare attackers");
    runner.combat_damage();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().players[1].life, 13, "7 combat damage");
    assert!(
        !runner.state().objects[&ruric].has_keyword(&Keyword::Hexproof),
        "hexproof is gone once it dealt combat damage"
    );
}

// ---------------------------------------------------------------------------
// Titans' Nest
// ---------------------------------------------------------------------------

const TITANS_NEST: &str = "At the beginning of your upkeep, surveil 1. (Look at the top card of your library. You may put that card into your graveyard.)\nExile a card from your graveyard: Add {C}. Spend this mana only to cast a spell that's one or more colors without {X} in its mana cost.";

#[test]
fn titans_nest_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Titans' Nest", &[], &["Enchantment"], &[], TITANS_NEST);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Activates the Nest's mana ability with `graveyard` cards in P0's
/// graveyard. Returns (activation accepted, mana in the pool, cards left in
/// the graveyard).
fn titans_nest(graveyard: usize) -> (bool, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nest = scenario
        .add_enchantment_from_oracle(P0, "Titans' Nest", TITANS_NEST)
        .id();
    for i in 0..graveyard {
        scenario.add_land_to_graveyard(P0, &format!("Old Land {i}"));
    }
    let mut runner = scenario.build();
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: nest,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    if ok {
        answer_prompts(&mut runner);
    }
    let st = runner.state();
    (
        ok,
        st.players[0].mana_pool.total(),
        st.players[0].graveyard.len(),
    )
}

/// Exiling a card from the graveyard adds {C}.
#[test]
fn titans_nest_exiles_a_graveyard_card_for_colorless_mana() {
    assert_eq!(titans_nest(2), (true, 1, 1));
}

/// Control: with an empty graveyard the cost can't be paid.
#[test]
fn titans_nest_cannot_activate_with_an_empty_graveyard() {
    let (ok, mana, _) = titans_nest(0);
    assert!(!ok || mana == 0, "no mana without a card to exile");
}

// ---------------------------------------------------------------------------
// Corrupted Grafstone
// ---------------------------------------------------------------------------

const CORRUPTED_GRAFSTONE: &str = "This artifact enters tapped.\n{T}: Choose a color of a card in your graveyard. Add one mana of that color.";

#[test]
fn corrupted_grafstone_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Corrupted Grafstone",
        &[],
        &["Artifact"],
        &[],
        CORRUPTED_GRAFSTONE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Taps the Grafstone with a red card (or nothing) in P0's graveyard.
/// Returns (red mana, total mana) in the pool.
fn corrupted_grafstone(red_card: bool) -> (usize, usize) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let stone = scenario
        .add_artifact_from_oracle(P0, "Corrupted Grafstone", CORRUPTED_GRAFSTONE)
        .id();
    if red_card {
        scenario
            .add_creature_to_graveyard(P0, "Red Corpse", 2, 2)
            .with_color(vec![ManaColor::Red]);
    }
    let mut runner = scenario.build();
    if runner
        .act(GameAction::ActivateAbility {
            source_id: stone,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok()
    {
        answer_prompts(&mut runner);
    }
    let pool = &runner.state().players[0].mana_pool;
    (pool.count_color(ManaType::Red), pool.total())
}

/// The only color among the graveyard's cards is red: one {R}.
#[test]
fn corrupted_grafstone_adds_a_color_from_the_graveyard() {
    assert_eq!(corrupted_grafstone(true), (1, 1));
}

/// Control: with no colored card in the graveyard there is no color to choose.
#[test]
fn corrupted_grafstone_adds_nothing_with_an_empty_graveyard() {
    assert_eq!(corrupted_grafstone(false), (0, 0));
}

// ---------------------------------------------------------------------------
// Chandra, Fire Artisan
// ---------------------------------------------------------------------------

const CHANDRA_FIRE_ARTISAN: &str = "Whenever one or more loyalty counters are removed from Chandra, she deals that much damage to target opponent or planeswalker.\n[+1]: Exile the top card of your library. You may play it this turn.\n[−7]: Exile the top seven cards of your library. You may play them this turn.";

#[test]
fn chandra_fire_artisan_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Chandra, Fire Artisan",
        &[],
        &["Legendary", "Planeswalker"],
        &["Chandra"],
        CHANDRA_FIRE_ARTISAN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Chandra with 7 loyalty activates `ability`. Returns P1's life lost.
fn chandra_fire_artisan(ability: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..9).map(|i| format!("Top {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &refs);
    let chandra = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Chandra, Fire Artisan",
            "Chandra",
            7,
            CHANDRA_FIRE_ARTISAN,
        )
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: chandra,
            ability_index: ability,
            payment_mode: Default::default(),
        })
        .expect("activate Chandra");
    settle(&mut runner);
    20 - runner.state().players[1].life
}

/// Removing seven loyalty counters for the −7 makes her deal 7 to the opponent.
#[test]
fn chandra_fire_artisan_minus_seven_deals_seven() {
    assert_eq!(chandra_fire_artisan(1), 7);
}

/// Control: the +1 adds a counter and removes none: no damage.
#[test]
fn chandra_fire_artisan_plus_one_deals_nothing() {
    assert_eq!(chandra_fire_artisan(0), 0);
}

// ---------------------------------------------------------------------------
// Vexing Radgull
// ---------------------------------------------------------------------------

const VEXING_RADGULL: &str = "Flying\nWhenever this creature deals combat damage to a player, that player gets two rad counters if they don't have any rad counters. Otherwise, proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)";

#[test]
fn vexing_radgull_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Vexing Radgull",
        &["Flying"],
        &["Creature"],
        &["Bird", "Mutant"],
        VEXING_RADGULL,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// The Radgull attacks P1, who blocks with a reach creature or not.
/// Returns P1's rad counters after combat.
fn vexing_radgull(blocked: bool) -> u32 {
    use engine::types::player::PlayerCounterKind;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gull = scenario
        .add_creature_from_oracle(P0, "Vexing Radgull", 1, 2, VEXING_RADGULL)
        .id();
    let wall = scenario
        .add_creature(P1, "Reaching Wall", 0, 4)
        .with_keyword(Keyword::Reach)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(gull, AttackTarget::Player(P1))])
        .expect("declare attackers");
    pass_to_blockers(&mut runner);
    let blocks: Vec<(ObjectId, ObjectId)> = if blocked { vec![(wall, gull)] } else { vec![] };
    runner.declare_blockers(&blocks).expect("declare blockers");
    runner.combat_damage();
    settle(&mut runner);
    runner.state().players[1]
        .player_counters
        .get(&PlayerCounterKind::Rad)
        .copied()
        .unwrap_or(0)
}

/// Unblocked, it gives the player with no rad counters two of them.
#[test]
fn vexing_radgull_gives_two_rad_counters() {
    assert_eq!(vexing_radgull(false), 2);
}

/// Control: blocked, it deals no damage to the player: no rad counters.
#[test]
fn vexing_radgull_blocked_gives_nothing() {
    assert_eq!(vexing_radgull(true), 0);
}

// ---------------------------------------------------------------------------
// Seifer, Balamb Rival
// ---------------------------------------------------------------------------

const SEIFER: &str = "First strike\nWhenever you attack a player, goad target creature that player controls.\nWhenever a creature attacking one of your opponents becomes blocked by two or more creatures, that attacking creature gains deathtouch until end of turn.";

#[test]
fn seifer_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Seifer, Balamb Rival",
        &["First strike"],
        &["Legendary", "Creature"],
        &["Human", "Mercenary"],
        SEIFER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 attacks P1 with Seifer (or doesn't attack). Returns whether P1's
/// creature is goaded by P0.
fn seifer(attack: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let seifer = scenario
        .add_creature_from_oracle(P0, "Seifer, Balamb Rival", 4, 3, SEIFER)
        .id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let attacks: Vec<(ObjectId, AttackTarget)> = if attack {
        vec![(seifer, AttackTarget::Player(P1))]
    } else {
        vec![]
    };
    runner
        .declare_attackers(&attacks)
        .expect("declare attackers");
    settle(&mut runner);
    runner.state().objects[&theirs].goaded_by.contains(&P0)
}

/// Attacking a player goads a creature that player controls.
#[test]
fn seifer_attacking_a_player_goads_their_creature() {
    assert!(seifer(true));
}

/// Control: no attack, no goad.
#[test]
fn seifer_without_attacking_goads_nothing() {
    assert!(!seifer(false));
}

// ---------------------------------------------------------------------------
// Outlaws' Merriment
// ---------------------------------------------------------------------------

const OUTLAWS_MERRIMENT: &str = "At the beginning of your upkeep, choose one at random. Create a red and white creature token with those characteristics.\n• 3/1 Human Warrior with trample and haste.\n• 2/1 Human Cleric with lifelink and haste.\n• 1/2 Human Rogue with haste and \"When this token enters, it deals 1 damage to any target.\"";

#[test]
fn outlaws_merriment_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Outlaws' Merriment",
        &[],
        &["Enchantment"],
        &[],
        OUTLAWS_MERRIMENT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0's upkeep with the Merriment controlled by `owner`. Returns the red
/// and white Human tokens with haste P0 got.
fn outlaws_merriment(owner: engine::types::player::PlayerId) -> usize {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    scenario.add_enchantment_from_oracle(owner, "Outlaws' Merriment", OUTLAWS_MERRIMENT);
    let mut runner = scenario.build();
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    settle(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner
        .state()
        .objects
        .values()
        .filter(|o| {
            o.zone == Zone::Battlefield
                && o.controller == P0
                && o.card_types.subtypes.iter().any(|s| s == "Human")
                && o.color.contains(&ManaColor::Red)
                && o.color.contains(&ManaColor::White)
                && o.has_keyword(&Keyword::Haste)
        })
        .count()
}

/// Your upkeep creates one of the three red and white Humans with haste.
#[test]
fn outlaws_merriment_makes_one_token_on_your_upkeep() {
    assert_eq!(outlaws_merriment(P0), 1);
}

/// Control: the opponent's Merriment does nothing on your upkeep.
#[test]
fn outlaws_merriment_does_nothing_on_the_opponents_upkeep() {
    assert_eq!(outlaws_merriment(P1), 0);
}

/// Like `answer_naming`, preferring an action that names any of `ids` (one
/// per target slot).
fn answer_naming_any(runner: &mut GameRunner, ids: &[ObjectId]) {
    let needles: Vec<String> = ids.iter().map(|id| format!("ObjectId({})", id.0)).collect();
    for _ in 0..24 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let named = actions
            .iter()
            .find(|a| {
                let text = format!("{a:?}");
                needles.iter().any(|n| text.contains(n.as_str()))
            })
            .cloned();
        let Some(action) = named.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

// ---------------------------------------------------------------------------
// Elminster
// ---------------------------------------------------------------------------

const ELMINSTER: &str = "Whenever you scry, the next instant or sorcery spell you cast this turn costs {X} less to cast, where X is the number of cards looked at while scrying this way.\n[+2]: Draw a card, then scry 2.\n[−3]: Exile the top card of your library. Create a number of 1/1 blue Faerie Dragon creature tokens with flying equal to that card's mana value.\nElminster can be your commander.";

#[test]
fn elminster_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Elminster",
        &[],
        &["Legendary", "Planeswalker"],
        &["Elminster"],
        ELMINSTER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// With only {R} available, P0 tries to cast a {2}{R} instant — after
/// Elminster's +2 (draw, then scry 2) or without it. Returns whether the
/// cast went through.
fn elminster_discount(plus_two: bool) -> bool {
    use engine::types::mana::ManaCostShard;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top 1", "Top 2", "Top 3", "Top 4"]);
    let elminster = scenario
        .add_planeswalker_from_oracle(P0, "Elminster", "Elminster", 5, ELMINSTER)
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Pricey Insight", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    if plus_two {
        runner
            .act(GameAction::ActivateAbility {
                source_id: elminster,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("activate Elminster's +2");
        settle(&mut runner);
    }
    give_mana(&mut runner, &[ManaType::Red]);
    try_cast(&mut runner, bolt)
}

/// Scrying 2 makes the next instant cost {2} less: {R} pays for {2}{R}.
#[test]
fn elminster_scry_discounts_the_next_instant() {
    assert!(elminster_discount(true));
}

/// Control: without the scry the {2}{R} instant can't be paid with {R}.
#[test]
fn without_elminster_scry_the_instant_costs_full() {
    assert!(!elminster_discount(false));
}

// ---------------------------------------------------------------------------
// Nils, Discipline Enforcer
// ---------------------------------------------------------------------------

const NILS: &str = "At the beginning of your end step, for each player, put a +1/+1 counter on up to one target creature that player controls.\nEach creature with one or more counters on it can't attack you or planeswalkers you control unless its controller pays {X}, where X is the number of counters on that creature.";

#[test]
fn nils_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Nils, Discipline Enforcer",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Cleric"],
        NILS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0's end step with Nils controlled by `owner`; each player has a bear.
/// Returns (+1/+1 counters on P0's bear, on P1's bear).
fn nils(owner: engine::types::player::PlayerId) -> (u32, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(owner, "Nils, Discipline Enforcer", 2, 2, NILS);
    let mine = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.advance_to_end_step();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        runner.declare_attackers(&[]).expect("no attack");
        runner.advance_to_end_step();
    }
    for _ in 0..4 {
        answer_naming_any(&mut runner, &[mine, theirs]);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    (
        counters_of(&runner, mine, CounterType::Plus1Plus1),
        counters_of(&runner, theirs, CounterType::Plus1Plus1),
    )
}

/// Your end step: one +1/+1 counter on a creature of each player.
#[test]
fn nils_puts_a_counter_on_a_creature_of_each_player() {
    assert_eq!(nils(P0), (1, 1));
}

/// Control: on your end step the opponent's Nils does nothing.
#[test]
fn opponents_nils_does_nothing_on_your_end_step() {
    assert_eq!(nils(P1), (0, 0));
}

// ---------------------------------------------------------------------------
// Afterlife from the Loam
// ---------------------------------------------------------------------------

const AFTERLIFE_FROM_THE_LOAM: &str = "Delve (Each card you exile from your graveyard while casting this spell pays for {1}.)\nFor each player, choose up to one target creature card in that player's graveyard. Put those cards onto the battlefield under your control. They're Zombies in addition to their other types.";

#[test]
fn afterlife_from_the_loam_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Afterlife from the Loam",
        &["Delve"],
        &["Sorcery"],
        &[],
        AFTERLIFE_FROM_THE_LOAM,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 casts Afterlife from the Loam with a creature card in each graveyard
/// (P1's is a land card in the control). Returns, for each card, whether it
/// is a Zombie on the battlefield under P0's control.
fn afterlife_from_the_loam(their_creature: bool) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario
        .add_creature_to_graveyard(P0, "My Corpse", 2, 2)
        .id();
    let theirs = if their_creature {
        scenario
            .add_creature_to_graveyard(P1, "Their Corpse", 3, 3)
            .id()
    } else {
        scenario.add_land_to_graveyard(P1, "Their Land").id()
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Afterlife from the Loam",
            false,
            AFTERLIFE_FROM_THE_LOAM,
        )
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast Afterlife from the Loam");
    for _ in 0..4 {
        answer_naming_any(&mut runner, &[mine, theirs]);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let zombie_mine = |id: ObjectId| {
        let o = &runner.state().objects[&id];
        o.zone == Zone::Battlefield
            && o.controller == P0
            && o.card_types.subtypes.iter().any(|s| s == "Zombie")
    };
    (zombie_mine(mine), zombie_mine(theirs))
}

/// One creature card from each graveyard comes back under your control as a
/// Zombie.
#[test]
fn afterlife_from_the_loam_returns_a_creature_from_each_graveyard() {
    assert_eq!(afterlife_from_the_loam(true), (true, true));
}

/// Control: a land card in the opponent's graveyard is not a legal target.
#[test]
fn afterlife_from_the_loam_leaves_a_land_card() {
    assert_eq!(afterlife_from_the_loam(false), (true, false));
}

// ---------------------------------------------------------------------------
// Grupo "each player shuffles their hand, graveyard, and all T they own into
// their library": Sway of the Stars.
// ---------------------------------------------------------------------------

const SWAY_OF_THE_STARS: &str = "Each player shuffles their hand, graveyard, and all permanents they own into their library, then draws seven cards. Each player's life total becomes 7.";

const TIMETWISTER: &str =
    "Each player shuffles their hand and graveyard into their library, then draws seven cards.";

#[test]
fn sway_of_the_stars_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Sway of the Stars",
        &[],
        &["Sorcery"],
        &[],
        SWAY_OF_THE_STARS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[derive(Debug)]
struct SwayOutcome {
    /// Each permanent's zone and the player whose library holds it (if any).
    my_land: (Zone, Option<engine::types::player::PlayerId>),
    their_bear: (Zone, Option<engine::types::player::PlayerId>),
    hands: (usize, usize),
    graveyards: (usize, usize),
    lives: (i32, i32),
}

/// The player whose library or hand holds `id` (shuffled into a library, it
/// may be drawn right back).
fn library_holder(runner: &GameRunner, id: ObjectId) -> Option<engine::types::player::PlayerId> {
    runner
        .state()
        .players
        .iter()
        .find(|p| p.library.contains(&id) || p.hand.contains(&id))
        .map(|p| p.id)
}

/// Each player has a permanent, a card in hand, a card in the graveyard and
/// ten library cards; P0 casts `text` (Sway of the Stars or, in the control,
/// Timetwister).
fn sway(text: &str) -> SwayOutcome {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..10).map(|i| format!("Library {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &refs);
    scenario.with_library_top(P1, &refs);
    let my_land = scenario.add_land_from_oracle(P0, "My Land", "").id();
    let their_bear = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    scenario.add_card_to_hand(P0, "My Hand Card");
    scenario.add_card_to_hand(P1, "Their Hand Card");
    scenario.add_land_to_graveyard(P0, "My Dead Land");
    scenario.add_land_to_graveyard(P1, "Their Dead Land");
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Shuffle Spell", false, text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].life = 15;
    runner.state_mut().players[1].life = 30;
    assert!(try_cast(&mut runner, spell), "cast the spell");
    settle(&mut runner);
    let st = runner.state();
    let zone = |id: ObjectId| st.objects[&id].zone;
    SwayOutcome {
        my_land: (zone(my_land), library_holder(&runner, my_land)),
        their_bear: (zone(their_bear), library_holder(&runner, their_bear)),
        hands: (st.players[0].hand.len(), st.players[1].hand.len()),
        graveyards: (st.players[0].graveyard.len(), st.players[1].graveyard.len()),
        lives: (st.players[0].life, st.players[1].life),
    }
}

/// CR 701.24c + CR 400.3: every player's hand, graveyard and permanents go
/// into their own library; each draws seven and goes to 7 life. Only the
/// resolved Sway sits in a graveyard.
#[test]
fn sway_of_the_stars_resets_every_player() {
    let out = sway(SWAY_OF_THE_STARS);
    assert_ne!(out.my_land.0, Zone::Battlefield);
    assert_eq!(out.my_land.1, Some(P0));
    assert_ne!(out.their_bear.0, Zone::Battlefield);
    assert_eq!(out.their_bear.1, Some(P1));
    assert_eq!(out.hands, (7, 7));
    assert_eq!(out.graveyards, (1, 0), "only Sway itself");
    assert_eq!(out.lives, (7, 7));
}

/// Control: the hand-and-graveyard shuffle (Timetwister) leaves permanents on
/// the battlefield and life totals alone.
#[test]
fn timetwister_leaves_permanents_and_life_alone() {
    let out = sway(TIMETWISTER);
    assert_eq!(out.my_land.0, Zone::Battlefield);
    assert_eq!(out.their_bear.0, Zone::Battlefield);
    assert_eq!(out.hands, (7, 7));
    assert_eq!(out.lives, (15, 30));
}

const THE_GREAT_AURORA: &str = "Each player shuffles all cards from their hand and all permanents they own into their library, then draws that many cards.";

/// The same owner-shuffle population with two operands (The Great Aurora):
/// permanents go to their owner's library too, and each player draws the
/// number of cards they moved (hand card + permanent = 2).
#[test]
fn the_great_aurora_shuffles_permanents_into_their_owners_library() {
    let out = sway(THE_GREAT_AURORA);
    assert_ne!(out.my_land.0, Zone::Battlefield);
    assert_eq!(out.my_land.1, Some(P0));
    assert_ne!(out.their_bear.0, Zone::Battlefield);
    assert_eq!(out.their_bear.1, Some(P1));
    assert_eq!(out.hands, (2, 2));
    assert_eq!(out.graveyards, (2, 1), "graveyards are not part of it");
}
