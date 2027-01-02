//! CR 701.20a + CR 608.2c + CR 201.2: Stomping Slabs — "Reveal the top seven
//! cards of your library, then put those cards on the bottom of your library in
//! any order. If a card named Stomping Slabs was revealed this way, Stomping
//! Slabs deals 7 damage to any target." The past-tense gate reads the same
//! revealed set as "is revealed this way".

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const STOMPING_SLABS: &str = "Reveal the top seven cards of your library, then put those cards on the bottom of your library in any order. If a card named Stomping Slabs was revealed this way, Stomping Slabs deals 7 damage to any target.";

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Three players. P0's library holds seven named cards on top, the fifth of
/// which is `fifth`, and one more below them. P0 casts Stomping Slabs at P1.
fn stomping_slabs(fifth: &str) -> GameRunner {
    let mut sc = GameScenario::new_n_player(3, 37);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(
        P0,
        &["L1", "L2", "L3", "L4", fifth, "L6", "L7", "Stomping Slabs"],
    );
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Stomping Slabs", false, STOMPING_SLABS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_player(P1).commit();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| panic!("no legal answer to {other:?}"));
                act(&mut runner, action);
            }
        }
    }
    runner
}

/// CR 201.2: a revealed card named Stomping Slabs makes the spell deal 7 damage
/// to its target; the other players are untouched.
#[test]
fn stomping_slabs_deals_seven_when_a_namesake_was_revealed() {
    let runner = stomping_slabs("Stomping Slabs");
    assert_eq!(runner.life(P1), 13);
    assert_eq!(runner.life(P0), 20);
    assert_eq!(runner.life(P2), 20);
    let library = &runner.state().players[0].library;
    assert_eq!(
        library.len(),
        8,
        "the revealed cards went back to the library"
    );
    let top = runner.state().objects[&library[0]].name.clone();
    assert_eq!(
        top, "Stomping Slabs",
        "the unrevealed eighth card is now on top"
    );
}

/// Control case: the namesake is the eighth card, not among the seven
/// revealed, so no damage is dealt.
#[test]
fn stomping_slabs_deals_nothing_without_a_revealed_namesake() {
    let runner = stomping_slabs("L5");
    assert_eq!(runner.life(P1), 20);
    assert_eq!(runner.state().players[0].library.len(), 8);
}
