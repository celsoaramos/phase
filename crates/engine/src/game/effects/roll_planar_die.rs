//! "Roll the planar die" as an instruction (Fractured Powerstone), and the face kept when more
//! than one die is rolled for it (Ichor Elixir).

use crate::types::ability::{EffectError, EffectKind, PlanarDieFace, ResolvedAbility};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;

/// CR 901.9 + CR 706.6: with no face settled yet the dice are rolled, which may ask the roller
/// for the face to keep; the answer comes back here with that face.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    landed: Option<PlanarDieFace>,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let roller = ability.controller;
    match landed {
        Some(face) => crate::game::planechase::land_planar_die(state, roller, face, events),
        None => {
            crate::game::planechase::roll_planar_dice(state, roller, ability.source_id, events);
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::RollPlanarDie,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
