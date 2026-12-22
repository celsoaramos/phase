//! Cobertura, faixa A (jog7): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Hand-size gate on the target's controller and "the difference" count
// (CR 402.1 + CR 608.2c): Isildur's Fateful Strike
// ---------------------------------------------------------------------------

const ISILDUR: &str = "Destroy target creature. If its controller has more than four cards in hand, they exile cards from their hand equal to the difference.";

/// P0 casts Isildur's Fateful Strike at P1's creature; P1 holds `hand_size`
/// cards. Returns the runner, the creature, P1's hand, and how many cards P1
/// was asked to exile (`None` when no exile prompt appeared).
fn strike(hand_size: usize) -> (GameRunner, ObjectId, Vec<ObjectId>, Option<usize>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_vanilla(P1, 2, 2);
    let hand: Vec<ObjectId> = (0..hand_size)
        .map(|i| scenario.add_card_to_hand(P1, &format!("P1 card {i}")))
        .collect();
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Isildur's Fateful Strike", false, ISILDUR)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(creature).resolve();
    let mut asked = None;
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    break;
                }
            }
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P1, "the creature's controller picks the exiles");
                asked = Some(count);
                let chosen: Vec<ObjectId> = cards.into_iter().take(count).collect();
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("the exile choice is accepted");
            }
            other => panic!("unexpected prompt while resolving Isildur: {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "the spell fully resolves");
    (runner, creature, hand, asked)
}

fn in_zone(runner: &GameRunner, ids: &[ObjectId], zone: Zone) -> usize {
    ids.iter()
        .filter(|id| runner.state().objects[id].zone == zone)
        .count()
}

#[test]
fn isildurs_fateful_strike_exiles_down_to_four_cards() {
    let (runner, creature, hand, asked) = strike(7);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, Some(3), "seven in hand: the difference over four");
    assert_eq!(in_zone(&runner, &hand, Zone::Exile), 3);
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}

#[test]
fn isildurs_fateful_strike_spares_a_hand_of_four() {
    let (runner, creature, hand, asked) = strike(4);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, None, "four cards is not more than four");
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}
