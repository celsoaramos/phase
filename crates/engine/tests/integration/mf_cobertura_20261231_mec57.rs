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
