//! Relatos da mesa de 02/12/2026 (rodada das 19h UTC).
//!
//! - Aveline de Grandpré: "Whenever a creature you control with deathtouch deals combat
//!   damage to a player, put that many +1/+1 counters on that creature." O "that creature"
//!   do caminho "put that many …" virava `ParentTarget` (sem alvo nenhum) e os marcadores
//!   não iam para ninguém (CR 608.2k: o anafórico é o objeto do evento).
//! - Marauding Raptor: "Whenever another creature you control enters, this creature deals
//!   2 damage to it. If a Dinosaur is dealt damage this way, this creature gets +2/+0 until
//!   end of turn." O dano vai ao objeto que disparou o gatilho, não a um alvo, e o guarda
//!   `HasObjectTarget` da condição "dealt damage this way" barrava o +2/+0 (CR 120.3).
//! - Worldwalker Helm: "If you would create one or more artifact tokens, instead create
//!   those tokens plus an additional Map token." "artifact" era lido como SUBTIPO e o
//!   gatilho nunca casava (CR 111.1: é tipo de carta).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const AVELINE: &str = "Deathtouch\nWhenever a creature you control with deathtouch deals combat damage to a player, put that many +1/+1 counters on that creature.";

const RAPTOR: &str = "Creature spells you cast cost {1} less to cast.\nWhenever another creature you control enters, this creature deals 2 damage to it. If a Dinosaur is dealt damage this way, this creature gets +2/+0 until end of turn.";

fn p1p1(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// A criatura com toque mortífero que causou dano de combate ao jogador recebe
/// tantos marcadores quanto o dano causado; a Aveline, que não atacou, nenhum.
#[test]
fn aveline_counters_go_on_the_deathtouch_attacker() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let aveline = scenario
        .add_creature_from_oracle(P0, "Aveline de Grandpré", 3, 3, AVELINE)
        .id();
    let snake = {
        let mut b = scenario.add_creature(P0, "Serpent", 4, 5);
        b.with_keyword(Keyword::Deathtouch);
        b.id()
    };
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(snake, AttackTarget::Player(P1))])
        .expect("declare the deathtouch attacker");
    runner.combat_damage();
    runner.advance_until_stack_empty();
    assert_eq!(
        p1p1(&runner, snake),
        4,
        "4 de dano = 4 marcadores na atacante"
    );
    assert_eq!(p1p1(&runner, aveline), 0, "a Aveline não atacou");
}

fn raptor_power_after_entering(subtypes: Vec<&str>) -> (i32, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let raptor = {
        let mut b = scenario.add_creature_from_oracle(P0, "Marauding Raptor", 2, 3, RAPTOR);
        b.with_subtypes(vec!["Dinosaur"]);
        b.id()
    };
    let newcomer = {
        let mut b = scenario.add_creature_to_hand(P0, "Newcomer", 2, 3);
        b.with_subtypes(subtypes);
        b.with_mana_cost(ManaCost::zero());
        b.id()
    };
    let mut runner = scenario.build();
    runner.cast(newcomer).resolve();
    runner.advance_until_stack_empty();
    let power = runner.state().objects[&raptor].power.unwrap_or_default();
    let damage = runner.state().objects[&newcomer].damage_marked;
    (power, damage)
}

/// Dinossauro entrando: leva 2 de dano e o Raptor ganha +2/+0.
#[test]
fn marauding_raptor_pumps_when_a_dinosaur_is_damaged() {
    let (power, damage) = raptor_power_after_entering(vec!["Dinosaur"]);
    assert_eq!(damage, 2, "o Dinossauro leva os 2 de dano");
    assert_eq!(power, 4, "Dinossauro atingido: +2/+0");
}

/// Criatura que não é Dinossauro: leva o dano, sem +2/+0.
#[test]
fn marauding_raptor_does_not_pump_for_a_non_dinosaur() {
    let (power, damage) = raptor_power_after_entering(vec!["Bear"]);
    assert_eq!(damage, 2);
    assert_eq!(power, 2, "não é Dinossauro: sem bônus");
}

const HELM: &str = "If you would create one or more artifact tokens, instead create those tokens plus an additional Map token.";

fn tokens_named(runner: &GameRunner, name: &str) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[*id];
            obj.controller == P0 && obj.name == name
        })
        .count()
}

fn helm_after(spell_text: &str) -> GameRunner {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Worldwalker Helm", HELM);
    let spell = {
        let mut b = scenario.add_spell_to_hand_from_oracle(P0, "Maker", false, spell_text);
        b.with_mana_cost(ManaCost::zero());
        b.id()
    };
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    runner.advance_until_stack_empty();
    runner
}

/// Ficha de artefato criada: vem junto um Mapa.
#[test]
fn worldwalker_helm_adds_a_map_to_artifact_tokens() {
    let runner = helm_after("Create a 1/1 colorless Thopter artifact creature token with flying.");
    assert_eq!(tokens_named(&runner, "Thopter"), 1);
    assert_eq!(tokens_named(&runner, "Map"), 1, "a Helm acrescenta um Mapa");
}

/// Ficha que não é artefato: nada de Mapa.
#[test]
fn worldwalker_helm_ignores_non_artifact_tokens() {
    let runner = helm_after("Create a 1/1 white Soldier creature token.");
    assert_eq!(tokens_named(&runner, "Soldier"), 1);
    assert_eq!(tokens_named(&runner, "Map"), 0);
}
