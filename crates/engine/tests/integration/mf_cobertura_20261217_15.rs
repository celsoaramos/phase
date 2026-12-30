//! Cartas da fila de cobertura do motor (rodada L, 17/12/2026, sessão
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
// Dearly Departed — "As long as this creature is in your graveyard, each Human
// creature you control enters with an additional +1/+1 counter on it."
// (CR 113.6b + CR 614.1c)
// ---------------------------------------------------------------------------

const DEARLY_DEPARTED: &str = "Flying\nAs long as this creature is in your graveyard, each Human creature you control enters with an additional +1/+1 counter on it.";

#[test]
fn dearly_departed_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Dearly Departed",
            &["Flying"],
            &["Creature"],
            &["Spirit"],
            DEARLY_DEPARTED
        ),
        Vec::<String>::new()
    );
}

/// Where Dearly Departed sits while P0 casts a creature: the +1/+1 counters
/// the creature enters with.
fn dearly_departed_counters(in_graveyard: bool, human: bool) -> u32 {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if in_graveyard {
        scenario
            .add_creature_to_graveyard(P0, "Dearly Departed", 5, 5)
            .with_subtypes(vec!["Spirit"])
            .from_oracle_text(DEARLY_DEPARTED);
    } else {
        scenario
            .add_creature_from_oracle(P0, "Dearly Departed", 5, 5, DEARLY_DEPARTED)
            .with_subtypes(vec!["Spirit"]);
    }
    let recruit = scenario
        .add_creature_to_hand_from_oracle(P0, "Village Recruit", 1, 1, "")
        .with_subtypes(vec![if human { "Human" } else { "Elf" }])
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, recruit), "the creature is cast");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&recruit].zone,
        Zone::Battlefield,
        "reach guard: the creature entered"
    );
    runner.state().objects[&recruit]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 113.6b: from the graveyard it puts the counter on an entering Human.
#[test]
fn dearly_departed_in_the_graveyard_gives_humans_a_counter() {
    assert_eq!(dearly_departed_counters(true, true), 1);
}

#[test]
fn dearly_departed_on_the_battlefield_does_nothing() {
    assert_eq!(dearly_departed_counters(false, true), 0);
}

#[test]
fn dearly_departed_skips_creatures_that_are_not_humans() {
    assert_eq!(dearly_departed_counters(true, false), 0);
}

// ---------------------------------------------------------------------------
// Anzrag's Rampage — "where X is the number of artifacts that were put into
// graveyards from the battlefield this turn" (CR 400.7 + CR 700.4)
// ---------------------------------------------------------------------------

const ANZRAGS_RAMPAGE: &str = "Destroy all artifacts you don't control, then exile the top X cards of your library, where X is the number of artifacts that were put into graveyards from the battlefield this turn. You may put a creature card exiled this way onto the battlefield. It gains haste. Return it to your hand at the beginning of the next end step.";

#[test]
fn anzrags_rampage_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("Anzrag's Rampage", &[], &["Sorcery"], &[], ANZRAGS_RAMPAGE),
        Vec::<String>::new()
    );
}

/// P0 casts the Rampage while the opponent controls `artifacts` artifacts.
/// Returns how many cards of P0's library went to exile.
fn anzrags_rampage_exiles(artifacts: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for n in 0..artifacts {
        scenario.add_artifact_from_oracle(
            P1,
            &format!("Opponent Trinket {n}"),
            "{T}: You gain 1 life.",
        );
    }
    for n in 0..5 {
        scenario.add_card_to_library_top(P0, &format!("Plains {n}"));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Anzrag's Rampage", false, ANZRAGS_RAMPAGE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "the Rampage is cast");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Exile && o.name.starts_with("Plains"))
        .count()
}

/// CR 700.4: the two destroyed artifacts make X = 2.
#[test]
fn anzrags_rampage_exiles_one_card_per_artifact_that_died() {
    assert_eq!(anzrags_rampage_exiles(2), 2);
}

#[test]
fn anzrags_rampage_exiles_nothing_without_artifacts() {
    assert_eq!(anzrags_rampage_exiles(0), 0);
}

// ---------------------------------------------------------------------------
// Infernal Offering — "Each player who sacrificed a creature this way draws two
// cards." (CR 701.21a + CR 608.2c)
// ---------------------------------------------------------------------------

const INFERNAL_OFFERING: &str = "Choose an opponent. You and that player each sacrifice a creature. Each player who sacrificed a creature this way draws two cards.\nChoose an opponent. Return a creature card from your graveyard to the battlefield, then that player returns a creature card from their graveyard to the battlefield.";

#[test]
fn infernal_offering_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Infernal Offering",
            &[],
            &["Sorcery"],
            &[],
            INFERNAL_OFFERING
        ),
        Vec::<String>::new()
    );
}

