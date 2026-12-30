//! Cartas da fila de cobertura do motor (rodada N, 17/12/2026, sessão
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
// Syrix, Carrier of the Flame — "At the beginning of each end step, if a
// creature card left your graveyard this turn, target Phoenix you control deals
// damage equal to its power to any target." (CR 603.4 + CR 404.1)
// ---------------------------------------------------------------------------

const SYRIX: &str = "Flying, haste\nAt the beginning of each end step, if a creature card left your graveyard this turn, target Phoenix you control deals damage equal to its power to any target.\nWhenever another Phoenix you control dies, you may cast this card from your graveyard.";

const RAISE: &str = "Return target creature card from your graveyard to your hand.";

#[test]
fn syrix_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Syrix, Carrier of the Flame",
        &["Flying", "Haste"],
        &["Creature"],
        &["Phoenix"],
        SYRIX,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Syrix in play; when `raise` is set, a creature card is returned from the
/// graveyard to hand first. Returns (P1 life, whether the end-step trigger fired).
fn syrix_end_step(raise: bool) -> (i32, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Syrix, Carrier of the Flame", 3, 3, SYRIX)
        .with_subtypes(vec!["Phoenix"]);
    let dead = scenario
        .add_creature_to_graveyard(P0, "Dead Bear", 2, 2)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Raise the Bear", false, RAISE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    if raise {
        runner.cast(spell).target_object(dead).resolve();
        assert_eq!(
            runner.state().objects[&dead].zone,
            Zone::Hand,
            "reach guard: the creature card left the graveyard"
        );
    }
    runner.advance_to_end_step();
    let mut saw_trigger = false;
    for _ in 0..30 {
        saw_trigger |= !runner.state().stack.is_empty();
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains("PlayerId(1)"))
            .or_else(|| actions.first())
            .cloned()
            .expect("a legal action");
        runner.act(action).expect("act");
    }
    assert_eq!(
        runner.state().phase,
        Phase::End,
        "reach guard: still in the end step"
    );
    (runner.state().players[1].life, saw_trigger)
}

/// CR 603.4: a creature card left the graveyard — Syrix deals 3 to the opponent.
#[test]
fn syrix_deals_damage_after_a_creature_card_left_the_graveyard() {
    assert_eq!(syrix_end_step(true), (17, true));
}

/// Control: nothing left the graveyard — the trigger does not fire.
#[test]
fn syrix_stays_quiet_when_no_creature_card_left_the_graveyard() {
    assert_eq!(syrix_end_step(false), (20, false));
}

// ---------------------------------------------------------------------------
// Black Panther, Wakandan King — "Mine Vibranium — {3}: Move all +1/+1 counters
// from target land you control onto target creature. If one or more +1/+1
// counters are moved this way, you gain that much life and draw a card."
// (CR 122.5 + CR 608.2c)
// ---------------------------------------------------------------------------

const BLACK_PANTHER: &str = "First strike\nSurvey the Realm — Whenever Black Panther or another creature you control enters, put a +1/+1 counter on target land you control.\nMine Vibranium — {3}: Move all +1/+1 counters from target land you control onto target creature. If one or more +1/+1 counters are moved this way, you gain that much life and draw a card.";

#[test]
fn black_panther_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Black Panther, Wakandan King",
        &["First strike"],
        &["Creature"],
        &["Human", "Noble", "Hero"],
        BLACK_PANTHER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Mine Vibranium with `counters` +1/+1 counters on the land. Returns
