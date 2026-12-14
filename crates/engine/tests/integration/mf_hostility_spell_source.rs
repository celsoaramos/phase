//! Hostility (Lorwyn): "If a spell you control would deal damage to an opponent,
//! prevent that damage. Create a 3/1 red Elemental Shaman creature token with
//! haste for each 1 damage prevented this way."
//!
//! Relato de 30/11/2026: o dano de COMBATE do próprio Hostility era prevenido
//! (e virava fichas). Só dano de MÁGICA que você controla é prevenido.

use engine::game::replacement::{replace_event, ReplacementResult};
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::phase::Phase;
use engine::types::proposed_event::ProposedEvent;

const HOSTILITY: &str = "Haste\nIf a spell you control would deal damage to an opponent, \
prevent that damage. Create a 3/1 red Elemental Shaman creature token with haste for each 1 \
damage prevented this way.\nEvoke {3}{R}";

#[test]
fn hostility_does_not_prevent_its_own_combat_damage() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::CombatDamage);
    let host = scenario
        .add_creature_from_oracle(P0, "Hostility", 6, 6, HOSTILITY)
        .id();
    let mut runner = scenario.build();
    let mut events = Vec::new();
    let result = replace_event(
        runner.state_mut(),
        ProposedEvent::Damage {
            source_id: host,
            target: TargetRef::Player(P1),
            amount: 6,
            is_combat: true,
            source_name: None,
            source_incarnation: None,
            applied: Default::default(),
        },
        &mut events,
    );
    assert!(
        matches!(result, ReplacementResult::Execute(_)),
        "combat damage from a creature is not damage from a spell; got {result:?}"
    );
}

#[test]
fn hostility_prevents_damage_from_a_spell_you_control() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Hostility", 6, 6, HOSTILITY);
    let bolt = scenario.add_bolt_to_hand(P0);
    let mut runner = scenario.build();
    let outcome = runner.cast(bolt).target_player(P1).resolve();
    outcome.assert_life_delta(P1, 0);
    let shamans = runner
        .state()
        .objects
        .values()
        .filter(|o| {
            o.name == "Elemental Shaman" && o.zone == engine::types::zones::Zone::Battlefield
        })
        .count();
    assert_eq!(
        shamans, 3,
        "3 damage prevented -> three 3/1 Elemental Shamans"
    );
}
