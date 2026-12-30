//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 36: cartas da triagem
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn mana(kind: ManaType) -> ManaUnit {
    ManaUnit::new(kind, ObjectId(0), false, vec![])
}

fn fund(runner: &mut GameRunner, kinds: &[ManaType]) {
    for kind in kinds {
        let _ = runner.state_mut().add_mana_to_pool(P0, mana(*kind));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId, targets: Vec<ObjectId>) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets,
            payment_mode: Default::default(),
        },
    );
}

fn hand_size(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

/// Pass priority, declining combat, until P0's precombat main of a later turn.
fn advance_to_next_p0_main(runner: &mut GameRunner, after_turn: u32) {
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
// Lifestream's Blessing: X measured as the spell is cast
// ---------------------------------------------------------------------------

const LIFESTREAM: &str = "Draw X cards, where X is the greatest power among creatures you controlled as you cast this spell. If this spell was cast from exile, you gain twice X life.\nForetell {4}{G} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)";

struct LifestreamTable {
    runner: GameRunner,
    blessing: ObjectId,
    giant: ObjectId,
    murder: ObjectId,
}

/// P0 controls a 2/2 and a 5/5, holds Lifestream's Blessing and a free
/// "Destroy target creature." instant; both libraries are stocked.
fn lifestream_table() -> LifestreamTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let blessing = sc
        .add_spell_to_hand_from_oracle(P0, "Lifestream's Blessing", true, LIFESTREAM)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 4,
        })
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.add_creature(P0, "Small Bear", 2, 2);
    let giant = sc.add_creature(P0, "Hill Giant", 5, 5).id();
    sc.add_creature(P1, "Rival Colossus", 9, 9);
    sc.with_library_top(P0, &["Island"; 12]);
    sc.with_library_top(P1, &["Forest"; 12]);
    LifestreamTable {
        runner: sc.build(),
        blessing,
        giant,
        murder,
    }
}

const GREEN_SIX: [ManaType; 6] = [
    ManaType::Green,
    ManaType::Green,
    ManaType::Colorless,
    ManaType::Colorless,
    ManaType::Colorless,
    ManaType::Colorless,
];

/// Cast from the hand: X is the greatest power among P0's creatures (5, not
/// the opponent's 9), and a spell not cast from exile gains no life.
#[test]
fn lifestreams_blessing_from_hand_draws_greatest_power_and_gains_no_life() {
    let LifestreamTable {
        mut runner,
        blessing,
        ..
    } = lifestream_table();
    let hand = hand_size(&runner);
    fund(&mut runner, &GREEN_SIX);
    cast(&mut runner, blessing, vec![]);
    settle(&mut runner);
    assert_eq!(zone(&runner, blessing), Zone::Graveyard);
    // The Blessing left the hand; five cards came in.
    assert_eq!(hand_size(&runner), hand - 1 + 5);
    assert_eq!(runner.life(P0), 20);
}

/// CR 601.2b + CR 107.3i: X is measured as the spell is cast. The 5/5 dies in
/// response, yet the Blessing still draws five.
#[test]
fn lifestreams_blessing_keeps_x_measured_as_it_was_cast() {
    let LifestreamTable {
        mut runner,
        blessing,
        giant,
        murder,
    } = lifestream_table();
    let hand = hand_size(&runner);
    fund(&mut runner, &GREEN_SIX);
    cast(&mut runner, blessing, vec![]);
    cast(&mut runner, murder, vec![]);
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(giant)],
        },
    );
    settle(&mut runner);
    assert_eq!(zone(&runner, giant), Zone::Graveyard, "the 5/5 died first");
    assert_eq!(
        hand_size(&runner),
        hand - 2 + 5,
        "X stayed the five measured as the Blessing was cast"
    );
}

/// Foretold, then cast from exile on a later turn: draw X and gain twice X.
#[test]
fn lifestreams_blessing_cast_from_exile_gains_twice_x_life() {
    let LifestreamTable {
        mut runner,
        blessing,
        ..
    } = lifestream_table();
    assert!(
        runner.state().objects[&blessing]
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::Foretell(_))),
        "the printed Foretell line gives the card foretell"
    );
    let foretell_turn = runner.state().turn_number;
    fund(&mut runner, &[ManaType::Colorless, ManaType::Colorless]);
    let card_id = runner.state().objects[&blessing].card_id;
    act(
        &mut runner,
        GameAction::Foretell {
            object_id: blessing,
            card_id,
        },
    );
    assert_eq!(zone(&runner, blessing), Zone::Exile);
    advance_to_next_p0_main(&mut runner, foretell_turn);
    let hand = hand_size(&runner);
    fund(
        &mut runner,
        &[
            ManaType::Green,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    cast(&mut runner, blessing, vec![]);
    settle(&mut runner);
    assert_eq!(zone(&runner, blessing), Zone::Graveyard);
    assert_eq!(hand_size(&runner), hand + 5, "drew X = 5");
    assert_eq!(runner.life(P0), 30, "gained twice X life");
}