/// (life, cards drawn, counters on the creature).
fn black_panther_mine(counters: u32) -> (i32, usize, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let panther = scenario
        .add_creature_from_oracle(P0, "Black Panther, Wakandan King", 4, 4, BLACK_PANTHER)
        .id();
    let land = scenario
        .add_land(P0, "Vibranium Mine")
        .with_plus_counters(counters)
        .id();
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let mut runner = scenario.build();
    give_mana(&mut runner, &[ManaType::Colorless; 3]);
    let hand_before = hand_size(&runner, P0);
    let ability = runner.state().objects[&panther]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("MoveCounters"))
        .expect("Mine Vibranium ability");
    runner
        .activate(panther, ability)
        .target_objects(&[land, panther])
        .resolve();
    let p1p1 = runner.state().objects[&panther]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (
        runner.state().players[0].life,
        hand_size(&runner, P0) - hand_before,
        p1p1,
    )
}

/// Two counters move: gain 2 life and draw a card.
#[test]
fn black_panther_gains_and_draws_when_counters_move() {
    assert_eq!(black_panther_mine(2), (22, 1, 2));
}

/// Control: nothing to move — no life, no card.
#[test]
fn black_panther_does_nothing_when_no_counter_moves() {
    assert_eq!(black_panther_mine(0), (20, 0, 0));
}

// ---------------------------------------------------------------------------
// Elder Brain — "Whenever this creature attacks a player, exile all cards from
// that player's hand, then they draw that many cards. You may play lands and
// cast spells from among the exiled cards …" (CR 508.5a + CR 608.2c)
// ---------------------------------------------------------------------------

const ELDER_BRAIN: &str = "Menace\nWhenever this creature attacks a player, exile all cards from that player's hand, then they draw that many cards. You may play lands and cast spells from among the exiled cards for as long as they remain exiled. If you cast a spell this way, you may spend mana as though it were mana of any color to cast it.";

#[test]
fn elder_brain_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Elder Brain",
        &["Menace"],
        &["Creature"],
        &["Horror"],
        ELDER_BRAIN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Elder Brain attacks P1, who holds `hand` cards. Returns (P1 hand size,
/// how many of the old hand cards are in exile with a permission for P0,
/// P1 library size).
fn elder_brain_attack(hand: usize) -> (usize, usize, usize) {
    elder_brain_attack_with(hand, ELDER_BRAIN)
}

fn elder_brain_attack_with(hand: usize, text: &str) -> (usize, usize, usize) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let brain = scenario
        .add_creature_from_oracle(P0, "Elder Brain", 6, 6, text)
        .id();
    let held: Vec<ObjectId> = (0..hand)
        .map(|i| scenario.add_card_to_hand(P1, &format!("Held Card {i}")))
        .collect();
    scenario.with_library_top(P1, &["Draw A", "Draw B", "Draw C", "Draw D", "Draw E"]);
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(brain, AttackTarget::Player(P1))])
        .expect("Elder Brain attacks");
    let mut saw_trigger = false;
    for _ in 0..30 {
        saw_trigger |= !runner.state().stack.is_empty();
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            if runner.state().stack.is_empty() && saw_trigger {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = actions.first().cloned().expect("a legal action");
        runner.act(action).expect("act");
    }
    assert!(
        saw_trigger,
        "reach guard: the attack trigger went on the stack"
    );
    let exiled = held
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[id];
            obj.zone == Zone::Exile && !obj.casting_permissions.is_empty()
        })
        .count();
    (
        hand_size(&runner, P1),
        exiled,
        runner.state().players[1].library.len(),
    )
}

/// CR 508.5a: the attacked player's three cards go to exile (playable by the
/// attacker) and they draw three.
#[test]
fn elder_brain_exiles_the_attacked_players_hand_and_they_redraw() {
    assert_eq!(elder_brain_attack(3), (3, 3, 2));
}

/// Control: an empty hand — nothing exiled, nothing drawn.
#[test]
fn elder_brain_with_an_empty_hand_draws_nothing() {
    assert_eq!(elder_brain_attack(0), (0, 0, 5));
}

// ---------------------------------------------------------------------------
// Cleansing Meditation — "Destroy all enchantments. Threshold — If there are
// seven or more cards in your graveyard, instead destroy all enchantments, then
// return all cards in your graveyard destroyed this way to the battlefield."
// (CR 207.2c threshold ability word + CR 608.2c + CR 400.7)
// ---------------------------------------------------------------------------

