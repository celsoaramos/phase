//! Cartas da fila de cobertura do motor (rodada das 12h UTC de 15/12/2026,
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
// Urborg — "{T}: Target creature loses first strike or swampwalk until end of
// turn." (CR 608.2d: quem ativa escolhe qual das duas)
// ---------------------------------------------------------------------------

const URBORG: &str =
    "{T}: Add {B}.\n{T}: Target creature loses first strike or swampwalk until end of turn.";

#[test]
fn urborg_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Urborg", &[], &["Legendary", "Land"], &[], URBORG);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ativa Urborg no 2/2 com first strike e swampwalk e responde a escolha com a
/// opção de índice `pick`. Devolve (tem first strike, tem landwalk).
fn urborg_choose(pick: usize) -> (bool, bool) {
    use engine::types::keywords::{Keyword, KeywordKind};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let urborg = scenario.add_land_from_oracle(P0, "Urborg", URBORG).id();
    let knight = scenario
        .add_creature_from_oracle(P1, "Bog Knight", 2, 2, "First strike\nSwampwalk")
        .id();
    let mut runner = scenario.build();
    runner
        .activate(urborg, 1)
        .target_object(knight)
        .stop_at_optional()
        .try_resolve()
        .ok();
    for _ in 0..12 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        assert!(
            matches!(waiting, WaitingFor::ChooseOneOfBranch { .. }),
            "{waiting:?}"
        );
        runner
            .act(GameAction::ChooseBranch { index: pick })
            .expect("choose");
    }
    let obj = &runner.state().objects[&knight];
    (
        obj.has_keyword(&Keyword::FirstStrike),
        obj.has_keyword_kind(KeywordKind::Landwalk),
    )
}

#[test]
fn urborg_removes_only_the_chosen_keyword() {
    // Ramo 0 = perde first strike; ramo 1 = perde swampwalk. Cada escolha
    // é o controle da outra: a palavra-chave não escolhida fica.
    assert_eq!(urborg_choose(0), (false, true));
    assert_eq!(urborg_choose(1), (true, false));
}

// ---------------------------------------------------------------------------
// Thrasta, Tempest's Roar — "This spell costs {3} less to cast for each other
// spell cast this turn." (CR 601.2f; a contagem é de todos os jogadores)
// ---------------------------------------------------------------------------

const THRASTA_COST: &str = "This spell costs {3} less to cast for each other spell cast this turn.";

#[test]
fn thrasta_cost_line_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Thrasta, Tempest's Roar",
        &[],
        &["Legendary", "Creature"],
        &["Dinosaur"],
        THRASTA_COST,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Conjura `before` mágicas grátis, põe {G}{G} + `generic` manas verdes na
/// reserva e tenta conjurar Thrasta ({10}{G}{G}).
fn thrasta_castable_after(before: usize, generic: usize) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut freebies = Vec::new();
    for i in 0..before {
        freebies.push(
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    &format!("Freebie {i}"),
                    true,
                    "You gain 1 life.",
                )
                .with_mana_cost(ManaCost::Cost {
                    shards: vec![],
                    generic: 0,
                })
                .id(),
        );
    }
    let thrasta = scenario
        .add_creature_to_hand_from_oracle(P0, "Thrasta, Tempest's Roar", 7, 7, THRASTA_COST)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 10,
        })
        .id();
    let mut runner = scenario.build();
    for spell in freebies {
        runner.cast(spell).commit();
        runner.resolve_top();
    }
    fund(&mut runner, ManaType::Green, 2 + generic);
    try_cast(&mut runner, thrasta)
}

#[test]
fn thrasta_costs_three_less_for_each_spell_cast_this_turn() {
    // Duas mágicas antes: {10}{G}{G} − {6} = {4}{G}{G}.
    assert!(
        thrasta_castable_after(2, 4),
        "6 manas pagam com 2 mágicas antes"
    );
    // A própria Thrasta não conta: com 3 manas a menos não dá.
    assert!(
        !thrasta_castable_after(2, 3),
        "5 manas não pagam {{4}}{{G}}{{G}}"
    );
}

