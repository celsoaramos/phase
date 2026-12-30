//! Cartas da fila de cobertura do motor (rodada das 15h UTC de 15/12/2026,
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
// Relic Axe — "Equipped creature gets +1/+1. If it's a Warrior, it gets +2/+1
// instead." (CR 613.4c). Antes a frase do "instead" virava um bônus na
// própria Axe.
// ---------------------------------------------------------------------------

const RELIC_AXE: &str = "When this Equipment enters, attach it to target creature you control.\nEquipped creature gets +1/+1. If it's a Warrior, it gets +2/+1 instead.\nEquip {2}";

#[test]
fn relic_axe_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Relic Axe", &[], &["Artifact"], &["Equipment"], RELIC_AXE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Uma criatura 1/1 (Warrior ou não) equipada com a Relic Axe. Devolve P/T.
fn relic_axe_bonus(warrior: bool) -> (i32, i32) {
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut holder = scenario.add_creature_from_oracle(P0, "Holder", 1, 1, "");
    if warrior {
        holder.with_subtypes(vec!["Warrior"]);
    }
    let holder = holder.id();
    let axe = scenario
        .add_artifact_from_oracle(P0, "Relic Axe", RELIC_AXE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.objects.get_mut(&axe).unwrap().attached_to = Some(AttachTarget::Object(holder));
    state
        .objects
        .get_mut(&holder)
        .unwrap()
        .attachments
        .push(axe);
    state.layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&holder];
    (
        obj.power.unwrap_or_default(),
        obj.toughness.unwrap_or_default(),
    )
}

#[test]
fn relic_axe_gives_a_warrior_plus_two_plus_one() {
    assert_eq!(relic_axe_bonus(true), (3, 2));
}

#[test]
fn relic_axe_gives_a_non_warrior_plus_one_plus_one() {
    assert_eq!(relic_axe_bonus(false), (2, 2));
}

// ---------------------------------------------------------------------------
// Final-Word Phantom — "During each opponent's end step, you may cast spells
// as though they had flash." (CR 601.3b + CR 513.1)
// ---------------------------------------------------------------------------

const FINAL_WORD_PHANTOM: &str =
    "Flash\nFlying\nDuring each opponent's end step, you may cast spells as though they had flash.";

#[test]
fn final_word_phantom_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Final-Word Phantom",
        &["Flash", "Flying"],
        &["Creature"],
        &["Spirit"],
        FINAL_WORD_PHANTOM,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla a Phantom e tenta conjurar um feitiço de custo zero com a
/// prioridade, na fase dada e no turno de `active`.
fn phantom_lets_sorcery(phase: Phase, active: engine::types::player::PlayerId) -> bool {
    let free = ManaCost::Cost {
        shards: vec![],
        generic: 0,
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    scenario.add_creature_from_oracle(P0, "Final-Word Phantom", 2, 2, FINAL_WORD_PHANTOM);
    let sorcery = scenario
        .add_spell_to_hand_from_oracle(P0, "Late Sorcery", false, "You gain 1 life.")
        .with_mana_cost(free)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().active_player = active;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    try_cast(&mut runner, sorcery)
}

#[test]
fn final_word_phantom_flashes_sorceries_in_an_opponents_end_step() {
    assert!(phantom_lets_sorcery(Phase::End, P1));
}

#[test]
fn final_word_phantom_does_not_flash_in_its_controllers_end_step() {
    assert!(!phantom_lets_sorcery(Phase::End, P0));
}

#[test]
fn final_word_phantom_does_not_flash_in_an_opponents_main_phase() {
    assert!(!phantom_lets_sorcery(Phase::PreCombatMain, P1));
}

// ---------------------------------------------------------------------------
// Ghostfire Blade — "This Equipment's equip ability costs {2} less to activate
// if it targets a colorless creature." (CR 602.2b + CR 115.9b)
// ---------------------------------------------------------------------------

const GHOSTFIRE_BLADE: &str = "Equipped creature gets +2/+2.\nEquip {3}\nThis Equipment's equip ability costs {2} less to activate if it targets a colorless creature.";

#[test]
fn ghostfire_blade_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Ghostfire Blade",
        &[],
        &["Artifact"],
        &["Equipment"],
        GHOSTFIRE_BLADE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Com `mana` incolores na reserva, tenta equipar a Ghostfire Blade numa
/// criatura incolor (artefato) ou verde. Devolve se a ativação foi paga.
fn ghostfire_equip(colorless: bool, mana: usize) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let blade = scenario
        .add_artifact_from_oracle(P0, "Ghostfire Blade", GHOSTFIRE_BLADE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let holder = if colorless {
        scenario
            .add_creature_from_oracle(P0, "Clockwork Drone", 1, 1, "")
            .as_artifact_creature()
            .id()
    } else {
        scenario
            .add_creature_from_oracle(P0, "Green Bear", 2, 2, "")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Green],
                generic: 1,
            })
            .id()
    };
    let mut runner = scenario.build();
    let equip = runner.state().objects[&blade]
        .abilities
        .iter()
        .position(|a| {
            a.description
                .as_deref()
                .is_some_and(|d| d.starts_with("Equip"))
        })
        .unwrap_or_else(|| {
            panic!(
                "equip ability: {:?}",
                runner.state().objects[&blade].abilities
            )
        });
    fund(&mut runner, ManaType::Colorless, mana);
    let paid = runner
        .activate(blade, equip)
        .target_object(holder)
        .try_resolve()
        .is_ok();
    paid && runner.state().objects[&blade].attached_to.is_some()
}

