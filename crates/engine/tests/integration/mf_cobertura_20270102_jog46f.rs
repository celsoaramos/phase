//! CR 700.2e: Misfortune — "An opponent chooses one — / • You put a +1/+1
//! counter on each creature you control and gain 4 life. / • You put a -1/-1
//! counter on each creature that player controls and Misfortune deals 4 damage
//! to that player."
//!
//! With several opponents the caster names which one chooses; that opponent
//! picks the mode, and "that player" is the opponent who chose. The other
//! opponent is untouched. With one opponent there is nothing to name.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastOpponentChoicePurpose, CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const MISFORTUNE: &str = "An opponent chooses one —\n• You put a +1/+1 counter on each creature you control and gain 4 life.\n• You put a -1/-1 counter on each creature that player controls and Misfortune deals 4 damage to that player.";

struct Table {
    runner: GameRunner,
    spell: ObjectId,
    mine: ObjectId,
    first: ObjectId,
    second: Option<ObjectId>,
}

/// `players` seats; each has one 3/3. P0 holds Misfortune.
fn table(players: u8) -> Table {
    let mut sc = GameScenario::new_n_player(players, 46);
    sc.at_phase(Phase::PreCombatMain);
    let mine = sc.add_creature(P0, "Caster Bear", 3, 3).id();
    let first = sc.add_creature(P1, "First Bear", 3, 3).id();
    let second = (players > 2).then(|| sc.add_creature(P2, "Second Bear", 3, 3).id());
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Misfortune", false, MISFORTUNE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    Table {
        runner: sc.build(),
        spell,
        mine,
        first,
        second,
    }
}

fn cast(table: &mut Table) {
    let card_id = table.runner.state().objects[&table.spell].card_id;
    table
        .runner
        .act(GameAction::CastSpell {
            object_id: table.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Misfortune");
}

fn select_mode(table: &mut Table, chooser: PlayerId, mode: usize) {
    match &table.runner.state().waiting_for {
        WaitingFor::ModeChoice { player, .. } => {
            assert_eq!(*player, chooser, "the chosen opponent picks the mode")
        }
        other => panic!("expected the mode choice, got {other:?}"),
    }
    table
        .runner
        .act(GameAction::SelectModes {
            indices: vec![mode],
        })
        .expect("mode accepted");
    table.runner.advance_until_stack_empty();
    assert_eq!(
        table.runner.state().objects[&table.spell].zone,
        Zone::Graveyard
    );
}

fn counters(runner: &GameRunner, id: ObjectId, kind: CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(0)
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn name_the_chooser(table: &mut Table, opponent: PlayerId) {
    match &table.runner.state().waiting_for {
        WaitingFor::ChooseGiftRecipient {
            player,
            candidates,
            purpose: CastOpponentChoicePurpose::ModeChooser { .. },
            ..
        } => {
            assert_eq!(*player, P0, "the caster names the chooser");
            assert_eq!(candidates, &vec![P1, P2]);
        }
        other => panic!("expected the caster to name an opponent, got {other:?}"),
    }
    table
        .runner
        .act(GameAction::ChooseGiftRecipient { opponent })
        .expect("opponent named");
}

/// Three players: the caster names P2, who chooses the second mode. P2's
/// creature gets the -1/-1 counter and P2 takes 4; P1 is untouched.
#[test]
fn the_named_opponent_chooses_and_that_player_is_the_chooser() {
    let mut table = table(3);
    cast(&mut table);
    name_the_chooser(&mut table, P2);
    select_mode(&mut table, P2, 1);

    let runner = &table.runner;
    let second = table.second.expect("three players");
    assert_eq!(counters(runner, second, CounterType::Minus1Minus1), 1);
    assert_eq!(life(runner, P2), 16);
    assert_eq!(counters(runner, table.first, CounterType::Minus1Minus1), 0);
    assert_eq!(life(runner, P1), 20);
    assert_eq!(counters(runner, table.mine, CounterType::Minus1Minus1), 0);
    assert_eq!(life(runner, P0), 20);
}

/// Three players: the named P1 chooses the first mode; the caster's creature
/// gets a +1/+1 counter and the caster gains 4. Nobody else is hurt.
#[test]
fn the_first_mode_helps_the_caster() {
    let mut table = table(3);
    cast(&mut table);
    name_the_chooser(&mut table, P1);
    select_mode(&mut table, P1, 0);

    let runner = &table.runner;
    assert_eq!(counters(runner, table.mine, CounterType::Plus1Plus1), 1);
    assert_eq!(life(runner, P0), 24);
    assert_eq!(counters(runner, table.first, CounterType::Minus1Minus1), 0);
    assert_eq!(
        [life(runner, P1), life(runner, P2)],
        [20, 20],
        "no damage in the first mode"
    );
}

/// Control: with one opponent there is nothing to name; that opponent chooses
/// at once, and the second mode hits them.
#[test]
fn one_opponent_chooses_without_being_named() {
    let mut table = table(2);
    cast(&mut table);
    select_mode(&mut table, P1, 1);

    let runner = &table.runner;
    assert_eq!(counters(runner, table.first, CounterType::Minus1Minus1), 1);
    assert_eq!(life(runner, P1), 16);
    assert_eq!(counters(runner, table.mine, CounterType::Minus1Minus1), 0);
    assert_eq!(life(runner, P0), 20);
}