#[test]
fn thrasta_one_spell_only_reduces_three() {
    // Controle: uma mágica só = {7}{G}{G}; 6 manas não pagam.
    assert!(!thrasta_castable_after(1, 4));
    assert!(thrasta_castable_after(1, 7));
}

// ---------------------------------------------------------------------------
// Pollywog Symbiote — "Each creature spell you cast costs {1} less to cast if
// it has mutate." (CR 601.2f + CR 702.140a)
// ---------------------------------------------------------------------------

const POLLYWOG: &str = "Each creature spell you cast costs {1} less to cast if it has mutate.\nWhenever you cast a creature spell, if it has mutate, draw a card, then discard a card.";

#[test]
fn pollywog_symbiote_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Pollywog Symbiote", &[], &["Creature"], &["Frog"], POLLYWOG);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Com a Pollywog no campo, tenta conjurar (sem mutar) uma criatura de custo
/// {3}{G} usando só {2}{G}.
fn pollywog_discounts(creature_text: &str) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Pollywog Symbiote", 1, 3, POLLYWOG);
    let spell = scenario
        .add_creature_to_hand_from_oracle(P0, "Test Beast", 4, 4, creature_text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 3,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Green, 3);
    try_cast(&mut runner, spell)
}

#[test]
fn pollywog_symbiote_discounts_mutate_creature_spells() {
    assert!(pollywog_discounts("Mutate {1}{G}{G}\nReach, trample"));
}

#[test]
fn pollywog_symbiote_does_not_discount_other_creatures() {
    // Controle: a mesma criatura sem mutar custa {3}{G} cheio.
    assert!(!pollywog_discounts("Reach, trample"));
}

// ---------------------------------------------------------------------------
// Homing Lightning — "deals 4 damage to target creature and each other
// creature with the same name as that creature." (CR 201.2)
// ---------------------------------------------------------------------------

const HOMING_LIGHTNING: &str = "Homing Lightning deals 4 damage to target creature and each other creature with the same name as that creature.";

#[test]
fn homing_lightning_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Homing Lightning", &[], &["Instant"], &[], HOMING_LIGHTNING);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn homing_lightning_hits_every_creature_with_the_targets_name_once() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario
        .add_creature_from_oracle(P1, "Big Ox", 5, 5, "")
        .id();
    let twin = scenario
        .add_creature_from_oracle(P1, "Big Ox", 5, 5, "")
        .id();
    let my_twin = scenario
        .add_creature_from_oracle(P0, "Big Ox", 5, 5, "")
        .id();
    let other = scenario
        .add_creature_from_oracle(P1, "Hill Giant", 5, 5, "")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Homing Lightning", true, HOMING_LIGHTNING)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Red, 3);
    runner.cast(spell).target_object(target).commit();
    runner.resolve_top();
    let damage = |id: ObjectId| runner.state().objects[&id].damage_marked;
    // O alvo leva 4 uma vez só (não 8), e todo "Big Ox" de qualquer lado leva 4.
    assert_eq!(damage(target), 4);
    assert_eq!(damage(twin), 4);
    assert_eq!(damage(my_twin), 4);
    // Controle: a criatura de outro nome não leva nada.
    assert_eq!(damage(other), 0);
}

// ---------------------------------------------------------------------------
// Devouring Hellion — "As this creature enters, you may sacrifice any number of
// creatures and/or planeswalkers. If you do, it enters with twice that many
// +1/+1 counters on it." O jogo já funcionava (testes de comportamento em
// `mf_relatos_1117_a.rs`: sacrificar dois = 4 marcadores; recusar = 0); a
// cobertura ainda acusava o "you may" e o "if you do" como engolidos.
// ---------------------------------------------------------------------------

const DEVOURING_HELLION: &str = "As this creature enters, you may sacrifice any number of creatures and/or planeswalkers. If you do, it enters with twice that many +1/+1 counters on it.";

