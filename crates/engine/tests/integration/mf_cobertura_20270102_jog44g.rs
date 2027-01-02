//! CR 603.4 + CR 102.1 + CR 109.4: Wild Mammoth and Thoughtbound Primoc — "At
//! the beginning of your upkeep, if a player controls more creatures [Wizards]
//! than each other player, the player who controls the most creatures
//! [Wizards] gains control of this creature." The intervening-if needs one
//! player strictly ahead of every other; that player gains control.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const WILD_MAMMOTH: &str = "At the beginning of your upkeep, if a player controls more creatures than each other player, the player who controls the most creatures gains control of this creature.";

const THOUGHTBOUND_PRIMOC: &str = "Flying\nAt the beginning of your upkeep, if a player controls more Wizards than each other player, the player who controls the most Wizards gains control of this creature.";

/// Pass through the turns until `player`'s upkeep step has ended.
fn run_through_upkeep_of(runner: &mut GameRunner, player: PlayerId) {
    let mut seen_upkeep = false;
    for _ in 0..2000 {
        let state = runner.state();
        if state.active_player == player && state.phase == Phase::Upkeep {
            seen_upkeep = true;
        } else if seen_upkeep {
            return;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .expect("no attack");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("never left {player:?}'s upkeep");
}

/// Every seat draws on the way round the table; a stocked library keeps each
/// player in the game.
fn stock_libraries(sc: &mut GameScenario) {
    for player in [P0, P1, P2] {
        for i in 0..3 {
            sc.add_card_to_library_top(player, &format!("Filler {i}"));
        }
    }
}

fn controller(runner: &GameRunner, id: ObjectId) -> PlayerId {
    runner.state().objects[&id].controller
}

/// P0 controls the Mammoth and `p0_extra` more creatures; P1 and P2 control the
/// given numbers of creatures. Runs to the end of P0's next upkeep.
fn mammoth(p0_extra: usize, p1: usize, p2: usize) -> PlayerId {
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::End);
    let mammoth = sc
        .add_creature_from_oracle(P0, "Wild Mammoth", 3, 5, WILD_MAMMOTH)
        .id();
    for (player, n) in [(P0, p0_extra), (P1, p1), (P2, p2)] {
        for i in 0..n {
            sc.add_creature(player, &format!("Body {i}"), 0, 1);
        }
    }
    stock_libraries(&mut sc);
    let mut runner = sc.build();
    run_through_upkeep_of(&mut runner, P0);
    controller(&runner, mammoth)
}

/// P1 controls three creatures, more than P0 (the Mammoth alone) and P2 (one):
/// P1 gains control of the Mammoth.
#[test]
fn wild_mammoth_goes_to_the_player_with_the_most_creatures() {
    assert_eq!(mammoth(0, 3, 1), P1);
}

/// Control: P1 and P2 tie for the most creatures, so no player controls more
/// than each other player and the Mammoth stays with P0 (CR 603.4).
#[test]
fn wild_mammoth_stays_when_the_most_creatures_is_tied() {
    assert_eq!(mammoth(0, 2, 2), P0);
}

/// The Mammoth counts toward its controller: P0 with the Mammoth and two more
/// creatures leads, and keeps it.
#[test]
fn wild_mammoth_stays_with_a_controller_who_leads() {
    assert_eq!(mammoth(2, 1, 2), P0);
}

/// Thoughtbound Primoc counts Wizards only: P2 controls the only two Wizards
/// while P1 controls more non-Wizard creatures, so P2 gains control.
#[test]
fn thoughtbound_primoc_goes_to_the_player_with_the_most_wizards() {
    let mut sc = GameScenario::new_n_player(3, 67);
    sc.at_phase(Phase::End);
    let primoc = sc
        .add_creature_from_oracle(P0, "Thoughtbound Primoc", 2, 3, THOUGHTBOUND_PRIMOC)
        .id();
    for i in 0..4 {
        sc.add_creature(P1, &format!("Soldier {i}"), 0, 1);
    }
    for i in 0..2 {
        let mut wizard = sc.add_creature(P2, &format!("Wizard {i}"), 0, 1);
        wizard.with_subtypes(vec!["Human", "Wizard"]);
    }
    stock_libraries(&mut sc);
    let mut runner = sc.build();
    run_through_upkeep_of(&mut runner, P0);
    assert_eq!(controller(&runner, primoc), P2);
}
