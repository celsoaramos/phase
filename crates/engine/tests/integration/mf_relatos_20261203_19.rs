//! Cauldron of Essence and Grim Backwoods were not offered with mana to spare when
//! a Golgari Signet shared the board with a `{T}: Add {C}` land.
//!
//! CR 118.10 + CR 106.4: auto-pay planned the Signet (`{B}{G}`) plus the `{C}`
//! land for `{1}{B}{G}`, tapped the land first, and the Signet's own `{1}`
//! sub-cost then spent that floating `{C}` — the outer `{1}` was left unpaid
//! while Forests, a Swamp and Sol Ring sat untapped. The sub-cost is now paid
//! first whenever the plan's unused sources can fund it.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::actions::GameAction;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use crate::support::shared_card_db as load_db;

fn activatable(runner: &GameRunner, source: ObjectId) -> bool {
    legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

fn board(with_signet: bool) -> Option<(GameRunner, ObjectId)> {
    let db = load_db()?;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for land in ["Forest", "Forest", "Forest", "Swamp", "Swamp"] {
        scenario.add_real_card(P0, land, Zone::Battlefield, db);
    }
    if with_signet {
        scenario.add_real_card(P0, "Golgari Signet", Zone::Battlefield, db);
    }
    let cauldron = scenario.add_real_card(P0, "Cauldron of Essence", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Grizzly Bears", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Llanowar Elves", Zone::Graveyard, db);
    Some((scenario.build(), cauldron))
}

#[test]
fn cauldron_activatable_without_signet() {
    let Some((runner, cauldron)) = board(false) else {
        return;
    };
    assert!(activatable(&runner, cauldron));
}

#[test]
fn cauldron_activatable_with_golgari_signet() {
    let Some((runner, cauldron)) = board(true) else {
        return;
    };
    assert!(
        activatable(&runner, cauldron),
        "Golgari Signet must not hide the Cauldron's ability"
    );
}

fn oracle_land(scenario: &mut GameScenario, name: &str, oracle: &str) -> ObjectId {
    scenario
        .add_creature_from_oracle(P0, name, 0, 0, oracle)
        .id()
}

fn make_land(runner: &mut GameRunner, id: ObjectId) {
    use engine::types::card_type::CoreType;
    let obj = runner.state_mut().objects.get_mut(&id).unwrap();
    obj.card_types.core_types = vec![CoreType::Land];
    obj.base_card_types = obj.card_types.clone();
    obj.power = None;
    obj.toughness = None;
    obj.base_power = None;
    obj.base_toughness = None;
}

#[test]
fn signet_beside_colorless_land_keeps_costed_abilities_offered() {
    let Some(db) = load_db() else { return };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for card in ["Forest", "Forest", "Sol Ring", "Golgari Signet", "Swamp"] {
        scenario.add_real_card(P0, card, Zone::Battlefield, db);
    }
    scenario.add_real_card(P0, "The Serpent Society", Zone::Battlefield, db);
    scenario.add_real_card(P0, "Vampire Nighthawk", Zone::Battlefield, db);
    let cauldron = scenario.add_real_card(P0, "Cauldron of Essence", Zone::Battlefield, db);
    let backwoods = oracle_land(
        &mut scenario,
        "Grim Backwoods",
        "{T}: Add {C}.\n{2}{B}{G}, {T}, Sacrifice a creature: Draw a card.",
    );
    let grave = oracle_land(
        &mut scenario,
        "Titan's Grave",
        "{T}: Add {B} or {G}.\n{2}{B}{G}, {T}: Surveil 1.",
    );
    scenario.add_real_card(P0, "Deadly Brew", Zone::Graveyard, db);
    scenario.add_real_card(P0, "Llanowar Elves", Zone::Graveyard, db);
    let mut runner = scenario.build();
    make_land(&mut runner, backwoods);
    make_land(&mut runner, grave);
    let offered: Vec<(&str, bool)> = vec![
        ("Cauldron of Essence", activatable(&runner, cauldron)),
        ("Grim Backwoods", activatable(&runner, backwoods)),
        ("Titan's Grave", activatable(&runner, grave)),
    ];
    assert!(
        offered.iter().all(|(_, ok)| *ok),
        "not offered: {offered:?}"
    );
}