#[test]
fn devouring_hellion_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Devouring Hellion",
        &[],
        &["Creature"],
        &["Hellion"],
        DEVOURING_HELLION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn unrepresented_if_after_a_return_stays_a_gap() {
    // Controle: o reconhecimento é da forma "sacrifique até N + marcadores pela
    // contagem"; um "if" que o parser não representa continua lacuna.
    // (Era Long Rest, que passou a ler na rodada de 16/12, e depois Flood of
    // Tears, que passou a ler na rodada das 11h de 16/12; o exemplo agora é uma
    // comparação entre jogadores, que o parser não representa.)
    let text = "Return all nonland permanents to their owners' hands. If an opponent returned more permanents than you this way, you may put a permanent card from your hand onto the battlefield.";
    let gaps = gaps_with_subtypes("Synthetic Flood", &[], &["Sorcery"], &[], text);
    assert!(
        !gaps.is_empty(),
        "the unrepresented comparison should still have a gap"
    );
}

// ---------------------------------------------------------------------------
// Skeletal Swarming — "At the beginning of your end step, create a tapped 1/1
// black Skeleton creature token. If a creature died this turn, create an
// additional tapped 1/1 black Skeleton creature token." (CR 111.1)
// ---------------------------------------------------------------------------

const SKELETAL_SWARMING: &str = "Each Skeleton you control has trample, attacks each combat if able, and gets +X/+0, where X is the number of other Skeletons you control.\nAt the beginning of your end step, create a tapped 1/1 black Skeleton creature token. If a creature died this turn, create an additional tapped 1/1 black Skeleton creature token.";

#[test]
fn skeletal_swarming_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Skeletal Swarming",
        &[],
        &["Enchantment"],
        &[],
        SKELETAL_SWARMING,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Passa até a etapa final com Skeletal Swarming e conta os Esqueletos
/// criados; com `kill`, uma criatura morre antes.
fn skeletons_after_end_step(kill: bool) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Skeletal Swarming", SKELETAL_SWARMING);
    let bear = scenario
        .add_creature_from_oracle(P1, "Grizzly Bears", 2, 2, "")
        .id();
    let murder = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    if kill {
        runner.cast(murder).target_object(bear).commit();
        runner.resolve_top();
        assert_eq!(zone_of(&runner, bear), Zone::Graveyard);
    }
    runner.advance_to_phase(Phase::End);
    runner.advance_until_stack_empty();
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Skeleton" && o.controller == P0)
        .count()
}

#[test]
fn skeletal_swarming_makes_an_additional_skeleton_after_a_death() {
    assert_eq!(skeletons_after_end_step(true), 2);
}

#[test]
fn skeletal_swarming_makes_one_skeleton_without_a_death() {
    assert_eq!(skeletons_after_end_step(false), 1);
}

/// Dois Esqueletos com Skeletal Swarming: cada um tem atropelar, +1/+0 pelo
/// outro, e precisa atacar. Devolve (poder, atropelar, declarar ninguém foi
/// aceito).
fn skeleton_board(with_swarming: bool) -> (i32, bool, bool) {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if with_swarming {
        scenario.add_enchantment_from_oracle(P0, "Skeletal Swarming", SKELETAL_SWARMING);
    }
    let a = scenario
        .add_creature_from_oracle(P0, "Skeleton A", 1, 1, "")
        .with_subtypes(vec!["Skeleton"])
        .id();
    scenario
        .add_creature_from_oracle(P0, "Skeleton B", 1, 1, "")
        .with_subtypes(vec!["Skeleton"]);
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    let power = power_of(&runner, a);
    let trample = runner.state().objects[&a].has_keyword(&Keyword::Trample);
    let empty_ok = runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![],
            bands: vec![],
        })
        .is_ok();
    (power, trample, empty_ok)
}

#[test]
fn skeletal_swarming_skeletons_get_trample_power_and_must_attack() {
    let (power, trample, empty_ok) = skeleton_board(true);
    assert_eq!(power, 2, "+1/+0 pelo outro Esqueleto");
    assert!(trample);
    assert!(!empty_ok, "Esqueletos atacam se puderem");
}

#[test]
fn skeletons_without_swarming_are_plain() {
    // Controle: sem o encantamento, 1/1 sem atropelar e sem obrigação.
    assert_eq!(skeleton_board(false), (1, false, true));
}

// ---------------------------------------------------------------------------
// Can't Stay Away — "Return target creature card with mana value 3 or less
// from your graveyard to the battlefield. It gains \"If this creature would
// die, exile it instead.\"" (CR 614.1a)
// ---------------------------------------------------------------------------

