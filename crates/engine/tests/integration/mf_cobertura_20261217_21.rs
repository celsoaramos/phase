//! Cartas da fila de cobertura do motor (rodada das 21h UTC de 17/12/2026).
//! A triagem achou parte delas jogando no motor publicado: cada uma tem um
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

fn damage_of(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

// ---------------------------------------------------------------------------
// Structural Assault
// ---------------------------------------------------------------------------

const STRUCTURAL_ASSAULT: &str = "Destroy all artifacts, then Structural Assault deals damage to each creature equal to the number of artifacts that were put into graveyards from the battlefield this turn.";

#[test]
fn structural_assault_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Structural Assault",
        &[],
        &["Sorcery"],
        &[],
        STRUCTURAL_ASSAULT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controls `artifacts` artifacts; P1 controls a 2/2 and a 3/3. Casts
/// Structural Assault. Returns (artifacts left on the battlefield, 2/2 on
/// the battlefield, damage marked on the 3/3).
fn structural_assault(artifacts: usize) -> (usize, bool, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut rocks = Vec::new();
    for i in 0..artifacts {
        rocks.push(
            scenario
                .add_artifact_from_oracle(P0, &format!("Rock {i}"), "{T}: Add {C}.")
                .id(),
        );
    }
    let small = scenario.add_creature(P1, "Bear", 2, 2).id();
    let big = scenario.add_creature(P1, "Ogre", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Structural Assault", false, STRUCTURAL_ASSAULT)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast Structural Assault");
    settle(&mut runner);
    let st = runner.state();
    let left = rocks
        .iter()
        .filter(|id| st.objects.get(id).map(|o| o.zone) == Some(Zone::Battlefield))
        .count();
    let small_alive = st.objects.get(&small).map(|o| o.zone) == Some(Zone::Battlefield);
    (left, small_alive, damage_of(&runner, big))
}

/// Two artifacts die, then each creature is dealt 2: the 2/2 dies, the 3/3
/// keeps 2 damage.
#[test]
fn structural_assault_deals_damage_equal_to_artifacts_destroyed() {
    assert_eq!(structural_assault(2), (0, false, 2));
}

/// Control: with no artifact put into a graveyard, the damage is zero.
#[test]
fn structural_assault_without_artifacts_deals_nothing() {
    assert_eq!(structural_assault(0), (0, true, 0));
}

// ---------------------------------------------------------------------------
// Kitesail Larcenist
// ---------------------------------------------------------------------------

const KITESAIL_LARCENIST: &str = "Flying, ward {1}\nWhen this creature enters, for each player, choose up to one other target artifact or creature that player controls. For as long as this creature remains on the battlefield, the chosen permanents become Treasure artifacts with \"{T}, Sacrifice this artifact: Add one mana of any color\" and lose all other abilities.";

#[test]
fn kitesail_larcenist_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kitesail Larcenist",
        &["Flying", "Ward:{1}"],
        &["Creature"],
        &["Human", "Pirate"],
        KITESAIL_LARCENIST,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts Kitesail Larcenist aiming at P1's 4/4 flier. When `remove` is set,
/// the Larcenist then leaves the battlefield. Returns (the 4/4 is still a
/// creature, it is an artifact, it has the Treasure subtype).
fn kitesail_larcenist(remove: bool) -> (bool, bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Serra Angel", 4, 4).flying().id();
    let larcenist = scenario
        .add_creature_to_hand_from_oracle(P0, "Kitesail Larcenist", 2, 3, KITESAIL_LARCENIST)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, larcenist), "cast Kitesail Larcenist");
    for _ in 0..6 {
        answer_naming(&mut runner, victim);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    if remove {
        let state = runner.state_mut();
        engine::game::zones::move_to_zone(state, larcenist, Zone::Graveyard, &mut Vec::new());
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&victim];
    (
        obj.card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Creature),
        obj.card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Artifact),
        obj.card_types.subtypes.iter().any(|s| s == "Treasure"),
    )
}

/// The chosen creature becomes a Treasure artifact and stops being a
/// creature.
#[test]
fn kitesail_larcenist_turns_the_target_into_a_treasure() {
    assert_eq!(kitesail_larcenist(false), (false, true, true));
}

/// Control: once the Larcenist leaves the battlefield, the duration ends and
/// the creature is a creature again.
#[test]
fn kitesail_larcenist_effect_ends_when_it_leaves() {
    assert_eq!(kitesail_larcenist(true), (true, false, false));
}

// ---------------------------------------------------------------------------
// Nelly Borca, Impulsive Accuser
// ---------------------------------------------------------------------------

