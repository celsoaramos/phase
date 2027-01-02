//! Cartas antigas: uma mágica paga com qualquer mana.

use engine::game::perf_counters;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, TriggerIndex, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, give, libraries, play_until, pool, settle, zone, P2,
};

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 609.4b: vale para uma mágica só, a que precisar dela; a que a mana certa paga não a gasta,
/// os outros jogadores não a usam, e no fim do turno ela acaba.
#[test]
fn north_star_waits_for_the_spell_that_needs_it() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let star = scenario.add_artifact_from_oracle(P0, "North Star", "{4}, {T}: For one spell this turn, you may spend mana as though it were mana of any type to pay that spell's mana cost. (Additional costs are still paid normally.)").id();
    let mut spell = |player, name: &str, shard| {
        scenario
            .add_spell_to_hand_from_oracle(player, name, true, "You gain 1 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![shard],
                generic: 0,
            })
            .id()
    };
    let green = spell(P0, "Green Thought", ManaCostShard::Green);
    let blue = spell(P0, "Blue Thought", ManaCostShard::Blue);
    let white = spell(P0, "White Thought", ManaCostShard::White);
    let theirs = spell(P1, "Other Thought", ManaCostShard::White);
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Green, 4));
    assert!(activate(&mut runner, star, 0));
    settle(&mut runner, |_| None);
    give(&mut runner, P0, pool(ManaType::Green, 3));
    give(&mut runner, P1, pool(ManaType::Green, 1));

    assert!(try_cast(&mut runner, green), "paga com a cor certa");
    settle(&mut runner, |_| None);
    assert!(try_cast(&mut runner, blue), "a permissão segue de pé");
    settle(&mut runner, |_| None);
    assert!(!try_cast(&mut runner, white), "era para uma mágica só");
    assert_eq!(zone(&runner, white), Zone::Hand);
    runner.act(GameAction::PassPriority).expect("passa");
    assert!(!try_cast(&mut runner, theirs));
}

/// CR 514.2: sem uso, acaba com o turno.
#[test]
fn north_star_fades_with_the_turn() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let star = scenario.add_artifact_from_oracle(P0, "North Star", "{4}, {T}: For one spell this turn, you may spend mana as though it were mana of any type to pay that spell's mana cost. (Additional costs are still paid normally.)").id();
    let blue = scenario
        .add_spell_to_hand_from_oracle(P0, "Blue Thought", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Green, 4));
    assert!(activate(&mut runner, star, 0));
    settle(&mut runner, |_| None);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    runner.act(GameAction::PassPriority).expect("P1 passa");
    runner.act(GameAction::PassPriority).expect("P2 passa");
    give(&mut runner, P0, pool(ManaType::Green, 1));
    assert!(!try_cast(&mut runner, blue));
}

/// CR 611.3a + CR 613.1: a Dune Chanter vale também para as cartas fora do campo, mas uma pilha só
/// de habilidades não tem nada que ela alcance; cada ficha que entra é calculada sozinha, e não a
/// mesa inteira de novo.
#[test]
fn scute_swarm_entries_stay_incremental_beside_dune_chanter() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario.add_creature_from_oracle(P0, "Dune Chanter", 2, 3, "Reach\nLands you control and land cards you own that aren't on the battlefield are Deserts in addition to their other types.\nLands you control have \"{T}: Add one mana of any color.\"\n{T}: Mill two cards. You gain 1 life for each land card milled this way.");
    for _ in 0..6 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    for _ in 0..8 {
        scenario.add_creature_from_oracle(P0, "Scute Swarm", 1, 1, "Landfall — Whenever a land you control enters, create a 1/1 green Insect creature token. If you control six or more lands, create a token that's a copy of this creature instead.");
    }
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("joga o terreno");
    settle_order(&mut runner);
    assert_eq!(runner.state().stack.len(), 8);
    perf_counters::reset();
    settle(&mut runner, |_| None);
    let perf = perf_counters::snapshot();
    let swarm = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[id].name == "Scute Swarm")
        .count();
    assert_eq!(swarm, 16);
    assert!(
        perf.layers_incremental >= 8 && perf.layers_full_eval <= 1,
        "incremental {}, inteira {}",
        perf.layers_incremental,
        perf.layers_full_eval
    );
    let land = &runner.state().objects[&land];
    assert!(land.card_types.subtypes.iter().any(|kind| kind == "Desert"));
}

/// CR 603.2: numa mesa grande, o índice de gatilhos que cada entrada completa é o mesmo que a
/// leitura da mesa inteira daria.
#[test]
fn the_trigger_index_of_a_large_board_matches_a_full_scan() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    for _ in 0..60 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    scenario.add_enchantment_from_oracle(
        P0,
        "Quiet Watch",
        "Whenever a creature enters, you gain 1 life.",
    );
    for _ in 0..8 {
        scenario.add_creature_from_oracle(P0, "Scute Swarm", 1, 1, "Landfall — Whenever a land you control enters, create a 1/1 green Insect creature token. If you control six or more lands, create a token that's a copy of this creature instead.");
    }
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("joga o terreno");
    settle_order(&mut runner);
    settle(&mut runner, |_| None);
    assert_eq!(runner.state().battlefield.len(), 78);
    assert_eq!(runner.life(P0), 28);
    let kept = runner.state().trigger_index.clone();
    let mut whole = runner.state().clone();
    TriggerIndex::rebuild_from_battlefield(&mut whole);
    assert_eq!(kept.by_key, whole.trigger_index.by_key);
    assert_eq!(kept.unclassified, whole.trigger_index.unclassified);
}

fn settle_order(runner: &mut GameRunner) {
    while let WaitingFor::OrderTriggers { triggers, .. } = &runner.state().waiting_for {
        let order = (0..triggers.len()).collect();
        runner
            .act(GameAction::OrderTriggers { order })
            .expect("ordena");
    }
}
