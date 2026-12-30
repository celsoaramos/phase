//! Price of Glory: "Whenever a player taps a land for mana, if it's not that
//! player's turn, destroy that land." The trigger resolved without destroying
//! anything: "that land" was never bound to the permanent tapped for mana.
//!
//! Teferi's Response ("Counter target spell or ability an opponent controls that
//! targets a land you control…") cannot answer that trigger, which has no target
//! (CR 115.10a), but it does answer Stone Rain, and the lands tapped to pay for it
//! are destroyed first (CR 405.5).

use engine::ai_support::legal_actions_full;
use engine::game::rehydrate_game_from_card_db;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use crate::support::shared_card_db;
use engine::game::scenario_db::GameScenarioDbExt;

struct Board {
    runner: GameRunner,
    stone_rain: ObjectId,
    response: ObjectId,
    mountain: ObjectId,
    islands: Vec<ObjectId>,
}

/// P0's turn. P0 has Price of Glory; P1 has three Islands and Teferi's Response.
fn board() -> Board {
    board_with_blue_mana(0)
}

fn board_with_blue_mana(blue: usize) -> Board {
    let db = shared_card_db().expect("the checked-in fixture contains the cards");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_real_card(P0, "Price of Glory", Zone::Battlefield, db);
    let mountain = scenario.add_real_card(P0, "Mountain", Zone::Battlefield, db);
    let stone_rain = scenario.add_real_card(P0, "Stone Rain", Zone::Hand, db);
    let islands = (0..3)
        .map(|_| scenario.add_real_card(P1, "Island", Zone::Battlefield, db))
        .collect();
    let response = scenario.add_real_card(P1, "Teferi's Response", Zone::Hand, db);
    for _ in 0..4 {
        scenario.add_real_card(P1, "Grizzly Bears", Zone::Library, db);
    }
    scenario.with_mana_pool(
        P0,
        [ManaType::Red, ManaType::Red, ManaType::Red]
            .map(|color| ManaUnit::new(color, ObjectId(0), false, Vec::new()))
            .to_vec(),
    );
    scenario.with_mana_pool(
        P1,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, Vec::new()); blue],
    );
    let mut runner = scenario.build();
    rehydrate_game_from_card_db(runner.state_mut(), db);
    Board {
        runner,
        stone_rain,
        response,
        mountain,
        islands,
    }
}

fn offered(runner: &GameRunner, id: ObjectId, want: fn(&GameAction) -> bool) -> Option<GameAction> {
    let (_, _, grouped) = legal_actions_full(runner.state());
    grouped.get(&id)?.iter().find(|a| want(a)).cloned()
}

fn tap(runner: &mut GameRunner, id: ObjectId) {
    let action = offered(runner, id, |a| {
        matches!(
            a,
            GameAction::TapLandForMana { .. } | GameAction::ActivateManaSource { .. }
        )
    })
    .expect("the mana ability is offered");
    runner.act(action).expect("tap for mana");
}

fn cast(runner: &mut GameRunner, id: ObjectId, mode: CastPaymentMode, target: ObjectId) {
    let mut action = offered(runner, id, |a| matches!(a, GameAction::CastSpell { .. }))
        .expect("the spell is castable");
    if let GameAction::CastSpell { payment_mode, .. } = &mut action {
        *payment_mode = mode;
    }
    runner.act(action).expect("begin the cast");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(target)],
            })
            .expect("legal target");
    }
}

/// Resolve the whole stack, answering only the trigger-ordering prompt.
fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..40 {
        if let WaitingFor::OrderTriggers { triggers, .. } = &runner.state().waiting_for {
            let order = (0..triggers.len()).collect();
            runner
                .act(GameAction::OrderTriggers { order })
                .expect("order the triggers");
        } else if runner.state().stack.is_empty() {
            return;
        } else {
            runner.act(GameAction::PassPriority).expect("pass");
        }
    }
    panic!("the stack never emptied: {:?}", runner.state().waiting_for);
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

