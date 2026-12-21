//! Cobertura (MEC, bloco mec19): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Answer every prompt (choosing `targets` when asked) and pass priority until
/// the stack is empty again.
fn settle(runner: &mut GameRunner, targets: &[TargetRef]) {
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: targets.to_vec(),
            },
            WaitingFor::DamageSourceChoice { options, .. } => GameAction::ChooseDamageSource {
                source: chosen_source(options, targets),
            },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the stack never emptied");
}

/// CR 609.7a: the damage source named among `targets`, else the first option.
fn chosen_source(options: &[ObjectId], targets: &[TargetRef]) -> ObjectId {
    targets
        .iter()
        .find_map(|target| match target {
            TargetRef::Object(id) if options.contains(id) => Some(*id),
            _ => None,
        })
        .unwrap_or(options[0])
}

/// Cast `spell` for whoever holds priority, choosing `targets`, and let it resolve.
fn cast_at(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    settle(runner, targets);
}

/// End the current turn, declining every attack.
fn pass_to_next_turn(runner: &mut GameRunner) {
    let turn = runner.state().turn_number;
    for _ in 0..120 {
        if runner.state().turn_number > turn {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("ending the turn");
    }
    panic!("the turn never ended");
}

/// Hand priority to `player` within the current step.
fn give_priority_to(runner: &mut GameRunner, player: PlayerId) {
    for _ in 0..4 {
        match runner.state().waiting_for {
            WaitingFor::Priority { player: holder } if holder == player => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            ref other => panic!("expected a priority window, got {other:?}"),
        }
    }
    panic!("{player:?} never received priority");
}

/// A free instant in P0's hand: "~ deals `amount` damage to any target."
fn burn(sc: &mut GameScenario, name: &str, amount: u32) -> ObjectId {
    sc.add_spell_to_hand(P0, name, true)
        .from_oracle_text(&format!("~ deals {amount} damage to any target."))
        .with_mana_cost(free())
        .id()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

const EQUAL_TREATMENT: &str = "If any source would deal 1 or more damage to a permanent or player this turn, it deals 2 damage to that permanent or player instead.\nDraw a card.";

struct EqualBoard {
    runner: GameRunner,
    wall: ObjectId,
    bolt: ObjectId,
    ping: ObjectId,
    late_bolt: ObjectId,
}

/// P0 holds Equal Treatment (when `cast_it`), a 3-damage bolt, a 1-damage ping
/// and a second bolt; P1 controls a 0/5 wall.
fn equal_board(cast_it: bool) -> EqualBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let wall = sc.add_creature(P1, "Stone Wall", 0, 5).id();
    let bolt = burn(&mut sc, "Big Bolt", 3);
    let ping = burn(&mut sc, "Small Ping", 1);
    let late_bolt = burn(&mut sc, "Late Bolt", 3);
    let equal = sc
        .add_spell_to_hand_from_oracle(P0, "Equal Treatment", true, EQUAL_TREATMENT)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    if cast_it {
        let hand = runner.state().players[0].hand.len();
        cast_at(&mut runner, equal, &[]);
        assert_eq!(
            runner.state().players[0].hand.len(),
            hand,
            "Equal Treatment leaves the hand and draws a card"
        );
    }
    EqualBoard {
        runner,
        wall,
        bolt,
        ping,
        late_bolt,
    }
}

/// CR 611.2a + CR 614.1a: for the rest of the turn, every source that would
/// deal damage deals exactly 2 instead — a 3-damage bolt to a player and a
/// 1-damage ping to a creature both deal 2. The effect ends at cleanup.
#[test]
fn equal_treatment_plays() {
    let mut board = equal_board(true);
    cast_at(&mut board.runner, board.bolt, &[TargetRef::Player(P1)]);
    assert_eq!(life(&board.runner, P1), 18, "the 3-damage bolt deals 2");
    cast_at(
        &mut board.runner,
        board.ping,
        &[TargetRef::Object(board.wall)],
    );
    assert_eq!(
        board.runner.state().objects[&board.wall].damage_marked,
        2,
        "the 1-damage ping deals 2"
    );

    pass_to_next_turn(&mut board.runner);
    give_priority_to(&mut board.runner, P0);
    cast_at(&mut board.runner, board.late_bolt, &[TargetRef::Player(P1)]);
    assert_eq!(
        life(&board.runner, P1),
        15,
        "next turn the bolt deals its full 3 again"
    );
}

/// Control: without Equal Treatment the same spells deal their printed damage.
#[test]
fn equal_treatment_control_prints_damage() {
    let mut board = equal_board(false);
    cast_at(&mut board.runner, board.bolt, &[TargetRef::Player(P1)]);
    assert_eq!(life(&board.runner, P1), 17);
    cast_at(
        &mut board.runner,
        board.ping,
        &[TargetRef::Object(board.wall)],
    );
    assert_eq!(board.runner.state().objects[&board.wall].damage_marked, 1);
    assert_eq!(
        board.runner.state().objects[&board.late_bolt].zone,
        Zone::Hand
    );
}

const DARK_SPHERE: &str = "{T}, Sacrifice this artifact: The next time a source of your choice would deal damage to you this turn, prevent half that damage, rounded down.";

/// P0 burns itself for 5 twice. With `sphere`, P0 activates Dark Sphere while
/// the first burn is on the stack and chooses that burn as the source.
/// Returns P0's life after each burn.
fn dark_sphere(sphere: bool) -> (i32, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let sphere_id = sc
        .add_artifact_from_oracle(P0, "Dark Sphere", DARK_SPHERE)
        .id();
    let first = sc
        .add_spell_to_hand(P0, "First Burn", true)
        .from_oracle_text("~ deals 5 damage to target player.")
        .with_mana_cost(free())
        .id();
    let second = sc
        .add_spell_to_hand(P0, "Second Burn", true)
        .from_oracle_text("~ deals 5 damage to target player.")
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();

    let card_id = runner.state().objects[&first].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: first,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the first burn is cast");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P0)],
            })
            .expect("P0 targets itself");
    }
    if sphere {
        runner
            .act(GameAction::ActivateAbility {
                source_id: sphere_id,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("Dark Sphere is activated");
    }
    settle(
        &mut runner,
        &[TargetRef::Player(P0), TargetRef::Object(first)],
    );
    let after_first = life(&runner, P0);
    cast_at(&mut runner, second, &[TargetRef::Player(P0)]);
    (after_first, life(&runner, P0))
}

/// CR 615.1a + CR 614.5 + CR 609.7a: Dark Sphere prevents half of the next
/// damage from the chosen source, rounded down (2 of 5), once; the next burn
/// deals its full 5.
#[test]
fn dark_sphere_plays() {
    assert_eq!(dark_sphere(true), (17, 12));
}

/// Control: without Dark Sphere both burns deal 5.
#[test]
fn dark_sphere_control_without_the_sphere() {
    assert_eq!(dark_sphere(false), (15, 10));
}
