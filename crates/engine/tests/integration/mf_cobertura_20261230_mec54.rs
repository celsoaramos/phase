//! MagicFinder coverage, lane C (mec54): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table where the text names a player.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Assault Suit
// ---------------------------------------------------------------------------

const ASSAULT_SUIT: &str = "Equipped creature gets +2/+2, has haste, can't attack you or planeswalkers you control, and can't be sacrificed.\nAt the beginning of each opponent's upkeep, you may have that player gain control of equipped creature until end of turn. If you do, untap it.\nEquip {3}";

struct SuitBoard {
    runner: GameRunner,
    suited: ObjectId,
    plain: ObjectId,
    walker: ObjectId,
}

/// Three players, P0's combat. P1 controls Assault Suit, attached to a
/// creature P0 controls (the state after the suit's upkeep trigger handed it
/// over), and a planeswalker. P0 also has an unequipped creature.
fn suit_board() -> SuitBoard {
    let mut scenario = GameScenario::new_n_player(3, 54);
    scenario.at_phase(Phase::BeginCombat);
    let suit = scenario
        .add_artifact_from_oracle(P1, "Assault Suit", ASSAULT_SUIT)
        .with_subtypes(vec!["Equipment"])
        .id();
    let suited = scenario.add_creature(P0, "Suited", 2, 2).id();
    let plain = scenario.add_creature(P0, "Plain", 2, 2).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Walker", "Walker", 4, "")
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&suit).unwrap().attached_to = Some(AttachTarget::Object(suited));
        state
            .objects
            .get_mut(&suited)
            .unwrap()
            .attachments
            .push(suit);
        state.layers_dirty.mark_full();
    }
    SuitBoard {
        runner,
        suited,
        plain,
        walker,
    }
}

/// CR 508.1c: the equipped creature can't attack the suit's controller nor a
/// planeswalker that player controls; another opponent is a legal target.
#[test]
fn assault_suit_equipped_creature_cant_attack_the_suits_controller() {
    let mut board = suit_board();
    assert!(
        board
            .runner
            .declare_attackers(&[(board.suited, AttackTarget::Player(P1))])
            .is_err(),
        "the suit's controller can't be attacked by the equipped creature"
    );
    let mut board = suit_board();
    assert!(
        board
            .runner
            .declare_attackers(&[(board.suited, AttackTarget::Planeswalker(board.walker))])
            .is_err(),
        "nor a planeswalker the suit's controller controls"
    );
    let mut board = suit_board();
    board
        .runner
        .declare_attackers(&[(board.suited, AttackTarget::Player(P2))])
        .expect("another opponent can be attacked");
}

/// Control: the unequipped creature on the same board attacks the suit's
/// controller freely.
#[test]
fn assault_suit_leaves_an_unequipped_creature_free_to_attack() {
    let mut board = suit_board();
    board
        .runner
        .declare_attackers(&[(board.plain, AttackTarget::Player(P1))])
        .expect("the restriction is on the equipped creature only");
}