#[test]
fn ghostfire_blade_equips_a_colorless_creature_for_one() {
    assert!(ghostfire_equip(true, 1));
}

#[test]
fn ghostfire_blade_still_costs_three_for_a_colored_creature() {
    assert!(!ghostfire_equip(false, 1));
    // Controle: com {3} a mesma criatura verde é equipada.
    assert!(ghostfire_equip(false, 3));
}

// ---------------------------------------------------------------------------
// Elfhame Sanctuary — "At the beginning of your upkeep, you may search your
// library for a basic land card … If you do, you skip your draw step this
// turn." (CR 614.10)
// ---------------------------------------------------------------------------

const ELFHAME_SANCTUARY: &str = "At the beginning of your upkeep, you may search your library for a basic land card, reveal that card, put it into your hand, then shuffle. If you do, you skip your draw step this turn.";

#[test]
fn elfhame_sanctuary_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Elfhame Sanctuary",
        &[],
        &["Enchantment"],
        &[],
        ELFHAME_SANCTUARY,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Upkeep de P0 com a Sanctuary; `search` aceita ou recusa a busca. Devolve
/// (cartas na mão na fase principal, Floresta foi para a mão).
fn elfhame_upkeep(search: bool) -> (usize, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.add_enchantment_from_oracle(P0, "Elfhame Sanctuary", ELFHAME_SANCTUARY);
    scenario.add_card_to_library_top(P0, "Filler One");
    scenario.add_card_to_library_top(P0, "Filler Two");
    let forest = scenario
        .add_land_to_library_top(P0, "Forest")
        .with_subtypes(vec!["Forest"])
        .id();
    scenario.add_card_to_library_top(P0, "Filler Three");
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&forest).unwrap();
        obj.card_types
            .supertypes
            .push(engine::types::card_type::Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    runner.state_mut().active_player = P0;
    // CR 103.8a: fora do 1º turno, para a compra normal acontecer.
    runner.state_mut().turn_number = 3;
    runner.advance_to_phase(Phase::Upkeep);
    for _ in 0..24 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: search })
                    .expect("decide");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::SelectCards { cards } if cards.contains(&forest)))
                    .cloned()
                    .or_else(|| actions.into_iter().next())
                    .expect("an action");
                runner.act(pick).expect("answer");
            }
        }
    }
    for _ in 0..16 {
        if runner.state().phase == Phase::PreCombatMain {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass to main");
    }
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    let hand = runner.state().players[0].hand.len();
    (hand, zone_of(&runner, forest) == Zone::Hand)
}

#[test]
fn elfhame_sanctuary_search_skips_the_draw_step() {
    assert_eq!(elfhame_upkeep(true), (1, true));
}

#[test]
fn elfhame_sanctuary_declined_still_draws() {
    let (hand, forest_in_hand) = elfhame_upkeep(false);
    assert_eq!(hand, 1);
    assert!(!forest_in_hand);
}

// ---------------------------------------------------------------------------
// Lullmage's Domination — "This spell costs {3} less to cast if it targets a
// creature whose controller has eight or more cards in their graveyard."
// (CR 601.2f + CR 109.4)
// ---------------------------------------------------------------------------

const LULLMAGES_DOMINATION: &str = "This spell costs {3} less to cast if it targets a creature whose controller has eight or more cards in their graveyard.\nGain control of target creature with mana value X.";

#[test]
fn lullmages_domination_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Lullmage's Domination",
        &[],
        &["Sorcery"],
        &[],
        LULLMAGES_DOMINATION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 tem `graveyard` cartas no cemitério e um Urso de valor de mana 2; P0 tem
/// só {U}{U} e conjura a Domination com X = 2 mirando o Urso. Devolve se P0
/// ficou com o Urso.
fn lullmage_steals_with_uu(graveyard: usize) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario
        .add_creature_from_oracle(P1, "Grizzly Bears", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    for i in 0..graveyard {
        scenario.add_creature_to_graveyard(P1, &format!("Dead {i}"), 1, 1);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Lullmage's Domination", false, LULLMAGES_DOMINATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Blue, 2);
    let cast = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        runner.cast(spell).x(2).target_object(bear).commit();
    }))
    .is_ok();
    if !cast {
        return false;
    }
    runner.resolve_top();
    runner.state().objects[&bear].controller == P0
}

#[test]
fn lullmages_domination_costs_three_less_against_a_full_graveyard() {
    assert!(lullmage_steals_with_uu(8));
}

#[test]
fn lullmages_domination_full_price_below_eight_cards() {
    assert!(!lullmage_steals_with_uu(7));
}

