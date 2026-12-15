//! Cartas da fila de cobertura do motor (rodada das 14h UTC de 15/12/2026,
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
// Inquisitor's Snare — "Prevent all damage target attacking or blocking
// creature would deal this turn. If that creature is black or red, destroy
// it." (CR 609.7a + CR 615.2)
// ---------------------------------------------------------------------------

const INQUISITORS_SNARE: &str = "Prevent all damage target attacking or blocking creature would deal this turn. If that creature is black or red, destroy it.";

#[test]
fn inquisitors_snare_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Inquisitor's Snare",
        &[],
        &["Instant"],
        &[],
        INQUISITORS_SNARE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 ataca com duas criaturas 3/3 (a primeira com a cor dada) e conjura a
/// Snare na primeira. Devolve (vida de P1 depois do dano, zona da primeira).
fn snare_attack(color: engine::types::mana::ManaColor) -> (i32, Zone) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let snared = scenario
        .add_creature_from_oracle(P0, "Snared Beast", 3, 3, "")
        .with_color(vec![color])
        .id();
    let other = scenario
        .add_creature_from_oracle(P0, "Other Beast", 3, 3, "")
        .id();
    let snare = scenario
        .add_spell_to_hand_from_oracle(P0, "Inquisitor's Snare", true, INQUISITORS_SNARE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![
                (snared, AttackTarget::Player(P1)),
                (other, AttackTarget::Player(P1)),
            ],
            bands: vec![],
        })
        .expect("declare");
    runner.cast(snare).target_object(snared).commit();
    runner.resolve_top();
    for _ in 0..20 {
        if matches!(
            runner.state().phase,
            Phase::EndCombat | Phase::PostCombatMain
        ) {
            break;
        }
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            runner.declare_blockers(&[]).expect("no blocks");
        } else {
            runner.act(GameAction::PassPriority).expect("pass");
        }
    }
    (runner.state().players[1].life, zone_of(&runner, snared))
}

#[test]
fn inquisitors_snare_prevents_the_targets_damage_only() {
    use engine::types::mana::ManaColor;
    let (life, zone) = snare_attack(ManaColor::Green);
    // Só a outra criatura causa dano: 20 − 3.
    assert_eq!(life, 17);
    assert_eq!(zone, Zone::Battlefield, "verde não é destruída");
}