/// P0 casts Infernal Offering with one creature; the opponent has one creature
/// or none. Returns the cards each player drew (P0, P1).
fn infernal_offering_draws(opponent_has_creature: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "My Bear", 2, 2);
    if opponent_has_creature {
        scenario.add_creature(P1, "Opponent Bear", 2, 2);
    }
    for pid in [P0, P1] {
        for n in 0..4 {
            scenario.add_card_to_library_top(pid, &format!("Library card {n}"));
        }
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Infernal Offering", false, INFERNAL_OFFERING)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let before = (hand_size(&runner, P0) - 1, hand_size(&runner, P1));
    assert!(try_cast(&mut runner, spell), "Infernal Offering is cast");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert!(
        runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "reach guard: the spell resolved, got {:?}",
        runner.state().waiting_for
    );
    (
        hand_size(&runner, P0) - before.0,
        hand_size(&runner, P1) - before.1,
    )
}

/// CR 608.2c: both players sacrificed a creature, so both draw two.
#[test]
fn infernal_offering_draws_for_each_player_who_sacrificed() {
    assert_eq!(infernal_offering_draws(true), (2, 2));
}

/// The opponent had no creature to sacrifice, so only P0 draws.
#[test]
fn infernal_offering_skips_a_player_who_sacrificed_nothing() {
    assert_eq!(infernal_offering_draws(false), (2, 0));
}

// ---------------------------------------------------------------------------
// Rofellos's Gift — "Return an enchantment card from your graveyard to your
// hand for each card revealed this way." (CR 608.2c + CR 107.1)
// ---------------------------------------------------------------------------

const ROFELLOS_GIFT: &str = "Reveal any number of green cards in your hand. Return an enchantment card from your graveyard to your hand for each card revealed this way.";

#[test]
fn rofellos_gift_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes("Rofellos's Gift", &[], &["Sorcery"], &[], ROFELLOS_GIFT),
        Vec::<String>::new()
    );
}

/// P0 has two green cards in hand and three enchantment cards in the
/// graveyard, reveals `reveal` of the green cards and answers every other
/// question with the largest legal choice. Returns how many enchantments came
/// back to hand.
fn rofellos_returns(reveal: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let green: Vec<ObjectId> = (0..2)
        .map(|n| {
            scenario
                .add_creature_to_hand(P0, &format!("Green Card {n}"), 2, 2)
                .with_color(vec![engine::types::mana::ManaColor::Green])
                .id()
        })
        .collect();
    let mut enchantments = Vec::new();
    for n in 0..3 {
        enchantments.push(
            scenario
                .add_artifact_to_graveyard(P0, &format!("Old Aura {n}"))
                .id(),
        );
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Rofellos's Gift", false, ROFELLOS_GIFT)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    for id in &enchantments {
        let obj = runner.state_mut().objects.get_mut(id).unwrap();
        obj.card_types.core_types = vec![engine::types::card_type::CoreType::Enchantment];
        obj.base_card_types = obj.card_types.clone();
    }
    assert!(try_cast(&mut runner, spell), "Rofellos's Gift is cast");
    let mut answered_reveal = false;
    for _ in 0..24 {
        if let WaitingFor::Priority { .. } = runner.state().waiting_for {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let reveal_choice = actions.iter().find(|a| match a {
            GameAction::SelectCards { cards } => {
                !answered_reveal && cards.len() == reveal && cards.iter().all(|c| green.contains(c))
            }
            _ => false,
        });
        let action = if let Some(choice) = reveal_choice {
            answered_reveal = true;
            choice.clone()
        } else {
            actions
                .iter()
                .filter(|a| matches!(a, GameAction::SelectCards { .. }))
                .max_by_key(|a| match a {
                    GameAction::SelectCards { cards } => cards.len(),
                    _ => 0,
                })
                .or_else(|| actions.first())
                .cloned()
                .expect("an answer")
        };
        runner.act(action).expect("answer");
    }
    assert!(
        answered_reveal,
        "reach guard: the reveal of {reveal} green cards was offered"
    );
    enchantments
        .iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Hand)
        .count()
}

