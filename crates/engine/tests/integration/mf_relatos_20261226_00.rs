//! Relato da mesa, rodada de 26/12/2026 00h UTC.
//!
//! Scarlet Spider, Ben Reilly: "If Scarlet Spider was cast using web-slinging, he enters with X
//! +1/+1 counters on him, where X is the mana value of the returned creature." He entered with
//! none: the creature returned to pay for web-slinging never became the spell's cost-paid object.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SCARLET_SPIDER: &str = "Web-slinging {R}{G} (You may cast this spell for {R}{G} if you \
also return a tapped creature you control to its owner's hand.)\n\
Trample\n\
Sensational Save — If Scarlet Spider was cast using web-slinging, he enters with X +1/+1 \
counters on him, where X is the mana value of the returned creature.";

/// Scarlet Spider in hand, five lands that pay either cost, and a tapped creature of mana value
/// `returned_mana_value` to return.
fn board(returned_mana_value: u32) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spider = scenario
        .add_creature_to_hand_from_oracle(P0, "Scarlet Spider, Ben Reilly", 4, 3, SCARLET_SPIDER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let returned = scenario
        .add_creature(P0, "Returned Creature", 2, 2)
        .with_mana_cost(ManaCost::generic(returned_mana_value))
        .id();
    scenario.add_basic_land(P0, ManaColor::Red);
    scenario.add_basic_land(P0, ManaColor::Red);
    scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    let object = runner.state_mut().objects.get_mut(&returned).unwrap();
    object.tapped = true;
    (runner, spider, returned)
}

fn cast(runner: &mut GameRunner, wanted: impl Fn(&GameAction) -> bool) {
    let action = legal_actions(runner.state())
        .into_iter()
        .find(wanted)
        .expect("the cast must be offered");
    runner.act(action).expect("the cast is accepted");
    runner.resolve_top();
}

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    let object = &runner.state().objects[&id];
    assert_eq!(object.zone, Zone::Battlefield);
    object
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn scarlet_spider_counts_the_mana_value_of_the_returned_creature() {
    for mana_value in [4, 1, 0] {
        let (mut runner, spider, returned) = board(mana_value);
        cast(&mut runner, |action| {
            matches!(action, GameAction::CastSpellAsWebSlinging { hand_object, creature_to_return, .. }
                if *hand_object == spider && *creature_to_return == returned)
        });
        assert_eq!(runner.state().objects[&returned].zone, Zone::Hand);
        assert_eq!(counters(&runner, spider), mana_value);
    }
}

#[test]
fn scarlet_spider_cast_for_its_mana_cost_has_no_counters() {
    let (mut runner, spider, returned) = board(4);
    cast(
        &mut runner,
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spider),
    );
    assert_eq!(runner.state().objects[&returned].zone, Zone::Battlefield);
    assert_eq!(counters(&runner, spider), 0);
}