#[test]
fn inquisitors_snare_destroys_a_red_target() {
    use engine::types::mana::ManaColor;
    let (life, zone) = snare_attack(ManaColor::Red);
    assert_eq!(life, 17);
    assert_eq!(zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Gideon of the Trials — "[+1]: Until your next turn, prevent all damage target
// permanent would deal." (CR 609.7a)
// ---------------------------------------------------------------------------

const GIDEON_PLUS: &str =
    "[+1]: Until your next turn, prevent all damage target permanent would deal.";

#[test]
fn gideon_of_the_trials_plus_one_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Gideon of the Trials",
        &[],
        &["Legendary", "Planeswalker"],
        &["Gideon"],
        GIDEON_PLUS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn gideon_of_the_trials_plus_one_stops_the_targets_damage() {
    let pinger_text = "{T}: This creature deals 1 damage to any target.";
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gideon = scenario
        .add_planeswalker_from_oracle(P0, "Gideon of the Trials", "Gideon", 3, GIDEON_PLUS)
        .id();
    let stopped = scenario
        .add_creature_from_oracle(P0, "Pinger A", 1, 1, pinger_text)
        .id();
    let free = scenario
        .add_creature_from_oracle(P0, "Pinger B", 1, 1, pinger_text)
        .id();
    let mut runner = scenario.build();
    runner.activate(gideon, 0).target_object(stopped).resolve();
    // Os dois pingers mandam 1 de dano em P1.
    for pinger in [stopped, free] {
        runner.activate(pinger, 0).target_player(P1).resolve();
    }
    // Só o pinger livre causa dano (controle); o alvo do Gideon causa 0.
    assert_eq!(runner.state().players[1].life, 19);
}

// ---------------------------------------------------------------------------
// Kianne, Corrupted Memory — "As long as Kianne's power is even, you may cast
// noncreature spells as though they had flash. As long as Kianne's power is
// odd, you may cast creature spells as though they had flash." (CR 107.1 +
// CR 702.8d)
// ---------------------------------------------------------------------------

const KIANNE: &str = "As long as Kianne's power is even, you may cast noncreature spells as though they had flash.\nAs long as Kianne's power is odd, you may cast creature spells as though they had flash.\nWhenever you draw a card, put a +1/+1 counter on Kianne.";

#[test]
fn kianne_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kianne, Corrupted Memory",
        &[],
        &["Creature"],
        &["Illusion", "Wizard"],
        KIANNE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Kianne com a força dada, na etapa final de P0 (fora da fase principal).
/// Devolve (feitiço conjurável, criatura conjurável).
fn kianne_flash(power: i32) -> (bool, bool) {
    let free = ManaCost::Cost {
        shards: vec![],
        generic: 0,
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.add_creature_from_oracle(P0, "Kianne, Corrupted Memory", power, 2, KIANNE);
    let sorcery = scenario
        .add_spell_to_hand_from_oracle(P0, "Late Sorcery", false, "You gain 1 life.")
        .with_mana_cost(free.clone())
        .id();
    let creature = scenario
        .add_creature_to_hand_from_oracle(P0, "Late Bear", 2, 2, "")
        .with_mana_cost(free)
        .id();
    let mut runner = scenario.build();
    let sorcery_ok = try_cast(&mut runner, sorcery);
    if sorcery_ok {
        runner.resolve_top();
    }
    let creature_ok = try_cast(&mut runner, creature);
    (sorcery_ok, creature_ok)
}

#[test]
fn kianne_even_power_gives_noncreature_spells_flash() {
    assert_eq!(kianne_flash(2), (true, false));
}

#[test]
fn kianne_odd_power_gives_creature_spells_flash() {
    assert_eq!(kianne_flash(3), (false, true));
}

// ---------------------------------------------------------------------------
// Goblin Glory Chaser / Honored Hierarch — "As long as this creature is
// renowned, it has menace." (CR 702.112b)
// ---------------------------------------------------------------------------

const GLORY_CHASER: &str = "Renown 1\nAs long as this creature is renowned, it has menace.";
const HONORED_HIERARCH: &str = "Renown 1\nAs long as this creature is renowned, it has vigilance and \"{T}: Add one mana of any color.\"";

#[test]
fn renowned_condition_cards_have_no_coverage_gaps() {
    for (name, text) in [
        ("Goblin Glory Chaser", GLORY_CHASER),
        ("Honored Hierarch", HONORED_HIERARCH),
    ] {
        let gaps = gaps_with_subtypes(name, &["Renown:1"], &["Creature"], &[], text);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

/// O gatilho de renome que a carta real ganha na síntese da palavra-chave.
fn renown_trigger(n: u32) -> engine::types::ability::TriggerDefinition {
    let mut face = engine::types::card::CardFace {
        keywords: vec![engine::types::keywords::Keyword::Renown(n)],
        ..Default::default()
    };
    engine::database::synthesis::synthesize_renown(&mut face);
    face.triggers.remove(0)
}

/// Goblin Glory Chaser ataca sozinho, sem bloqueio. Devolve se tem ameaça
/// antes do ataque e depois do dano de combate.
fn glory_chaser_menace_before_and_after() -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let goblin = scenario
        .add_creature_from_oracle(P0, "Goblin Glory Chaser", 1, 1, GLORY_CHASER)
        .with_keyword(Keyword::Renown(1))
        .with_trigger_definition(renown_trigger(1))
        .id();
    let mut runner = scenario.build();
    let has_menace = |runner: &GameRunner| {
        runner.state().objects[&goblin]
            .keywords
            .contains(&Keyword::Menace)
    };
    runner.advance_to_phase(Phase::DeclareAttackers);
    let before = has_menace(&runner);
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(goblin, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("declare");
    for _ in 0..30 {
        if matches!(runner.state().phase, Phase::PostCombatMain) {
            break;
        }
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            runner.declare_blockers(&[]).expect("no blocks");
        } else {
            runner.act(GameAction::PassPriority).expect("pass");
        }
    }
    assert!(
        runner.state().objects[&goblin].is_renowned,
        "renown fired: life {} phase {:?} kw {:?} trig {}",
        runner.state().players[1].life,
        runner.state().phase,
        runner.state().objects[&goblin].keywords,
        runner.state().objects[&goblin].trigger_definitions.len()
    );
    (before, has_menace(&runner))
}

#[test]
fn goblin_glory_chaser_gains_menace_once_renowned() {
    assert_eq!(glory_chaser_menace_before_and_after(), (false, true));
}

// ---------------------------------------------------------------------------
// Grave Scrabbler — "When this creature enters, if its madness cost was paid,
// you may return target creature card from a graveyard to its owner's hand."
// (CR 702.35a + CR 603.4)
// ---------------------------------------------------------------------------

const GRAVE_SCRABBLER: &str = "Madness {1}{B}\nWhen this creature enters, if its madness cost was paid, you may return target creature card from a graveyard to its owner's hand.";

#[test]
fn grave_scrabbler_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Grave Scrabbler",
        &[],
        &["Creature"],
        &["Zombie"],
        GRAVE_SCRABBLER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem Grave Scrabbler na mão ({1}{B}{B}, madness {1}{B}) e um Grizzly Bears
/// no cemitério. `madness`: descarta e conjura pela loucura (2 manas pretas);
/// senão conjura do jeito normal (3 manas pretas). Devolve a zona do urso.
fn grave_scrabbler_bear_zone(madness: bool) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scrabbler = scenario
        .add_creature_to_hand(P0, "Grave Scrabbler", 2, 2)
        .from_oracle_text(GRAVE_SCRABBLER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 1,
        })
        .id();
    let discard = scenario
        .add_spell_to_hand_from_oracle(P0, "Discard Spell", false, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let bear = scenario
        .add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2)
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Black, if madness { 2 } else { 3 });
    if madness {
        runner.cast(discard).commit();
    } else {
        assert!(try_cast(&mut runner, scrabbler), "hard-cast");
    }
    for _ in 0..60 {
        let settled = runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && runner.state().objects[&scrabbler].zone == Zone::Battlefield;
        if settled {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
            })
            .cloned();
        let next = match pick {
            Some(action) => action,
            None if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) => {
                GameAction::PassPriority
            }
            None => actions.first().cloned().expect("a legal answer"),
        };
        runner.act(next).expect("answer the prompt");
    }
    assert_eq!(runner.state().objects[&scrabbler].zone, Zone::Battlefield);
    zone_of(&runner, bear)
}

