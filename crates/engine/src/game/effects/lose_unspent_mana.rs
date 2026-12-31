use crate::types::ability::{Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;

/// CR 106.4: a player loses all unspent mana as an effect resolves ("that player loses all
/// unspent mana" — Mana Short, Power Sink). The mana leaves through the same replaceable event
/// as a step's end, so effects that turn lost mana into another type apply.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::LoseUnspentMana { target } = &ability.effect else {
        return Ok(());
    };
    if let Some(player) = super::resolve_player_for_context_ref(state, ability, target) {
        crate::game::turns::lose_all_unspent_mana(state, player, events);
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::LoseUnspentMana,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