const CANT_STAY_AWAY: &str = "Return target creature card with mana value 3 or less from your graveyard to the battlefield. It gains \"If this creature would die, exile it instead.\"\nFlashback {3}{W}{B}";

#[test]
fn cant_stay_away_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Can't Stay Away", &[], &["Sorcery"], &[], CANT_STAY_AWAY);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn cant_stay_away_exiles_the_returned_creature_when_it_dies() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let returned = scenario
        .add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let plain = scenario
        .add_creature_from_oracle(P0, "Hill Giant", 3, 3, "")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Can't Stay Away", false, CANT_STAY_AWAY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let murder = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let murder2 = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(returned).commit();
    runner.resolve_top();
    assert_eq!(zone_of(&runner, returned), Zone::Battlefield);
    runner.cast(murder).target_object(returned).commit();
    runner.resolve_top();
    assert_eq!(zone_of(&runner, returned), Zone::Exile, "morre → exílio");
    // Controle: outra criatura que não ganhou a habilidade vai ao cemitério.
    runner.cast(murder2).target_object(plain).commit();
    runner.resolve_top();
    assert_eq!(zone_of(&runner, plain), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Urborg Lhurgoyf — "As this creature enters, mill three cards for each time
// it was kicked." (CR 614.1c + CR 702.33)
// ---------------------------------------------------------------------------

const URBORG_LHURGOYF: &str = "Kicker {U} and/or {B} (You may pay an additional {U} and/or {B} as you cast this spell.)\nAs this creature enters, mill three cards for each time it was kicked.\nUrborg Lhurgoyf's power is equal to the number of creature cards in your graveyard and its toughness is equal to that number plus 1.";

#[test]
fn urborg_lhurgoyf_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Urborg Lhurgoyf",
        &["Kicker:{U}", "Kicker:{B}"],
        &["Creature"],
        &["Lhurgoyf"],
        URBORG_LHURGOYF,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Conjura Urborg Lhurgoyf pagando `kicks` dos dois kickers e devolve quantas
/// cartas foram do grimório para o cemitério.
fn urborg_lhurgoyf_milled(kicks: u32) -> usize {
    use engine::types::ability::{AbilityCost, AdditionalCost, AdditionalCostRepeatability};
    use engine::types::game_state::CastPaymentMode;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lhurgoyf = scenario
        .add_creature_to_hand_from_oracle(P0, "Urborg Lhurgoyf", 0, 1, URBORG_LHURGOYF)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .with_additional_cost(AdditionalCost::Kicker {
            costs: vec![
                AbilityCost::Mana {
                    cost: ManaCost::Cost {
                        generic: 0,
                        shards: vec![ManaCostShard::Blue],
                    },
                },
                AbilityCost::Mana {
                    cost: ManaCost::Cost {
                        generic: 0,
                        shards: vec![ManaCostShard::Black],
                    },
                },
            ],
            repeatability: AdditionalCostRepeatability::Once,
        })
        .id();
    for i in 0..10 {
        scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Blue, 1);
    fund(&mut runner, ManaType::Black, 1);
    let card = runner.state().objects[&lhurgoyf].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: lhurgoyf,
            card_id: card,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    let mut paid = 0u32;
    for _ in 0..4 {
        if !matches!(
            runner.state().waiting_for,
            WaitingFor::OptionalCostChoice { .. }
        ) {
            break;
        }
        let pay = paid < kicks;
        runner
            .act(GameAction::DecideOptionalCost {
                index: if pay { 0 } else { 1 },
            })
            .expect("kicker");
        if pay {
            paid += 1;
        }
    }
    assert_eq!(paid, kicks, "reach guard");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, lhurgoyf), Zone::Battlefield, "reach guard");
    runner.state().players[0].graveyard.len()
}

#[test]
fn urborg_lhurgoyf_mills_three_per_kick() {
    assert_eq!(urborg_lhurgoyf_milled(2), 6);
    assert_eq!(urborg_lhurgoyf_milled(1), 3);
}

#[test]
fn urborg_lhurgoyf_unkicked_mills_nothing() {
    assert_eq!(urborg_lhurgoyf_milled(0), 0);
}
