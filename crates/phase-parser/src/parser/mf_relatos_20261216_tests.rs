//! Relatos da mesa do MagicFinder de 15/12/2026. Texto impresso conferido no
//! card-data do motor.

use super::test_helpers::parse;
use crate::types::ability::{PlayerFilter, TriggerCondition};

/// CR 603.4 + CR 102.1: The Watcher in the Water — "Whenever you draw a card
/// during an opponent's turn" keeps the turn window as an intervening-if.
#[test]
fn watcher_in_the_water_draw_trigger_keeps_the_opponents_turn_window() {
    let parsed = parse(
        "The Watcher in the Water enters tapped with nine stun counters on it.\nWhenever you draw a card during an opponent's turn, create a 1/1 blue Tentacle creature token.",
        "The Watcher in the Water",
        &[],
        &["Creature"],
        &["Kraken"],
    );
    assert_eq!(parsed.triggers.len(), 1, "{parsed:#?}");
    assert_eq!(
        parsed.triggers[0].condition,
        Some(TriggerCondition::DuringPlayersTurn {
            player: PlayerFilter::Opponent,
        })
    );
}

/// The bare "Whenever you draw a card" (Sheoldred) stays unrestricted.
#[test]
fn bare_you_draw_a_card_stays_unrestricted() {
    let parsed = parse(
        "Whenever you draw a card, you gain 2 life.",
        "Sheoldred",
        &[],
        &["Creature"],
        &[],
    );
    assert_eq!(parsed.triggers[0].condition, None);
}