const NELLY_BORCA: &str = "Vigilance\nWhenever Nelly Borca attacks, suspect target creature. Then goad all suspected creatures. (A suspected creature has menace and can't block.)\nWhenever one or more creatures an opponent controls deal combat damage to one or more of your opponents, you and the controller of those creatures each draw a card.";

#[test]
fn nelly_borca_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Nelly Borca, Impulsive Accuser",
        &["Vigilance"],
        &["Legendary", "Creature"],
        &["Human", "Detective"],
        NELLY_BORCA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Three players; P0 controls Nelly Borca. On P1's turn, P1 attacks
/// `defender` with a 2/2 that isn't blocked. Returns the cards drawn by
/// (P0, P1, P2) during the combat damage step.
fn nelly_borca(defender: engine::types::player::PlayerId) -> (usize, usize, usize) {
    const P2: engine::types::player::PlayerId = engine::types::player::PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 23);
    scenario.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        scenario.with_library_top(p, &["Filler 1", "Filler 2", "Filler 3"]);
    }
    scenario
        .add_creature(P0, "Nelly Borca, Impulsive Accuser", 2, 4)
        .from_oracle_text_with_keywords(&["Vigilance"], NELLY_BORCA);
    let attacker = scenario.add_creature(P1, "Raging Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(defender))])
        .expect("P1 attacks");
    let hands = |r: &GameRunner| {
        let st = r.state();
        [P0, P1, P2].map(|p| st.players[p.0 as usize].hand.len())
    };
    let before = hands(&runner);
    for _ in 0..12 {
        match runner.waiting_for_kind() {
            "DeclareBlockers" => {
                let _ = runner.declare_blockers(&[]);
            }
            _ => {
                if runner.state().phase == Phase::EndCombat
                    || runner.act(GameAction::PassPriority).is_err()
                {
                    break;
                }
            }
        }
        settle(&mut runner);
        if runner.state().phase == Phase::EndCombat {
            break;
        }
    }
    let after = hands(&runner);
    (
        after[0] - before[0],
        after[1] - before[1],
        after[2] - before[2],
    )
}

/// P1's creature damages P2 (one of P0's opponents): P0 and P1, the
/// controller of the creature, each draw a card; P2 draws nothing.
#[test]
fn nelly_borca_you_and_the_attacking_controller_each_draw() {
    assert_eq!(nelly_borca(engine::types::player::PlayerId(2)), (1, 1, 0));
}

/// Control: P1's creature damages P0, who isn't P0's opponent: no trigger.
#[test]
fn nelly_borca_damage_to_you_draws_nothing() {
    assert_eq!(nelly_borca(P0), (0, 0, 0));
}

// ---------------------------------------------------------------------------
// Loamcrafter Faun
// ---------------------------------------------------------------------------

const LOAMCRAFTER_FAUN: &str = "When this creature enters, you may discard one or more land cards. When you do, return up to that many target nonland permanent cards from your graveyard to your hand.";

#[test]
fn loamcrafter_faun_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Loamcrafter Faun",
        &[],
        &["Creature"],
        &["Satyr", "Druid"],
        LOAMCRAFTER_FAUN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts Loamcrafter Faun with two lands and a Shock in hand, and two
/// creature cards plus a sorcery in the graveyard. `lands` is how many land
/// cards P0 discards. Returns (cards discarded, permanent cards returned to
/// hand, the sorcery stayed in the graveyard).
fn loamcrafter_faun(lands: usize) -> (usize, usize, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let l1 = scenario.add_land_to_hand(P0, "Forest").id();
    let l2 = scenario.add_land_to_hand(P0, "Mountain").id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let g1 = scenario
        .add_creature_to_graveyard(P0, "Grave Bear", 2, 2)
        .id();
    let g2 = scenario
        .add_creature_to_graveyard(P0, "Grave Ogre", 3, 3)
        .id();
    let sorcery = scenario
        .add_spell_to_graveyard(P0, "Grave Sorcery", false)
        .id();
    let faun = scenario
        .add_creature_to_hand_from_oracle(P0, "Loamcrafter Faun", 3, 3, LOAMCRAFTER_FAUN)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, faun), "cast Loamcrafter Faun");
    let chosen: Vec<ObjectId> = [l1, l2].into_iter().take(lands).collect();
    for _ in 0..30 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = |a: &GameAction| -> Option<usize> {
            match a {
                GameAction::SelectCards { cards } => {
                    if cards.iter().all(|c| chosen.contains(c)) && cards.len() == chosen.len() {
                        Some(100)
                    } else if cards.iter().all(|c| [g1, g2].contains(c)) {
                        Some(cards.len())
                    } else {
                        None
                    }
                }
                GameAction::ChooseTarget { target: Some(_) } => Some(60),
                _ => {
                    let dbg = format!("{a:?}");
                    if lands == 0 && dbg.contains("false") {
                        Some(50)
                    } else if lands > 0 && dbg.contains("true") {
                        Some(50)
                    } else {
                        Some(0)
                    }
                }
            }
        };
        let Some(action) = actions
            .iter()
            .filter_map(|a| pick(a).map(|s| (s, a.clone())))
            .max_by_key(|(s, _)| *s)
            .map(|(_, a)| a)
        else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
    let st = runner.state();
    let in_hand = |id: &ObjectId| st.objects.get(id).map(|o| o.zone) == Some(Zone::Hand);
    let discarded = [l1, l2, shock].iter().filter(|id| !in_hand(id)).count();
    let returned = [g1, g2].iter().filter(|id| in_hand(id)).count();
    let sorcery_stays = st.objects.get(&sorcery).map(|o| o.zone) == Some(Zone::Graveyard);
    (discarded, returned, sorcery_stays)
}

