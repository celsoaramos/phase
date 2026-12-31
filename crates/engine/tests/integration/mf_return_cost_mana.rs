//! Recusa da telemetria de 29/12/2026 (issue #618 do magic): Fear of Isolation com só duas
//! Ilhas desviradas. O motor oferecia as duas para devolver e recusava qualquer uma.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const FEAR: &str = "As an additional cost to cast this spell, return a permanent you control to its owner's hand.\nFlying";

/// Casts Fear of Isolation ({1}{U}) with `islands` untapped Islands, returning the first
/// one, or a Bear when `return_bear`.
fn cast(islands: usize, return_bear: bool) -> (GameRunner, Vec<ObjectId>, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 6]);
    }
    let lands: Vec<ObjectId> = (0..islands)
        .map(|_| scenario.add_basic_land(P0, ManaColor::Blue))
        .collect();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let fear = scenario
        .add_creature_to_hand_from_oracle(P0, "Fear of Isolation", 2, 3, FEAR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&fear].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: fear,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    let returned = if return_bear { bear } else { lands[0] };
    runner
        .act(GameAction::SelectCards {
            cards: vec![returned],
        })
        .expect("the offered permanent pays the cost");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&fear].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&returned].zone, Zone::Hand);
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        0,
        "no mana is left over"
    );
    (runner, lands, bear)
}

#[test]
fn a_land_the_mana_needs_taps_before_it_returns() {
    let (runner, lands, _) = cast(2, false);
    assert!(runner.state().objects[&lands[1]].tapped);
}

#[test]
fn a_spare_land_returns_without_being_tapped() {
    let (runner, lands, _) = cast(3, false);
    assert!(lands[1..]
        .iter()
        .all(|id| runner.state().objects[id].tapped));
}

#[test]
fn a_nonland_return_leaves_the_payment_alone() {
    let (runner, lands, _) = cast(2, true);
    assert!(lands.iter().all(|id| runner.state().objects[id].tapped));
}