const CLEANSING_MEDITATION: &str = "Destroy all enchantments.\nThreshold — If there are seven or more cards in your graveyard, instead destroy all enchantments, then return all cards in your graveyard destroyed this way to the battlefield.";

#[test]
fn cleansing_meditation_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Cleansing Meditation",
        &[],
        &["Sorcery"],
        &[],
        CLEANSING_MEDITATION,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Returns (zone of my enchantment, zone of the opponent's enchantment).
fn cleansing_meditation(graveyard: usize) -> (Zone, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario
        .add_enchantment_from_oracle(P0, "My Enchantment", "")
        .id();
    let theirs = scenario
        .add_enchantment_from_oracle(P1, "Their Enchantment", "")
        .id();
    let names: Vec<String> = (0..graveyard).map(|i| format!("Old Card {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_graveyard(P0, &refs);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Cleansing Meditation", false, CLEANSING_MEDITATION)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    answer_prompts(&mut runner);
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (zone(mine), zone(theirs))
}

/// Threshold: everything is destroyed, then my enchantment comes back; the
/// opponent's stays in their graveyard.
#[test]
fn cleansing_meditation_with_threshold_returns_my_enchantment() {
    assert_eq!(
        cleansing_meditation(7),
        (Zone::Battlefield, Zone::Graveyard)
    );
}

/// Control: no threshold — both stay destroyed.
#[test]
fn cleansing_meditation_without_threshold_returns_nothing() {
    assert_eq!(cleansing_meditation(3), (Zone::Graveyard, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Combustion Man — "Whenever Combustion Man attacks, destroy target permanent
// unless its controller has Combustion Man deal damage to them equal to his
// power." (CR 118.12a + CR 208.3)
// ---------------------------------------------------------------------------

const COMBUSTION_MAN: &str = "Whenever Combustion Man attacks, destroy target permanent unless its controller has Combustion Man deal damage to them equal to his power.";

#[test]
fn combustion_man_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Combustion Man",
        &[],
        &["Creature"],
        &["Human", "Assassin"],
        COMBUSTION_MAN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Combustion Man (4/6) attacks and targets P1's creature; P1 takes the damage
/// when `take` is set. Returns (creature zone, P1 life, whether P1 was asked).
fn combustion_man(take: bool) -> (Zone, i32, bool) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let man = scenario
        .add_creature_from_oracle(P0, "Combustion Man", 4, 6, COMBUSTION_MAN)
        .id();
    let victim = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(man, AttackTarget::Player(P1))])
        .expect("Combustion Man attacks");
    let mut asked = false;
    for _ in 0..30 {
        let waiting = runner.state().waiting_for.clone();
        if let WaitingFor::Priority { .. } = waiting {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let action = if matches!(waiting, WaitingFor::UnlessPayment { .. }) {
            asked = true;
            GameAction::PayUnlessCost { pay: take }
        } else {
            actions
                .iter()
                .find(|a| format!("{a:?}").contains(&format!("{victim:?}")))
                .or_else(|| actions.first())
                .cloned()
                .expect("a legal action")
        };
        runner.act(action).expect("act");
    }
    (
        runner.state().objects[&victim].zone,
        runner.state().players[1].life,
        asked,
    )
}

/// CR 118.12a: P1 takes 4 (Combustion Man's power) and keeps the creature.
#[test]
fn combustion_man_controller_takes_the_damage_to_save_it() {
    assert_eq!(combustion_man(true), (Zone::Battlefield, 16, true));
}

/// Control: P1 refuses — the creature is destroyed and P1 takes nothing.
#[test]
fn combustion_man_destroys_when_the_controller_refuses() {
    assert_eq!(combustion_man(false), (Zone::Graveyard, 20, true));
}
