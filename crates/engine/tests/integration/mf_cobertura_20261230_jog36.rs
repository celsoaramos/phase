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

// ---------------------------------------------------------------------------
// Sinister Concierge: each card exiled this way gains suspend
// ---------------------------------------------------------------------------

const CONCIERGE: &str = "When this creature dies, you may exile it and put three time counters on it. If you do, exile up to one target creature and put three time counters on it. Each card exiled this way that doesn't have suspend gains suspend. (For each card with suspend, its owner removes a time counter from it at the beginning of their upkeep. When the last is removed, they may cast it without paying its mana cost. Those creature spells have haste.)";

struct ConciergeTable {
    runner: GameRunner,
    concierge: ObjectId,
    ogre: ObjectId,
    drifter: ObjectId,
    murder: ObjectId,
}

/// P0's Sinister Concierge and a free "Destroy target creature."; P1's Ogre and
/// a Drifter that already has suspend.
fn concierge_table() -> ConciergeTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let concierge = sc
        .add_creature_from_oracle(P0, "Sinister Concierge", 2, 1, CONCIERGE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let ogre = sc
        .add_creature(P1, "Rival Ogre", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let drifter = sc
        .add_creature(P1, "Rival Drifter", 1, 1)
        .with_keyword(Keyword::Suspend {
            count: 2,
            cost: ManaCost::generic(1),
        })
        .id();
    sc.with_library_top(P0, &["Island"; 8]);
    sc.with_library_top(P1, &["Forest"; 8]);
    ConciergeTable {
        runner: sc.build(),
        concierge,
        ogre,
        drifter,
        murder,
    }
}

fn time_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Time)
        .copied()
        .unwrap_or(0)
}

/// The card's effective suspend instances where it now is (CR 113.2c).
fn suspend_instances(runner: &GameRunner, id: ObjectId) -> usize {
    engine::game::keywords::effective_keyword_instances(
        runner.state(),
        id,
        engine::types::keywords::KeywordKind::Suspend,
    )
    .len()
}

/// Kill the Concierge and answer its dies trigger: `target` for "up to one
/// target creature", `accept` for "you may exile it".
fn concierge_dies(table: &mut ConciergeTable, target: Option<ObjectId>, accept: bool) {
    let runner = &mut table.runner;
    cast(runner, table.murder, vec![]);
    act(
        runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(table.concierge)],
        },
    );
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::SelectTargets {
                    targets: target.map(TargetRef::Object).into_iter().collect(),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

/// CR 702.62a: the Concierge and the creature it takes are exiled with three
/// time counters each and gain suspend; a card that already has suspend does
/// not gain a second instance.
#[test]
fn sinister_concierge_exiles_itself_and_a_creature_with_suspend() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), true);
    let runner = &table.runner;
    for id in [concierge, ogre] {
        assert_eq!(zone(runner, id), Zone::Exile, "{id:?} is exiled");
        assert_eq!(
            time_counters(runner, id),
            3,
            "{id:?} has three time counters"
        );
        assert_eq!(suspend_instances(runner, id), 1, "{id:?} has suspend once");
    }
}

/// "Each card exiled this way that doesn't have suspend": a creature that
/// already has suspend keeps its one instance.
#[test]
fn sinister_concierge_does_not_double_an_existing_suspend() {
    let mut table = concierge_table();
    let drifter = table.drifter;
    concierge_dies(&mut table, Some(drifter), true);
    let runner = &table.runner;
    assert_eq!(zone(runner, drifter), Zone::Exile);
    assert_eq!(time_counters(runner, drifter), 3);
    assert_eq!(suspend_instances(runner, drifter), 1, "no second suspend");
}

/// Control: declining leaves the Concierge in the graveyard and takes nothing.
#[test]
fn sinister_concierge_declined_exiles_nothing() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), false);
    let runner = &table.runner;
    assert_eq!(zone(runner, concierge), Zone::Graveyard);
    assert_eq!(zone(runner, ogre), Zone::Battlefield);
    assert_eq!(suspend_instances(runner, concierge), 0);
}

/// CR 702.62a + CR 702.62b: the granted suspend works. With its last time
/// counter removed at its owner's upkeep, the Concierge is cast without paying
/// its mana cost and, as a creature spell cast this way, has haste.
#[test]
fn sinister_concierge_granted_suspend_casts_it_with_haste() {
    let mut table = concierge_table();
    let (concierge, ogre) = (table.concierge, table.ogre);
    concierge_dies(&mut table, Some(ogre), true);
    let runner = &mut table.runner;
    runner
        .state_mut()
        .objects
        .get_mut(&concierge)
        .unwrap()
        .counters
        .insert(engine::types::counter::CounterType::Time, 1);
    let turn = runner.state().turn_number;
    for _ in 0..200 {
        if zone(runner, concierge) == Zone::Battlefield && runner.state().stack.is_empty() {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    assert_eq!(
        zone(runner, concierge),
        Zone::Battlefield,
        "cast from exile"
    );
    assert!(
        runner.state().turn_number > turn,
        "on its owner's next upkeep"
    );
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(
        time_counters(runner, ogre),
        2,
        "P1's card ticked once, at P1's own upkeep in between"
    );
    assert!(
        engine::game::keywords::object_has_effective_keyword_kind(
            runner.state(),
            concierge,
            engine::types::keywords::KeywordKind::Haste,
        ),
        "a creature spell cast this way has haste"
    );
}
