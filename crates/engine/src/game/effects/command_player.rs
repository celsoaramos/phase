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
        for object in [ability.source_id, played] {
            if let Some(object) = state.objects.get_mut(&object) {
                object.command_control = Some(Box::new(CommandControl {
                    controller: ability.controller,
                    controlled,
                    played,
                }));
            }
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::CommandPlayer,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// CR 723.1: the control ends with the resolution it was for. A chosen card that wasn't cast is not
/// being played for anyone any more.
pub(crate) fn finish(state: &mut GameState, resolved: crate::types::identifiers::ObjectId) {
    let Some(command) = state
        .objects
        .get_mut(&resolved)
        .and_then(|object| object.command_control.take())
    else {
        return;
    };
    if let Some(played) = state.objects.get_mut(&command.played) {
        if played.zone != crate::types::zones::Zone::Stack {
            played.command_control = None;
        }
    }
}