#[test]
fn grave_scrabbler_cast_for_madness_returns_a_creature_card() {
    assert_eq!(grave_scrabbler_bear_zone(true), Zone::Hand);
}

#[test]
fn grave_scrabbler_hard_cast_returns_nothing() {
    assert_eq!(grave_scrabbler_bear_zone(false), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Robobrain War Mind / The Motherlode, Excavator — "you get an amount of {E}
// equal to the number of <typed permanents> …" (CR 107.14): a energia lia só
// populações simples ("creatures you control") e perdia "artifact creatures"
// e "nonbasic lands that player controls".
// ---------------------------------------------------------------------------

const ROBOBRAIN_ETB: &str = "When this creature enters, you get an amount of {E} (energy counters) equal to the number of artifact creatures you control.";
const MOTHERLODE_ETB: &str = "When The Motherlode enters, choose target opponent. You get an amount of {E} (energy counters) equal to the number of nonbasic lands that player controls.";

#[test]
fn energy_amount_cards_have_no_coverage_gaps() {
    for (name, text) in [
        ("Robobrain War Mind", ROBOBRAIN_ETB),
        ("The Motherlode, Excavator", MOTHERLODE_ETB),
    ] {
        let gaps = gaps_with_subtypes(name, &[], &["Creature"], &[], text);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

#[test]
fn robobrain_war_mind_counts_only_artifact_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let robobrain = scenario
        .add_creature_to_hand_from_oracle(P0, "Robobrain War Mind", 0, 5, ROBOBRAIN_ETB)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::generic(0))
        .id();
    scenario
        .add_creature_from_oracle(P0, "Ornithopter", 0, 2, "")
        .as_artifact_creature();
    // Controle: criatura sem ser artefato não conta.
    scenario.add_creature_from_oracle(P0, "Grizzly Bears", 2, 2, "");
    let mut runner = scenario.build();
    runner.cast(robobrain).commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    // Ornithopter + o próprio Robobrain.
    assert_eq!(runner.state().players[0].energy, 2);
}

#[test]
fn the_motherlode_counts_the_chosen_opponents_nonbasic_lands() {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let motherlode = scenario
        .add_creature_to_hand_from_oracle(P0, "The Motherlode, Excavator", 5, 5, MOTHERLODE_ETB)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    scenario.add_land_from_oracle(P1, "Watery Grave", "");
    scenario.add_land_from_oracle(P1, "Steam Vents", "");
    scenario.add_basic_land(P1, ManaColor::Blue);
    // Controle: o terreno não básico do próprio jogador não conta.
    scenario.add_land_from_oracle(P0, "Overgrown Tomb", "");
    let mut runner = scenario.build();
    runner.cast(motherlode).commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    assert_eq!(runner.state().players[0].energy, 2);
}

// ---------------------------------------------------------------------------
// Sorcerer's Wand — o "instead" dentro da habilidade concedida já jogava
// certo; o alarme de "instead engolido" não olhava dentro da concessão.
// ---------------------------------------------------------------------------

const SORCERERS_WAND: &str = "Equipped creature has \"{T}: This creature deals 1 damage to target player or planeswalker. If this creature is a Wizard, it deals 2 damage instead.\"\nEquip {3}";

#[test]
fn sorcerers_wand_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Sorcerer's Wand",
        &[],
        &["Artifact"],
        &["Equipment"],
        SORCERERS_WAND,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// A criatura que carrega a varinha usa a habilidade concedida em P1.
/// Devolve a vida de P1.
fn sorcerers_wand_ping(wizard: bool) -> i32 {
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut holder = scenario.add_creature_from_oracle(P0, "Holder", 1, 1, "");
    if wizard {
        holder.with_subtypes(vec!["Wizard"]);
    }
    let holder = holder.id();
    let wand = scenario
        .add_artifact_from_oracle(P0, "Sorcerer's Wand", SORCERERS_WAND)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.objects.get_mut(&wand).unwrap().attached_to = Some(AttachTarget::Object(holder));
    state
        .objects
        .get_mut(&holder)
        .unwrap()
        .attachments
        .push(wand);
    state.layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let granted = runner.state().objects[&holder].abilities.len() - 1;
    runner.activate(holder, granted).target_player(P1).resolve();
    runner.state().players[1].life
}

#[test]
fn sorcerers_wand_deals_two_from_a_wizard() {
    assert_eq!(sorcerers_wand_ping(true), 18);
}

#[test]
fn sorcerers_wand_deals_one_from_a_non_wizard() {
    assert_eq!(sorcerers_wand_ping(false), 19);
}