/// Discarding one land returns one nonland permanent card; the sorcery
/// isn't a permanent card and stays.
#[test]
fn loamcrafter_faun_one_land_returns_one_permanent_card() {
    assert_eq!(loamcrafter_faun(1), (1, 1, true));
}

/// Two lands return up to two.
#[test]
fn loamcrafter_faun_two_lands_return_two_permanent_cards() {
    assert_eq!(loamcrafter_faun(2), (2, 2, true));
}

/// Control: declining the discard returns nothing.
#[test]
fn loamcrafter_faun_declining_returns_nothing() {
    assert_eq!(loamcrafter_faun(0), (0, 0, true));
}

// ---------------------------------------------------------------------------
// Altar of the Pantheon
// ---------------------------------------------------------------------------

const ALTAR_OF_THE_PANTHEON: &str = "Your devotion to each color and each combination of colors is increased by one.\n{T}: Add one mana of any color. If you control a God, a Demigod, or a legendary enchantment, you gain 1 life.";

/// The mana ability alone (the devotion line is the open gap): its serial
/// "a God, a Demigod, or a legendary enchantment" condition parses.
#[test]
fn altar_of_the_pantheon_mana_ability_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Altar of the Pantheon",
        &[],
        &["Artifact"],
        &[],
        "{T}: Add one mana of any color. If you control a God, a Demigod, or a legendary enchantment, you gain 1 life.",
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// The full card keeps the devotion line as its only gap.
#[test]
fn altar_of_the_pantheon_only_the_devotion_line_is_open() {
    let gaps = gaps_with_subtypes(
        "Altar of the Pantheon",
        &[],
        &["Artifact"],
        &[],
        ALTAR_OF_THE_PANTHEON,
    );
    assert_eq!(gaps, vec!["Effect:unknown".to_string()]);
}

/// P0 controls Altar of the Pantheon and `other` (an enchantment, legendary
/// when `legendary`). Taps the Altar for mana. Returns P0's life gained.
fn altar_of_the_pantheon(legendary: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let altar = scenario
        .add_artifact_from_oracle(
            P0,
            "Altar of the Pantheon",
            "{T}: Add one mana of any color. If you control a God, a Demigod, or a legendary enchantment, you gain 1 life.",
        )
        .id();
    let mut other = scenario.add_enchantment_from_oracle(P0, "Shrine", "");
    if legendary {
        other.as_legendary();
    }
    let mut runner = scenario.build();
    let life = runner.state().players[0].life;
    let selection =
        engine::game::mana_sources::activatable_mana_source_selections(runner.state(), P0)
            .into_iter()
            .find(|row| row.source.object_id == altar)
            .expect("the Altar's mana ability is offered");
    let tap = GameAction::ActivateManaSource { selection };
    runner.act(tap).expect("tap the Altar for mana");
    settle(&mut runner);
    runner.state().players[0].life - life
}

/// With a legendary enchantment, tapping the Altar gains 1 life.
#[test]
fn altar_of_the_pantheon_gains_life_with_a_legendary_enchantment() {
    assert_eq!(altar_of_the_pantheon(true), 1);
}

/// Control: a nonlegendary enchantment is none of the three: no life.
#[test]
fn altar_of_the_pantheon_without_one_gains_nothing() {
    assert_eq!(altar_of_the_pantheon(false), 0);
}
