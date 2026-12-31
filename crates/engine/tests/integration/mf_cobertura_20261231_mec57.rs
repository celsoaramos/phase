//! MagicFinder coverage, lane C (mec57): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::game::casting::effective_spell_cost;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

// ---------------------------------------------------------------------------
// Korvold, Gleeful Glutton
// ---------------------------------------------------------------------------

const KORVOLD_GLEEFUL_GLUTTON: &str = "This spell costs {1} less to cast for each card type among permanents you've sacrificed this turn.\nFlying, trample, haste\nWhenever Korvold deals combat damage to a player, put X +1/+1 counters on Korvold and draw X cards, where X is the number of permanent types among cards in your graveyard.";

const SAC_OUTLET: &str = "Sacrifice a permanent: You gain 1 life.";

fn korvold_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![
            ManaCostShard::Black,
            ManaCostShard::Red,
            ManaCostShard::Green,
        ],
        generic: 4,
    }
}

struct KorvoldBoard {
    runner: GameRunner,
    korvold: ObjectId,
    outlet: ObjectId,
    artifact_creature: ObjectId,
    enchantment: ObjectId,
    land: ObjectId,
    opponent_outlet: ObjectId,
    opponent_enchantment: ObjectId,
}

/// Three players; P0 in its precombat main phase with Korvold in hand, a
/// sacrifice outlet, an artifact creature, an enchantment and a land. P1 has
/// its own outlet and an enchantment.
fn korvold_board() -> KorvoldBoard {
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PreCombatMain);
    let korvold = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Korvold, Gleeful Glutton",
            4,
            4,
            KORVOLD_GLEEFUL_GLUTTON,
        )
        .with_mana_cost(korvold_cost())
        .id();
    let outlet = s
        .add_creature_from_oracle(P0, "Altar Keeper", 1, 1, SAC_OUTLET)
        .id();
    let artifact_creature = s
        .add_creature(P0, "Iron Bot", 1, 1)
        .as_artifact_creature()
        .id();
    let enchantment = s
        .add_enchantment_from_oracle(P0, "Quiet Charm", "Hexproof")
        .id();
    let land = s.add_land(P0, "Plain Ground").id();
    let opponent_outlet = s
        .add_creature_from_oracle(P1, "Rival Altar", 1, 1, SAC_OUTLET)
        .id();
    let opponent_enchantment = s
        .add_enchantment_from_oracle(P1, "Rival Charm", "Hexproof")
        .id();
    KorvoldBoard {
        runner: s.build(),
        korvold,
        outlet,
        artifact_creature,
        enchantment,
        land,
        opponent_outlet,
        opponent_enchantment,
    }
}

/// Activates `outlet` for `player` (who holds priority) and sacrifices
/// `victim` to pay its cost. The ability stays on the stack.
fn sacrifice_with(runner: &mut GameRunner, outlet: ObjectId, victim: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: outlet,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activating the sacrifice outlet must succeed");
    let choices = match &runner.state().waiting_for {
        WaitingFor::PayCost {
            kind: PayCostKind::Sacrifice,
            choices,
            ..
        } => choices.clone(),
        other => panic!("expected a Sacrifice PayCost prompt, got {other:?}"),
    };
    assert!(
        choices.contains(&victim),
        "{victim:?} must be sacrificeable"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![victim],
        })
        .expect("paying the sacrifice cost must succeed");
}

fn resolve(runner: &mut GameRunner) {
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never emptied: {:?}", runner.state().stack);
}

fn korvold_generic(runner: &GameRunner, player: PlayerId, korvold: ObjectId) -> u32 {
    match effective_spell_cost(runner.state(), player, korvold) {
        Some(ManaCost::Cost { shards, generic }) => {
            assert_eq!(
                shards,
                vec![
                    ManaCostShard::Black,
                    ManaCostShard::Red,
                    ManaCostShard::Green
                ],
                "the reduction is generic only"
            );
            generic
        }
        other => panic!("Korvold must be castable with a mana cost, got {other:?}"),
    }
}

/// CR 601.2f + CR 701.21a + CR 205.2a: each card type among the permanents P0
/// sacrificed this turn takes {1} off — an artifact creature is two types, an
/// enchantment a third, a land a fourth — read from what they were as they
/// were sacrificed.
#[test]
fn korvold_costs_one_less_per_card_type_you_sacrificed_this_turn() {
    let mut board = korvold_board();
    let runner = &mut board.runner;
    assert_eq!(korvold_generic(runner, P0, board.korvold), 4);

    sacrifice_with(runner, board.outlet, board.artifact_creature);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 2);

    sacrifice_with(runner, board.outlet, board.enchantment);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 1);

    sacrifice_with(runner, board.outlet, board.land);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 0);
}

/// Control: a card type repeats nothing, and another player's sacrifice is not
/// one "you've sacrificed" — P1 sacrificing its enchantment leaves Korvold's
/// cost where P0's own artifact creature put it.
#[test]
fn korvold_ignores_repeated_types_and_opponents_sacrifices() {
    let mut board = korvold_board();
    let runner = &mut board.runner;
    sacrifice_with(runner, board.outlet, board.artifact_creature);
    // P0 passes with its ability on the stack, so P1 gets priority and
    // sacrifices its own enchantment in response.
    runner.act(GameAction::PassPriority).expect("P0 passes");
    assert_eq!(
        runner.state().waiting_for.acting_player(),
        Some(P1),
        "{:?}",
        runner.state().waiting_for
    );
    sacrifice_with(runner, board.opponent_outlet, board.opponent_enchantment);
    resolve(runner);
    assert_eq!(korvold_generic(runner, P0, board.korvold), 2);
}

