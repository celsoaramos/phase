//! Relatos da mesa, rodada de 16/12/2026 00h.
//!
//! The Watcher in the Water: "Whenever you draw a card during an opponent's
//! turn, create a 1/1 blue Tentacle creature token." The parser dropped the
//! turn window, so every draw (the robot's Frantic Search in its own turn)
//! made a Tentacle. Now the window is an intervening-if (CR 603.4).
//!
//! Lightning Runner: "Whenever this creature attacks, you get {E}{E}, then you
//! may pay eight {E}. If you pay, untap all creatures you control, and after
//! this phase, there is an additional combat phase." The ", and after this
//! phase" form was not split and the paid branch was unimplemented: the eight
//! energy was paid and nothing happened (CR 500.8).
//!
//! Cyclone ("… unless you pay {G} for each wind counter on it. If you pay, …")
//! reads the same "if you pay" connector; its damage now runs only when paid.

use engine::game::effects::draw::resolve as resolve_draw;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::stack::resolve_top;
use engine::game::triggers::process_triggers;
use engine::types::ability::{Effect, QuantityExpr, ResolvedAbility, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::rules::AttackTarget;

const WATCHER: &str = "Whenever you draw a card during an opponent's turn, create a 1/1 blue Tentacle creature token.";

const RUNNER: &str = "Double strike, haste\nWhenever this creature attacks, you get {E}{E} (two energy counters), then you may pay eight {E}. If you pay, untap all creatures you control, and after this phase, there is an additional combat phase.";

const CYCLONE: &str = "At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player.";

fn draw_one(runner: &mut GameRunner) {
    let ability = ResolvedAbility::new(
        Effect::Draw {
            count: QuantityExpr::Fixed { value: 1 },
            target: TargetFilter::Controller,
        },
        Vec::new(),
        ObjectId(0),
        P0,
    );
    let mut events = Vec::new();
    resolve_draw(runner.state_mut(), &ability, &mut events).expect("draw resolves");
    process_triggers(runner.state_mut(), &events);
}

fn tentacles(runner: &GameRunner) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter_map(|id| runner.state().objects.get(id))
        .filter(|o| o.is_token && o.card_types.subtypes.iter().any(|s| s == "Tentacle"))
        .count()
}

fn watcher_runner() -> GameRunner {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "The Watcher in the Water", 9, 9, WATCHER);
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    scenario.build()
}

/// CR 603.4: a draw in the controller's own turn makes no Tentacle.
#[test]
fn watcher_in_the_water_ignores_draws_in_its_controllers_turn() {
    let mut runner = watcher_runner();
    assert_eq!(runner.state().active_player, P0);
    draw_one(&mut runner);
    draw_one(&mut runner);
    assert!(
        runner.state().stack.is_empty(),
        "no trigger in your own turn"
    );
    assert_eq!(tentacles(&runner), 0);
}

/// CR 603.4: a draw during an opponent's turn makes a Tentacle.
#[test]
fn watcher_in_the_water_makes_a_tentacle_on_an_opponents_turn() {
    let mut runner = watcher_runner();
    runner.state_mut().active_player = P1;
    draw_one(&mut runner);
    assert_eq!(
        runner.state().stack.len(),
        1,
        "the draw triggers the Watcher"
    );
    let mut events = Vec::new();
    resolve_top(runner.state_mut(), &mut events);
    assert_eq!(tentacles(&runner), 1);
}

fn runner_attack(energy: u32, accept: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let runner_id = scenario
        .add_creature_from_oracle(P0, "Lightning Runner", 2, 2, RUNNER)
        .id();
    let bear = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].energy = energy;
    runner.pass_both_players();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![
                (runner_id, AttackTarget::Player(P1)),
                (bear, AttackTarget::Player(P1)),
            ],
            bands: vec![],
        })
        .expect("DeclareAttackers should succeed");
    for _ in 0..10 {
        runner.advance_until_stack_empty();
        if runner.waiting_for_kind() == "OptionalEffectChoice" {
            runner
                .act(GameAction::DecideOptionalEffect { accept })
                .expect("optional payment decision");
            continue;
        }
        if runner.state().stack.is_empty() {
            break;
        }
    }
    (runner, runner_id, bear)
}

/// CR 500.8 + CR 608.2c: paying eight energy untaps your creatures and adds a
/// combat phase.
#[test]
fn lightning_runner_paid_untaps_and_adds_a_combat_phase() {
    let (runner, runner_id, bear) = runner_attack(6, true);
    assert_eq!(runner.state().players[0].energy, 0, "8 energy paid");
    assert!(
        !runner.state().extra_phases.is_empty(),
        "paying must schedule an additional combat phase"
    );
    assert!(!runner.state().objects[&runner_id].tapped);
    assert!(!runner.state().objects[&bear].tapped);
}

/// CR 608.2c: declining the payment does nothing more.
#[test]
fn lightning_runner_declined_does_nothing() {
    let (runner, _, bear) = runner_attack(6, false);
    assert_eq!(runner.state().players[0].energy, 8);
    assert!(runner.state().extra_phases.is_empty());
    assert!(runner.state().objects[&bear].tapped);
}

/// CR 608.2c: without eight energy there is nothing to pay.
#[test]
fn lightning_runner_short_of_energy_does_nothing() {
    let (runner, _, bear) = runner_attack(2, true);
    assert_eq!(runner.state().players[0].energy, 4);
    assert!(runner.state().extra_phases.is_empty());
    assert!(runner.state().objects[&bear].tapped);
}

fn cyclone_upkeep(pay: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    let cyclone = scenario
        .add_creature(P0, "Cyclone", 0, 0)
        .as_enchantment()
        .from_oracle_text(CYCLONE)
        .id();
    let bear = scenario.add_creature(P1, "Grizzly Bears", 2, 2).id();
    scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    for _ in 0..10 {
        runner.advance_until_stack_empty();
        if runner.waiting_for_kind() == "UnlessPayment" {
            runner
                .act(GameAction::PayUnlessCost { pay })
                .expect("unless payment decision");
            continue;
        }
        if runner.state().stack.is_empty() {
            break;
        }
    }
    (runner, cyclone, bear)
}

/// CR 118.12 + CR 608.2c: paying keeps Cyclone and deals the damage.
#[test]
fn cyclone_paid_deals_damage() {
    let (runner, cyclone, bear) = cyclone_upkeep(true);
    let s = runner.state();
    assert_eq!(s.objects[&cyclone].zone, Zone::Battlefield);
    assert_eq!(
        s.objects[&cyclone]
            .counters
            .get(&CounterType::Generic("wind".into()))
            .copied(),
        Some(1)
    );
    assert_eq!(s.players[0].life, 19);
    assert_eq!(s.players[1].life, 19);
    assert_eq!(s.objects[&bear].damage_marked, 1);
}

/// CR 118.12 + CR 608.2c: declining sacrifices Cyclone and deals no damage.
#[test]
fn cyclone_declined_is_sacrificed_without_damage() {
    let (runner, cyclone, bear) = cyclone_upkeep(false);
    let s = runner.state();
    assert_ne!(
        s.objects.get(&cyclone).map(|o| o.zone),
        Some(Zone::Battlefield)
    );
    assert_eq!(s.players[0].life, 20);
    assert_eq!(s.players[1].life, 20);
    assert_eq!(s.objects[&bear].damage_marked, 0);
}