// ---------------------------------------------------------------------------
// Glissa Sunseeker — "{T}: Destroy target artifact if its mana value is equal
// to the amount of unspent mana you have." (CR 106.4 + CR 608.2c). Antes a
// condição era engolida e destruía qualquer artefato.
// ---------------------------------------------------------------------------

const GLISSA_SUNSEEKER: &str = "First strike\n{T}: Destroy target artifact if its mana value is equal to the amount of unspent mana you have.";

#[test]
fn glissa_sunseeker_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Glissa Sunseeker",
        &["First strike"],
        &["Creature"],
        &["Phyrexian", "Elf"],
        GLISSA_SUNSEEKER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 ativa a Glissa num artefato de valor de mana 2 com `floating` manas na
/// reserva. Devolve a zona do artefato depois de resolver.
fn glissa_with_floating(floating: usize) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let glissa = scenario
        .add_creature_from_oracle(P0, "Glissa Sunseeker", 3, 5, GLISSA_SUNSEEKER)
        .id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Two Drop Relic", "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Green, floating);
    let ability = runner.state().objects[&glissa]
        .abilities
        .iter()
        .position(|a| {
            a.description
                .as_deref()
                .is_some_and(|d| d.starts_with("{T}"))
        })
        .expect("tap ability");
    runner
        .activate(glissa, ability)
        .target_object(relic)
        .resolve();
    zone_of(&runner, relic)
}

#[test]
fn glissa_sunseeker_destroys_when_mana_value_matches_unspent_mana() {
    assert_eq!(glissa_with_floating(2), Zone::Graveyard);
}

#[test]
fn glissa_sunseeker_spares_the_artifact_when_mana_differs() {
    assert_eq!(glissa_with_floating(1), Zone::Battlefield);
    assert_eq!(glissa_with_floating(3), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Linvala, Shield of Sea Gate — "… choose target nonland permanent an opponent
// controls. Until your next turn, it can't attack or block, and its activated
// abilities can't be activated." (CR 602.5 + CR 611.2a)
// ---------------------------------------------------------------------------

const LINVALA_SHIELD: &str = "Flying\nAt the beginning of combat on your turn, if you have a full party, choose target nonland permanent an opponent controls. Until your next turn, it can't attack or block, and its activated abilities can't be activated.";

#[test]
fn linvala_shield_of_sea_gate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Linvala, Shield of Sea Gate",
        &["Flying"],
        &["Creature"],
        &["Angel", "Wizard"],
        LINVALA_SHIELD,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn linvala_locks_the_permanent_until_its_controllers_next_turn() {
    let pinger = "{T}: You gain 1 life.";
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Linvala, Shield of Sea Gate", 3, 3, LINVALA_SHIELD)
        .with_subtypes(vec!["Angel", "Wizard"]);
    scenario
        .add_creature_from_oracle(P0, "Party Cleric", 1, 1, "")
        .with_subtypes(vec!["Human", "Cleric"]);
    scenario
        .add_creature_from_oracle(P0, "Party Rogue", 1, 1, "")
        .with_subtypes(vec!["Human", "Rogue"]);
    scenario
        .add_creature_from_oracle(P0, "Party Warrior", 1, 1, "")
        .with_subtypes(vec!["Human", "Warrior"]);
    let locked = scenario
        .add_creature_from_oracle(P1, "Locked Healer", 1, 1, pinger)
        .id();
    let free = scenario
        .add_creature_from_oracle(P1, "Free Healer", 1, 1, pinger)
        .id();
    for player in [P0, P1] {
        for i in 0..3 {
            scenario.add_card_to_library_top(player, &format!("Library Card {i}"));
        }
    }
    let mut runner = scenario.build();
    runner.state_mut().active_player = P0;
    runner.state_mut().turn_number = 3;
    // Passa até o começo do combate de P0; o gatilho mira o Locked Healer.
    for _ in 0..40 {
        let state = runner.state();
        if state.active_player == P1 && state.phase == Phase::PreCombatMain {
            break;
        }
        match &state.waiting_for {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attack");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no block");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{locked:?}")))
                    .cloned()
                    .or_else(|| actions.into_iter().next())
                    .unwrap_or_else(|| {
                        panic!(
                            "no action at {:?} {:?}: {:?}",
                            runner.state().active_player,
                            runner.state().phase,
                            runner.state().waiting_for
                        )
                    });
                runner.act(pick).expect("answer");
            }
        }
    }
    let state = runner.state();
    assert_eq!(
        (state.active_player, state.phase),
        (P1, Phase::PreCombatMain)
    );
    let activations: Vec<ObjectId> = engine::ai_support::legal_actions(state)
        .into_iter()
        .filter_map(|a| match a {
            GameAction::ActivateAbility { source_id, .. } => Some(source_id),
            _ => None,
        })
        .collect();
    // No turno de P1 (antes do próximo turno de P0) o alvo segue travado.
    assert!(!activations.contains(&locked), "{activations:?}");
    // Controle: a outra criatura de P1 ativa normalmente.
    assert!(activations.contains(&free), "{activations:?}");
}
