//! Cartas da fila de cobertura do motor (rodada I, 13h UTC de 16/12/2026,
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

const MELIRA: &str = "You can't get poison counters.\nCreatures you control can't have -1/-1 counters put on them.\nCreatures your opponents control lose infect.";

#[test]
fn melira_sylvok_outcast_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Melira, Sylvok Outcast",
        &[],
        &["Creature"],
        &["Human", "Rebel"],
        MELIRA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

const POISON_ALL: &str = "Each player gets two poison counters.";

/// P0 conjura "Each player gets two poison counters." com ou sem a Melira em
/// campo. Devolve (veneno de P0, veneno de P1).
fn poison_after(melira: bool) -> (u32, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if melira {
        scenario.add_creature_from_oracle(P0, "Melira, Sylvok Outcast", 2, 2, MELIRA);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Poison Rain", false, POISON_ALL)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast");
    answer_prompts(&mut runner);
    let state = runner.state();
    (
        state.players[0].poison_counters,
        state.players[1].poison_counters,
    )
}

#[test]
fn melira_keeps_her_controller_free_of_poison() {
    assert_eq!(poison_after(true), (0, 2));
}

#[test]
fn without_melira_both_players_get_poison() {
    assert_eq!(poison_after(false), (2, 2));
}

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

const TURN_THE_TABLES: &str = "All combat damage that would be dealt to you this turn is dealt to target attacking creature instead.";

#[test]
fn turn_the_tables_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Turn the Tables", &[], &["Instant"], &[], TURN_THE_TABLES);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 ataca P0 com um 3/3 e um 2/2. Com `cast`, P0 responde com Turn the
/// Tables mirando o 3/3. Devolve (vida de P0, zona do 3/3, dano no 2/2).
fn turn_the_tables_combat(cast: bool) -> (i32, Zone, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ogre = scenario.add_creature(P1, "Ogre", 3, 3).id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Turn the Tables", true, TURN_THE_TABLES)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (ogre, AttackTarget::Player(P0)),
            (bear, AttackTarget::Player(P0)),
        ])
        .expect("declare attackers");
    if cast {
        for _ in 0..4 {
            match runner.state().waiting_for {
                WaitingFor::Priority { player } if player == P0 => break,
                WaitingFor::Priority { .. } => {
                    runner.act(GameAction::PassPriority).expect("pass to P0");
                }
                _ => break,
            }
        }
        assert!(try_cast(&mut runner, spell), "cast Turn the Tables");
        for _ in 0..6 {
            if let WaitingFor::TargetSelection { .. } = runner.state().waiting_for {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(ogre)),
                    })
                    .expect("target the Ogre");
            } else {
                break;
            }
        }
        answer_prompts(&mut runner);
    }
    // P0 não tem criaturas: não há passo de bloqueio a declarar.
    let _ = runner.combat_damage();
    let state = runner.state();
    (
        state.players[0].life,
        state.objects[&ogre].zone,
        state.objects[&bear].damage_marked,
    )
}

#[test]
fn turn_the_tables_sends_all_combat_damage_to_the_target_attacker() {
    // 3 + 2 de dano de combate iam para P0; vão todos para o Ogre (5 ≥ 3).
    let (life, ogre_zone, bear_damage) = turn_the_tables_combat(true);
    assert_eq!(life, 20, "P0 não toma dano de combate");
    assert_eq!(ogre_zone, Zone::Graveyard, "o Ogre leva os 5 e morre");
    assert_eq!(bear_damage, 0, "o outro atacante não é o alvo");
}

#[test]
fn without_turn_the_tables_the_defender_takes_the_damage() {
    let (life, ogre_zone, _) = turn_the_tables_combat(false);
    assert_eq!(life, 15);
    assert_eq!(ogre_zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Darksteel Garrison — "Fortified land has indestructible." (CR 301.6 +
// CR 702.67a: "fortified" is the land this Fortification is attached to)
// ---------------------------------------------------------------------------

const DARKSTEEL_GARRISON: &str = "Fortified land has indestructible.\nWhenever fortified land becomes tapped, target creature gets +1/+1 until end of turn.\nFortify {3}";

#[test]
fn darksteel_garrison_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Darksteel Garrison",
        &["Fortify {3}"],
        &["Artifact"],
        &["Fortification"],
        DARKSTEEL_GARRISON,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

const DESTROY_LAND: &str = "Destroy target land.";

/// Duas terras de P0; a Garrison fortifica a primeira quando `attached`. P0
/// conjura "Destroy target land." na primeira. Devolve a zona dela.
fn garrison_land_after_destroy(attached: bool) -> Zone {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let land = scenario.add_land(P0, "Plains").id();
    let garrison = scenario
        .add_artifact_from_oracle(P0, "Darksteel Garrison", DARKSTEEL_GARRISON)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Stone Rain", false, DESTROY_LAND)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&garrison).unwrap();
        obj.card_types.subtypes.push("Fortification".to_string());
        obj.base_card_types = obj.card_types.clone();
    }
    if attached {
        engine::game::effects::attach::attach_to(runner.state_mut(), garrison, land);
        assert_eq!(
            runner.state().objects[&garrison]
                .attached_to
                .and_then(|t| t.as_object()),
            Some(land),
            "a Garrison fortifica a terra"
        );
    }
    assert!(try_cast(&mut runner, spell), "cast");
    for _ in 0..6 {
        if let WaitingFor::TargetSelection { .. } = runner.state().waiting_for {
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(land)),
                })
                .expect("target the land");
        } else {
            break;
        }
    }
    answer_prompts(&mut runner);
    runner.state().objects[&land].zone
}