#[test]
fn price_of_glory_destroys_only_the_land_tapped_off_turn() {
    let mut b = board();
    // P0 taps on P0's own turn: the intervening "if" is false, no trigger.
    tap(&mut b.runner, b.mountain);
    assert!(b.runner.state().stack.is_empty());

    b.runner.act(GameAction::PassPriority).expect("P1 priority");
    tap(&mut b.runner, b.islands[0]);
    assert_eq!(b.runner.state().stack.len(), 1);
    resolve_stack(&mut b.runner);

    assert_eq!(zone(&b.runner, b.islands[0]), Zone::Graveyard);
    for id in [b.islands[1], b.islands[2], b.mountain] {
        assert_eq!(zone(&b.runner, id), Zone::Battlefield);
    }
}

/// Stone Rain on `islands[0]`, answered by Teferi's Response paid with `payment`.
fn respond_to_stone_rain(payment: [usize; 2]) -> Board {
    let mut b = board();
    cast(
        &mut b.runner,
        b.stone_rain,
        CastPaymentMode::Auto,
        b.islands[0],
    );
    b.runner.act(GameAction::PassPriority).expect("P1 priority");
    cast(
        &mut b.runner,
        b.response,
        CastPaymentMode::Manual,
        b.stone_rain,
    );
    for i in payment {
        tap(&mut b.runner, b.islands[i]);
    }
    b.runner
        .act(GameAction::PassPriority)
        .expect("finish paying");
    resolve_stack(&mut b.runner);
    for i in payment {
        assert_eq!(zone(&b.runner, b.islands[i]), Zone::Graveyard);
    }
    assert_eq!(zone(&b.runner, b.stone_rain), Zone::Graveyard);
    b
}

#[test]
fn teferis_response_counters_stone_rain_and_its_lands_die() {
    let b = respond_to_stone_rain([1, 2]);
    assert_eq!(zone(&b.runner, b.islands[0]), Zone::Battlefield);
    assert_eq!(b.runner.state().players[1].hand.len(), 2, "draws two");
}

/// CR 608.2b: paying with the targeted Island destroys it first, so Stone Rain no
/// longer targets a land and Teferi's Response does not resolve.
#[test]
fn teferis_response_paid_with_the_targeted_land_does_not_resolve() {
    let b = respond_to_stone_rain([0, 1]);
    assert_eq!(zone(&b.runner, b.islands[2]), Zone::Battlefield);
    assert_eq!(b.runner.state().players[1].hand.len(), 0, "draws nothing");
}

#[test]
fn teferis_response_cannot_target_the_price_of_glory_trigger() {
    // {U}{U} already floating, so only the missing target can stop the cast.
    let mut b = board_with_blue_mana(2);
    b.runner.act(GameAction::PassPriority).expect("P1 priority");
    tap(&mut b.runner, b.islands[0]);
    if b.runner.state().priority_player == P0 {
        b.runner.act(GameAction::PassPriority).expect("P1 priority");
    }
    assert_eq!(b.runner.state().stack.len(), 1);
    assert!(offered(&b.runner, b.response, |a| matches!(
        a,
        GameAction::CastSpell { .. }
    ))
    .is_none());
}

/// Same event, another verb: "gain control of that artifact".
#[test]
fn treasure_nabber_takes_the_artifact_tapped_for_mana() {
    let db = shared_card_db().expect("the checked-in fixture contains the cards");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_real_card(P1, "Treasure Nabber", Zone::Battlefield, db);
    let tapped = scenario.add_real_card(P0, "Sol Ring", Zone::Battlefield, db);
    let other = scenario.add_real_card(P0, "Sol Ring", Zone::Battlefield, db);
    let mut runner = scenario.build();
    rehydrate_game_from_card_db(runner.state_mut(), db);
    let (_, _, grouped) = legal_actions_full(runner.state());
    let action = grouped[&tapped][0].clone();
    runner.act(action).expect("tap Sol Ring");
    assert_eq!(runner.state().stack.len(), 1);
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&tapped].controller, P1);
    assert_eq!(runner.state().objects[&other].controller, P0);
}
