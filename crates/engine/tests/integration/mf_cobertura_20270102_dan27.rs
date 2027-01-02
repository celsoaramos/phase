//! Cartas antigas: uma mágica paga com qualquer mana.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::CastPaymentMode;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType};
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