#[test]
fn darksteel_garrison_makes_the_fortified_land_indestructible() {
    assert_eq!(garrison_land_after_destroy(true), Zone::Battlefield);
}

#[test]
fn unattached_garrison_does_not_protect_the_land() {
    assert_eq!(garrison_land_after_destroy(false), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Invincible Hymn — "Count the number of cards in your library. Your life total
// becomes that number." (CR 119.5)
// ---------------------------------------------------------------------------

const INVINCIBLE_HYMN: &str =
    "Count the number of cards in your library. Your life total becomes that number.";

#[test]
fn invincible_hymn_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Invincible Hymn", &[], &["Sorcery"], &[], INVINCIBLE_HYMN);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn life_after_hymn(library: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..library {
        scenario.add_card_to_library_top(P0, &format!("Library {i}"));
    }
    for i in 0..3 {
        scenario.add_card_to_library_top(P1, &format!("Theirs {i}"));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Invincible Hymn", false, INVINCIBLE_HYMN)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast");
    answer_prompts(&mut runner);
    runner.state().players[0].life
}

#[test]
fn invincible_hymn_sets_life_to_the_library_size() {
    assert_eq!(life_after_hymn(37), 37);
}

#[test]
fn invincible_hymn_can_also_lower_life() {
    // O grimório do oponente (3) não conta.
    assert_eq!(life_after_hymn(7), 7);
}

// ---------------------------------------------------------------------------
// Tide of War — "If you win the flip, each blocking creature is sacrificed by
// its controller. If you lose the flip, each blocked creature is sacrificed by
// its controller." (CR 701.21a)
// ---------------------------------------------------------------------------

const TIDE_OF_WAR: &str = "Whenever one or more creatures block, flip a coin. If you win the flip, each blocking creature is sacrificed by its controller. If you lose the flip, each blocked creature is sacrificed by its controller.";

#[test]
fn tide_of_war_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Tide of War", &[], &["Enchantment"], &[], TIDE_OF_WAR);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn tide_of_war_sacrifices_either_the_blockers_or_the_blocked() {
    use engine::game::combat::AttackTarget;
    let mut outcomes = std::collections::HashSet::new();
    for seed in 0..12u64 {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Tide of War", TIDE_OF_WAR);
        let blocked = scenario.add_creature(P1, "Blocked Ogre", 3, 3).id();
        let unblocked = scenario.add_creature(P1, "Free Runner", 2, 2).id();
        let blocker = scenario.add_creature(P0, "Wall", 0, 4).id();
        let idle = scenario.add_creature(P0, "Idle Bear", 2, 2).id();
        let mut runner = scenario.build();
        runner.state_mut().rng = engine::types::game_state::GameRng::seed_from_u64(seed);
        runner.state_mut().active_player = P1;
        runner.advance_to_combat();
        runner
            .declare_attackers(&[
                (blocked, AttackTarget::Player(P0)),
                (unblocked, AttackTarget::Player(P0)),
            ])
            .expect("declare attackers");
        for _ in 0..8 {
            if runner.waiting_for_kind() == "DeclareBlockers" {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("pass to blockers");
        }
        runner
            .declare_blockers(&[(blocker, blocked)])
            .expect("block");
        answer_prompts(&mut runner);
        let state = runner.state();
        let gone = |id: ObjectId| state.objects[&id].zone == Zone::Graveyard;
        assert!(
            gone(blocker) != gone(blocked),
            "seed {seed}: só a bloqueadora OU só a bloqueada é sacrificada"
        );
        assert!(!gone(unblocked), "seed {seed}: atacante não bloqueado fica");
        assert!(!gone(idle), "seed {seed}: quem não bloqueou fica");
        outcomes.insert(gone(blocker));
    }
    assert_eq!(
        outcomes.len(),
        2,
        "as duas faces da moeda aparecem nas sementes"
    );
}
