//! CR 723: control of a player while a spell resolves (Word of Command).

use crate::types::ability::{EffectError, EffectKind, ResolvedAbility, TargetRef};
use crate::types::events::GameEvent;
use crate::types::game_state::{CommandControl, GameState};

/// CR 723.1 + CR 723.5: the resolving spell's controller makes the decisions of the chosen card's
/// owner while this spell, and then that card as a spell, resolve. When each resolution ends is
/// read from the stack object that is resolving (`turn_control`), so nothing has to end it.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let chosen = ability
        .targets
        .iter()
        .rev()
        .find_map(|target| match target {
            TargetRef::Object(card) => Some(*card),
            TargetRef::Player(_) => None,
        });
    let owner = chosen.and_then(|card| state.objects.get(&card).map(|object| object.owner));
    if let (Some(played), Some(controlled)) = (chosen, owner) {
        state.command_control = Some(CommandControl {
            controller: ability.controller,
            controlled,
            spell: ability.source_id,
            played,
        });
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::CommandPlayer,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
