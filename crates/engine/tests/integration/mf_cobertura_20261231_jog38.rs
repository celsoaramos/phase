//! Cobertura 31/12, faixa A (jogadores e escolhas), bloco 38: cartas da fila
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn fund(runner: &mut GameRunner, kinds: &[ManaType]) {
    for kind in kinds {
        let _ = runner
            .state_mut()
            .add_mana_to_pool(P0, ManaUnit::new(*kind, ObjectId(0), false, vec![]));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
}

fn hand_size(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

fn life(runner: &GameRunner) -> i32 {
    runner.state().players[0].life
}

/// Pass priority, declining combat, until P0's precombat main of a later turn.
fn advance_to_next_p0_main(runner: &mut GameRunner) {
    let after_turn = runner.state().turn_number;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0
            && state.phase == Phase::PreCombatMain
            && state.turn_number > after_turn
            && state.stack.is_empty()
            && matches!(&state.waiting_for, WaitingFor::Priority { player } if *player == P0)
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            other => panic!("unexpected prompt while advancing turns: {other:?}"),
        };
        act(runner, action);
    }
    panic!("never reached P0's next main phase");
}

// ---------------------------------------------------------------------------
// Sigarda's Splendor: a life total noted for the enchantment (CR 607.2e)
// ---------------------------------------------------------------------------

const SIGARDA: &str = "As this enchantment enters, note your life total.\nAt the beginning of your upkeep, draw a card if your life total is greater than or equal to the last noted life total for this enchantment. Then note your life total.\nWhenever you cast a white spell, you gain 1 life.";

struct SigardaTable {
    runner: GameRunner,
    splendor: ObjectId,
    prayer: ObjectId,
    shock: ObjectId,
}

/// P0 (20 life) holds Sigarda's Splendor, a white "{W}: Draw a card." sorcery
/// and a red one; both libraries are stocked.
fn sigarda_table() -> SigardaTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let splendor = sc
        .add_enchantment_to_hand_from_oracle(P0, "Sigarda's Splendor", SIGARDA)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 2,
        })
        .id();
    let prayer = sc
        .add_spell_to_hand_from_oracle(P0, "Quiet Prayer", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Loud Prayer", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_library_top(P0, &["Plains"; 20]);
    sc.with_library_top(P1, &["Mountain"; 20]);
    let mut runner = sc.build();
    fund(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, splendor);
    settle(&mut runner);
    assert_eq!(runner.state().objects[&splendor].zone, Zone::Battlefield);
    SigardaTable {
        runner,
        splendor,
        prayer,
        shock,
    }
}

/// The upkeep draw compares the current life total with the one noted for the
/// enchantment: 17 against the 20 noted as it entered draws nothing, and the
/// upkeep notes 17 anyway; 19 against that 17 draws a card.
#[test]
fn sigardas_splendor_draws_only_at_or_above_the_last_noted_life_total() {
    let SigardaTable { mut runner, .. } = sigarda_table();

    runner.state_mut().players[0].life = 17;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 1,
        "17 is below the 20 noted as it entered: only the draw step's card"
    );

    runner.state_mut().players[0].life = 19;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 2,
        "19 is at least the 17 the last upkeep noted: the draw step and the trigger"
    );
}

/// Control: an unchanged life total is "greater than or equal to" the note, so
/// every upkeep draws; the note is the enchantment's, not the player's.
#[test]
fn sigardas_splendor_draws_with_an_unchanged_life_total() {
    let SigardaTable {
        mut runner,
        splendor,
        ..
    } = sigarda_table();
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(hand_size(&runner), before + 2);
    assert_eq!(life(&runner), 20);
    assert_eq!(
        runner.state().players[0].noted_number,
        None,
        "the life total is noted for the enchantment, not for its controller"
    );
    assert!(runner.state().objects[&splendor]
        .noted_values
        .iter()
        .all(|noted| noted.value == 20));
}

/// A new object has no notes (CR 400.7): returned to the battlefield, the
/// enchantment notes the life total again as it enters, and the upkeep reads
/// that note rather than the one made before it left.
#[test]
fn sigardas_splendor_returned_reads_only_its_new_note() {
    let SigardaTable {
        mut runner,
        splendor,
        ..
    } = sigarda_table();
    runner.state_mut().players[0].life = 12;
    engine::game::zones::move_to_zone(runner.state_mut(), splendor, Zone::Hand, &mut Vec::new());
    assert!(runner.state().objects[&splendor].noted_values.is_empty());
    fund(
        &mut runner,
        &[
            ManaType::White,
            ManaType::White,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, splendor);
    settle(&mut runner);
    runner.state_mut().players[0].life = 13;
    let before = hand_size(&runner);
    advance_to_next_p0_main(&mut runner);
    assert_eq!(
        hand_size(&runner),
        before + 2,
        "13 is at least the 12 noted as it re-entered (not the 20 noted before)"
    );
}

/// "Whenever you cast a white spell, you gain 1 life": the white sorcery gains
/// a life, the red one does not.
#[test]
fn sigardas_splendor_gains_life_only_for_white_spells() {
    let SigardaTable {
        mut runner,
        prayer,
        shock,
        ..
    } = sigarda_table();
    fund(&mut runner, &[ManaType::White]);
    cast(&mut runner, prayer);
    settle(&mut runner);
    assert_eq!(life(&runner), 21);
    fund(&mut runner, &[ManaType::Red]);
    cast(&mut runner, shock);
    settle(&mut runner);
    assert_eq!(life(&runner), 21);
}
