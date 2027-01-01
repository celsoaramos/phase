//! A spell set aside whole, to be put onto the stack again later (Ertai's Meddling).

use crate::types::ability::{
    Effect, EffectError, EffectKind, OriginalSpellAct, ResolvedAbility, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

/// CR 707.10 + CR 608.2h: `Keep` reads the spell as it last existed on the stack; `PutOnStack`
/// puts the card back there with the same choices. It was not cast again, so nothing is
/// announced and its targets are checked only as it resolves (CR 608.2b).
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    act: OriginalSpellAct,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    match act {
        OriginalSpellAct::Keep => {
            for target in &ability.targets {
                if let TargetRef::Object(card) = target {
                    keep(state, *card);
                }
            }
        }
        OriginalSpellAct::PutOnStack => put_on_stack(state, ability.source_id, events),
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::from(&ability.effect),
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

fn keep(state: &mut GameState, card: ObjectId) {
    // CR 400.7: the newest incarnation is the spell that has just left.
    let original = state
        .departed_stack_spells
        .get(&card)
        .and_then(|records| records.iter().max_by_key(|(incarnation, _)| **incarnation))
        .map(|(_, record)| Box::new(record.entry.clone()));
    if let Some(object) = state
        .objects
        .get_mut(&card)
        .filter(|object| object.zone == Zone::Exile)
    {
        object.original_spell = original;
    }
}

fn put_on_stack(state: &mut GameState, card: ObjectId, events: &mut Vec<GameEvent>) {
    let Some(mut entry) = state
        .objects
        .get_mut(&card)
        .filter(|object| object.zone == Zone::Exile)
        .and_then(|object| object.original_spell.take())
    else {
        return;
    };
    crate::game::zones::move_to_zone(state, card, Zone::Stack, events);
    let Some(object) = state.objects.get_mut(&card) else {
        return;
    };
    object.controller = entry.controller;
    entry.id = card;
    crate::game::stack::push_to_stack(state, *entry, events);
}