// ---------------------------------------------------------------------------
// Valgavoth, Harrower of Souls — "Whenever an opponent loses life for the first
// time during each of their turns, ..." (CR 603.2: the first time is read from
// the turn's history; ruling: if Valgavoth enters after that opponent already
// lost life this turn, a later loss doesn't trigger it.)
// ---------------------------------------------------------------------------

const VALGAVOTH_HARROWER_OF_SOULS: &str = "Flying\nWard—Pay 2 life.\nWhenever an opponent loses life for the first time during each of their turns, put a +1/+1 counter on Valgavoth and draw a card.";

const SELF_DRAIN: &str = "{T}: You lose 1 life.";

const REANIMATOR: &str = "{T}: Return target creature card from your graveyard to the battlefield.";

fn give_priority(runner: &mut GameRunner, player: PlayerId) {
    runner.state_mut().priority_player = player;
    runner.state_mut().waiting_for = WaitingFor::Priority { player };
}

/// Activate `source`'s first ability for its controller and settle the stack,
/// aiming any target choice at `target`.
fn activate_and_settle(
    runner: &mut GameRunner,
    player: PlayerId,
    source: ObjectId,
    target: Option<ObjectId>,
) {
    give_priority(runner, player);
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability can be activated");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let target = target.expect("no target was expected");
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(target)),
                    })
                    .expect("choose the target");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack never emptied");
}

struct ValgavothBoard {
    runner: GameRunner,
    valgavoth: ObjectId,
    drains: [ObjectId; 2],
    reanimator: ObjectId,
}

/// Three players, during P1's precombat main phase. P1 controls two
/// "{T}: You lose 1 life." artifacts; P0 controls Valgavoth (on the
/// battlefield or in its graveyard) and a reanimation artifact.
fn valgavoth_board(on_battlefield: bool) -> ValgavothBoard {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::PreCombatMain);
    let valgavoth = if on_battlefield {
        s.add_creature_from_oracle(
            P0,
            "Valgavoth, Harrower of Souls",
            4,
            5,
            VALGAVOTH_HARROWER_OF_SOULS,
        )
        .id()
    } else {
        let mut card = s.add_creature_to_graveyard(P0, "Valgavoth, Harrower of Souls", 4, 5);
        card.from_oracle_text(VALGAVOTH_HARROWER_OF_SOULS);
        card.id()
    };
    let reanimator = s
        .add_artifact_from_oracle(P0, "Reanimator", REANIMATOR)
        .id();
    let drains = [
        s.add_artifact_from_oracle(P1, "Drain A", SELF_DRAIN).id(),
        s.add_artifact_from_oracle(P1, "Drain B", SELF_DRAIN).id(),
    ];
    s.add_card_to_library_top(P0, "Library Card");
    s.add_card_to_library_top(P0, "Library Card");
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    give_priority(&mut runner, P1);
    ValgavothBoard {
        runner,
        valgavoth,
        drains,
        reanimator,
    }
}

fn valgavoth_counters(runner: &GameRunner, valgavoth: ObjectId) -> u32 {
    runner
        .state()
        .objects
        .get(&valgavoth)
        .and_then(|object| {
            object
                .counters
                .get(&engine::types::counter::CounterType::Plus1Plus1)
                .copied()
        })
        .unwrap_or(0)
}

/// Control: Valgavoth is on the battlefield all turn. The opponent's first
/// loss of their turn triggers it once; the second loss does not.
#[test]
fn valgavoth_triggers_on_the_opponents_first_loss_of_their_turn_only() {
    let ValgavothBoard {
        mut runner,
        valgavoth,
        drains,
        ..
    } = valgavoth_board(true);
    let hand = runner.state().players[0].hand.len();

    activate_and_settle(&mut runner, P1, drains[0], None);
    assert_eq!(valgavoth_counters(&runner, valgavoth), 1);
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);

    activate_and_settle(&mut runner, P1, drains[1], None);
    assert_eq!(valgavoth_counters(&runner, valgavoth), 1, "second loss");
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);
}

/// Ruling: Valgavoth enters during the opponent's turn after that opponent
/// already lost life, so the opponent's next loss is not their first and
/// doesn't trigger it.
#[test]
fn valgavoth_entering_after_the_first_loss_does_not_trigger() {
    let ValgavothBoard {
        mut runner,
        valgavoth,
        drains,
        reanimator,
    } = valgavoth_board(false);

    activate_and_settle(&mut runner, P1, drains[0], None);
    activate_and_settle(&mut runner, P0, reanimator, Some(valgavoth));
    let valgavoth = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Valgavoth, Harrower of Souls")
        .expect("Valgavoth returned to the battlefield");
    let hand = runner.state().players[0].hand.len();

    activate_and_settle(&mut runner, P1, drains[1], None);
    assert_eq!(valgavoth_counters(&runner, valgavoth), 0);
    assert_eq!(runner.state().players[0].hand.len(), hand);
}