/// CR 608.2c: two green cards revealed — two enchantments come back.
#[test]
fn rofellos_gift_returns_one_enchantment_per_revealed_card() {
    assert_eq!(rofellos_returns(2), 2);
}

/// Nothing revealed — nothing comes back.
#[test]
fn rofellos_gift_returns_nothing_when_nothing_is_revealed() {
    assert_eq!(rofellos_returns(0), 0);
}

// ---------------------------------------------------------------------------
// Embodiment of Agonies — "enters with a +1/+1 counter on it for each different
// mana cost among nonland cards in your graveyard." (CR 202.1 + CR 202.1b)
// ---------------------------------------------------------------------------

const EMBODIMENT_OF_AGONIES: &str = "Flying, deathtouch\nThis creature enters with a +1/+1 counter on it for each different mana cost among nonland cards in your graveyard. (For example, {2}{B} and {1}{B}{B} are different mana costs.)";

#[test]
fn embodiment_of_agonies_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Embodiment of Agonies",
            &["Flying", "Deathtouch"],
            &["Creature"],
            &["Demon"],
            EMBODIMENT_OF_AGONIES
        ),
        Vec::<String>::new()
    );
}

fn black_cost(generic: u32, black: usize) -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::Black; black],
        generic,
    }
}

/// P0 casts Embodiment of Agonies with the given mana costs on nonland cards
/// in the graveyard, plus a land card. Returns its +1/+1 counters (it is a 0/0,
/// so every case keeps at least one).
fn embodiment_counters(graveyard_costs: Vec<ManaCost>) -> u32 {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let costed: Vec<(ObjectId, ManaCost)> = graveyard_costs
        .into_iter()
        .enumerate()
        .map(|(n, cost)| {
            (
                scenario
                    .add_spell_to_graveyard(P0, &format!("Old Spell {n}"), false)
                    .id(),
                cost,
            )
        })
        .collect();
    scenario.add_land_to_graveyard(P0, "Old Swamp");
    let embodiment = scenario
        .add_creature_to_hand_from_oracle(P0, "Embodiment of Agonies", 0, 0, EMBODIMENT_OF_AGONIES)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    for (id, cost) in costed {
        runner.state_mut().objects.get_mut(&id).unwrap().mana_cost = cost;
    }
    assert!(
        try_cast(&mut runner, embodiment),
        "Embodiment of Agonies is cast"
    );
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let obj = &runner.state().objects[&embodiment];
    assert_eq!(
        obj.zone,
        Zone::Battlefield,
        "reach guard: it resolved onto the battlefield"
    );
    obj.counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 202.1: {2}{B} and {1}{B}{B} are different mana costs although both have
/// mana value 3; the second {2}{B} and the card with no mana cost add nothing.
#[test]
fn embodiment_counts_each_different_mana_cost_once() {
    assert_eq!(
        embodiment_counters(vec![
            black_cost(2, 1),
            black_cost(1, 2),
            black_cost(2, 1),
            ManaCost::NoCost,
        ]),
        2
    );
}

/// Two copies of one mana cost and a card without a mana cost — one counter,
/// not one per card.
#[test]
fn embodiment_counts_a_repeated_mana_cost_once() {
    assert_eq!(
        embodiment_counters(vec![black_cost(2, 1), black_cost(2, 1), ManaCost::NoCost]),
        1
    );
}
