//! Relatos da mesa de 29/12/2026 (rodada das 05h UTC).

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::ability::DelayedTriggerCondition;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const PRISHE: &str = "Search your library for a basic land card or Town card, \
put it onto the battlefield tapped, then shuffle. When you search your library this way, \
put a +1/+1 counter on target creature you control.";

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

fn lingering(runner: &GameRunner) -> usize {
    runner
        .state()
        .delayed_triggers
        .iter()
        .filter(|dt| matches!(dt.condition, DelayedTriggerCondition::WhenNextEvent { .. }))
        .count()
}

/// Prishe's Wanderings com terreno básico no grimório: a busca para na escolha do
/// card, e o marcador continua sendo posto depois dela (CR 603.12).
#[test]
fn prishe_counts_the_search_that_finds_a_land() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ally = scenario.add_creature(P0, "Cursed Wombat", 2, 2).id();
    let forest = scenario.add_land_to_library_top(P0, "Forest").id();
    scenario.add_card_to_library_top(P0, "Some Card");
    let prishe = scenario
        .add_spell_to_hand_from_oracle(P0, "Prishe's Wanderings", true, PRISHE)
        .id();
    let mut runner = scenario.build();
    let land = runner.state_mut().objects.get_mut(&forest).unwrap();
    land.card_types.supertypes.push(Supertype::Basic);
    land.base_card_types = land.card_types.clone();

    runner
        .cast(prishe)
        .search_first_legal()
        .target_object(ally)
        .resolve();

    let land = &runner.state().objects[&forest];
    assert_eq!(land.zone, Zone::Battlefield, "the land was found");
    assert!(land.tapped);
    assert_eq!(counters(&runner, ally), 1);
    assert_eq!(lingering(&runner), 0);
}

/// Um "sempre que um jogador procura no grimório" de outra permanente vê a busca uma
/// vez só, e o marcador da Prishe's Wanderings não a conta de novo.
#[test]
fn another_search_watcher_still_triggers_once() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ally = scenario.add_creature(P0, "Cursed Wombat", 2, 2).id();
    let watcher = scenario
        .add_creature_from_oracle(
            P0,
            "Search Watcher",
            1,
            1,
            "Whenever you search your library, put a +1/+1 counter on this creature.",
        )
        .id();
    let forest = scenario.add_land_to_library_top(P0, "Forest").id();
    let prishe = scenario
        .add_spell_to_hand_from_oracle(P0, "Prishe's Wanderings", true, PRISHE)
        .id();
    let mut runner = scenario.build();
    let land = runner.state_mut().objects.get_mut(&forest).unwrap();
    land.card_types.supertypes.push(Supertype::Basic);
    land.base_card_types = land.card_types.clone();

    runner
        .cast(prishe)
        .search_first_legal()
        .target_object(ally)
        .resolve();
    runner.advance_until_stack_empty();

    assert_eq!(runner.state().objects[&forest].zone, Zone::Battlefield);
    assert_eq!(counters(&runner, ally), 1);
    assert_eq!(counters(&runner, watcher), 1);
}
