//! Cobertura (MEC, bloco mec22): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const BENALISH_COMMANDER: &str = "Benalish Commander's power and toughness are each equal to the number of Soldiers you control.\nSuspend X\u{2014}{X}{W}{W}. X can't be 0.\nWhenever a time counter is removed from this card while it's exiled, create a 1/1 white Soldier creature token.";
const DETRITIVORE: &str = "Detritivore's power and toughness are each equal to the number of nonbasic land cards in your opponents' graveyards.\nSuspend X\u{2014}{X}{3}{R}. X can't be 0. (Rather than cast this card from your hand, you may pay {X}{3}{R} and exile it with X time counters on it. At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. It has haste.)\nWhenever a time counter is removed from this card while it's exiled, destroy target nonbasic land.";
const FUNGAL_BEHEMOTH: &str = "Fungal Behemoth's power and toughness are each equal to the number of +1/+1 counters on creatures you control.\nSuspend X\u{2014}{X}{G}{G}. X can't be 0. (Rather than cast this card from your hand, you may pay {X}{G}{G} and exile it with X time counters on it. At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. It has haste.)\nWhenever a time counter is removed from this card while it's exiled, you may put a +1/+1 counter on target creature.";

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn pool_size(runner: &GameRunner) -> usize {
    runner.state().players[0].mana_pool.units().count()
}

fn time_counters(runner: &GameRunner, card: ObjectId) -> u32 {
    runner.state().objects[&card]
        .counters
        .get(&CounterType::Time)
        .copied()
        .unwrap_or(0)
}

/// P0's precombat main phase with `name` (a Suspend X creature) in hand.
fn suspend_board(name: &str, oracle: &str) -> (GameScenario, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Plains", "Plains", "Plains", "Plains"]);
    scenario.with_library_top(P1, &["Plains", "Plains", "Plains", "Plains"]);
    let card = scenario
        .add_creature_to_hand(P0, name, 0, 0)
        .from_oracle_text_with_keywords(&["Suspend"], oracle)
        .id();
    (scenario, card)
}

/// The synthesized CR 702.62a hand action ("pay [cost] and exile it with X time
/// counters on it").
fn suspend_action(runner: &GameRunner, card: ObjectId) -> usize {
    runner.state().objects[&card]
        .abilities
        .iter()
        .position(|a| {
            a.activation_zone == Some(Zone::Hand)
                && matches!(
                    a.effect.as_ref(),
                    Effect::PutCounter {
                        counter_type: CounterType::Time,
                        ..
                    }
                )
        })
        .expect("Suspend X gives the card its hand action")
}

/// Take the suspend special action for X = `x`; returns the `ChooseXValue`
/// floor the engine offered.
fn suspend_for(runner: &mut GameRunner, card: ObjectId, x: u32) -> u32 {
    let index = suspend_action(runner, card);
    runner
        .act(GameAction::ActivateAbility {
            source_id: card,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the suspend action can be taken");
    let WaitingFor::ChooseXValue { min, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "CR 107.3d: X is announced first, found {:?}",
            runner.state().waiting_for
        );
    };
    runner
        .act(GameAction::ChooseX { value: x })
        .expect("X is announced");
    for _ in 0..10 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = engine::ai_support::legal_actions(runner.state())
            .first()
            .cloned()
            .expect("a payment step");
        runner.act(action).expect("payment");
    }
    min
}

/// Move to P0's next turn and play it to the precombat main phase, answering
/// every prompt: targets from `targets`, optional choices with `accept`.
fn next_upkeep(runner: &mut GameRunner, targets: &[TargetRef], accept: bool) {
    let state = runner.state_mut();
    state.turn_number += 2;
    state.phase = Phase::Untap;
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    runner.auto_advance_to_main_phase();
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::SelectTargets {
                    targets: targets.to_vec(),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the upkeep never settled");
}

fn soldiers(runner: &GameRunner, player: PlayerId) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|obj| {
            obj.zone == Zone::Battlefield
                && obj.controller == player
                && obj.card_types.subtypes.iter().any(|s| s == "Soldier")
        })
        .count()
}

#[test]
fn benalish_commander_suspends_with_x_time_counters() {
    let (scenario, commander) = suspend_board("Benalish Commander", BENALISH_COMMANDER);
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let floor = suspend_for(&mut runner, commander, 2);
    assert_eq!(floor, 1, "X can't be 0");
    assert_eq!(runner.state().objects[&commander].zone, Zone::Exile);
    assert_eq!(
        time_counters(&runner, commander),
        2,
        "CR 702.62a: exiled with X time counters"
    );
    assert_eq!(pool_size(&runner), 0, "paid {{X}}{{W}}{{W}} with X = 2");
    assert!(
        runner.state().stack.is_empty(),
        "the action doesn't use the stack"
    );

    next_upkeep(&mut runner, &[], true);
    assert_eq!(
        time_counters(&runner, commander),
        1,
        "one counter per upkeep"
    );
    assert_eq!(runner.state().objects[&commander].zone, Zone::Exile);
    assert_eq!(
        soldiers(&runner, P0),
        1,
        "removing a time counter in exile creates a Soldier"
    );
}

#[test]
fn suspend_x_cannot_be_zero() {
    let (scenario, commander) = suspend_board("Benalish Commander", BENALISH_COMMANDER);
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let index = suspend_action(&runner, commander);
    runner
        .act(GameAction::ActivateAbility {
            source_id: commander,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the suspend action can be started");
    let WaitingFor::ChooseXValue { min, max, .. } = runner.state().waiting_for.clone() else {
        panic!("X is announced first");
    };
    assert_eq!(
        (min, max),
        (1, 2),
        "X can't be 0; {{W}}{{W}}{{2}} pays X up to 2"
    );
    assert!(
        runner.act(GameAction::ChooseX { value: 0 }).is_err(),
        "X can't be 0"
    );
    assert_eq!(runner.state().objects[&commander].zone, Zone::Hand);
    assert_eq!(time_counters(&runner, commander), 0);
}

#[test]
fn detritivore_suspended_destroys_a_nonbasic_land_each_upkeep() {
    let (mut scenario, detritivore) = suspend_board("Detritivore", DETRITIVORE);
    let wasteland = scenario
        .add_land_from_oracle(P1, "Wasteland", "{T}: Add {C}.")
        .id();
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[
            ManaType::Red,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    suspend_for(&mut runner, detritivore, 2);
    assert_eq!(time_counters(&runner, detritivore), 2);
    assert_eq!(pool_size(&runner), 0, "paid {{X}}{{3}}{{R}} with X = 2");

    next_upkeep(&mut runner, &[TargetRef::Object(wasteland)], true);
    assert_eq!(time_counters(&runner, detritivore), 1);
    assert_eq!(
        runner.state().objects[&wasteland].zone,
        Zone::Graveyard,
        "the counter removal destroys the nonbasic land"
    );
}

#[test]
fn fungal_behemoth_suspended_grows_a_creature_each_upkeep() {
    let (mut scenario, behemoth) = suspend_board("Fungal Behemoth", FUNGAL_BEHEMOTH);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    give_mana(
        &mut runner,
        &[
            ManaType::Green,
            ManaType::Green,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    suspend_for(&mut runner, behemoth, 3);
    assert_eq!(time_counters(&runner, behemoth), 3);

    next_upkeep(&mut runner, &[TargetRef::Object(bear)], true);
    assert_eq!(time_counters(&runner, behemoth), 2);
    assert_eq!(
        runner.state().objects[&bear]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(1),
        "the counter removal puts a +1/+1 counter on the target"
    );
}
