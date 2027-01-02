//! CR 109.4 + CR 701.21a: Shape Anew — "The controller of target artifact
//! sacrifices it, then reveals cards from the top of their library until they
//! reveal an artifact card. That player puts that card onto the battlefield,
//! then shuffles all other cards revealed this way into their library." The
//! targeted artifact's controller sacrifices it and digs their own library;
//! the caster's library is untouched.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const SHAPE_ANEW: &str = "The controller of target artifact sacrifices it, then reveals cards from the top of their library until they reveal an artifact card. That player puts that card onto the battlefield, then shuffles all other cards revealed this way into their library.";

struct Setup {
    runner: GameRunner,
    old: ObjectId,
    new: ObjectId,
    skipped: ObjectId,
}

/// Three players; `owner` controls "Old Relic" and its library holds a land
/// above an artifact. Every player's library also holds filler. P0 casts
/// Shape Anew at Old Relic.
fn shape_anew(owner: PlayerId) -> Setup {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Filler"]);
    }
    let new = sc
        .add_creature_to_library_top(owner, "New Relic", 1, 1)
        .as_artifact()
        .id();
    let skipped = sc.add_land_to_library_top(owner, "Skipped Land").id();
    let old = sc
        .add_artifact_from_oracle(owner, "Old Relic", "{T}: You gain 1 life.")
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Shape Anew", false, SHAPE_ANEW)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_objects(&[old]).commit();
    for _ in 0..30 {
        if runner.state().stack.is_empty() {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "Shape Anew resolved");
    Setup {
        runner,
        old,
        new,
        skipped,
    }
}

/// At P1's artifact: P1 sacrifices it, the first artifact of P1's library
/// enters under P1's control and the land above it goes back into P1's library.
#[test]
fn shape_anew_digs_the_artifact_controllers_library() {
    let s = shape_anew(P1);
    let state = s.runner.state();
    assert_eq!(state.objects[&s.old].zone, Zone::Graveyard);
    assert_eq!(state.objects[&s.new].zone, Zone::Battlefield);
    assert_eq!(state.objects[&s.new].controller, P1);
    assert_eq!(state.objects[&s.skipped].zone, Zone::Library);
    assert!(state.players[1].library.contains(&s.skipped));
    assert_eq!(state.players[1].library.len(), 2, "the land and the filler");
    assert_eq!(
        state.players[0].library.len(),
        1,
        "the caster's library is untouched"
    );
    assert_eq!(state.players[2].library.len(), 1);
}

/// Control: at P2's artifact, P2's library is the one dug and P1's stays.
#[test]
fn shape_anew_at_another_player_digs_that_players_library() {
    let s = shape_anew(P2);
    let state = s.runner.state();
    assert_eq!(state.objects[&s.new].zone, Zone::Battlefield);
    assert_eq!(state.objects[&s.new].controller, P2);
    assert_eq!(state.players[2].library.len(), 2);
    assert_eq!(state.players[1].library.len(), 1);
}
