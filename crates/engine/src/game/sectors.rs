//! CR 702.158: the alpha, beta and gamma sectors of a permanent with space sculptor (Space
//! Beleren).

use crate::game::players;
use crate::types::ability::{
    ChoiceType, ChoiceValue, Effect, EffectError, EffectKind, ResolvedAbility, Sector,
};
use crate::types::card_type::CoreType;
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::statics::StaticMode;

/// The players who control a permanent with space sculptor.
fn sculptors(state: &GameState) -> Vec<(ObjectId, PlayerId)> {
    crate::game::functioning_abilities::battlefield_active_statics(state)
        .filter(|(_, definition)| definition.mode == StaticMode::SpaceSculptor)
        .map(|(source, _)| (source.id, source.controller))
        .collect()
}

/// CR 702.158c: the next creature to be given a sector, and who chooses. Players without a
/// permanent with space sculptor choose before the others; within each, in turn order.
fn next_unassigned(
    state: &GameState,
    sculptors: &[(ObjectId, PlayerId)],
) -> Option<(PlayerId, ObjectId)> {
    let holds = |player: PlayerId| sculptors.iter().any(|(_, holder)| *holder == player);
    let mut order = players::apnap_order(state);
    order.sort_by_key(|player| holds(*player));
    order.into_iter().find_map(|player| {
        state.battlefield.iter().copied().find_map(|id| {
            let object = state.objects.get(&id)?;
            (object.controller == player
                && object.sector.is_none()
                && object.card_types.core_types.contains(&CoreType::Creature))
            .then_some((player, id))
        })
    })
}

/// CR 704.5u + CR 702.158b: asks for the next missing designation, or ends every designation once
/// nothing with space sculptor is left. Returns whether a player is now choosing.
pub(crate) fn check_sectors_sba(state: &mut GameState, events: &mut Vec<GameEvent>) -> bool {
    if !matches!(state.waiting_for, WaitingFor::Priority { .. }) {
        return false;
    }
    let sculptors = sculptors(state);
    let Some((sculptor, controller)) = sculptors.first().copied() else {
        if !sculpting_ability_on_stack(state) {
            // Only the objects that hold one are written, so a board without sectors stays shared.
            let designated: Vec<ObjectId> = state
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    state
                        .objects
                        .get(id)
                        .is_some_and(|object| object.sector.is_some())
                })
                .collect();
            for id in designated {
                if let Some(object) = state.objects.get_mut(&id) {
                    object.sector = None;
                }
            }
        }
        return false;
    };
    if next_unassigned(state, &sculptors).is_none() {
        return false;
    }
    let assign = ResolvedAbility::new(
        Effect::AssignSector { creature: None },
        vec![],
        sculptor,
        controller,
    );
    resolve(state, &assign, None, events).is_ok()
}

/// CR 702.158b: "or an ability whose source has space sculptor".
fn sculpting_ability_on_stack(state: &GameState) -> bool {
    state.stack.iter().any(|entry| {
        state.objects.get(&entry.source_id).is_some_and(|source| {
            source
                .base_static_definitions
                .iter()
                .any(|definition| definition.mode == StaticMode::SpaceSculptor)
        })
    })
}

/// One answer at a time: the choice just made is for `creature`, and the next one waits with the
/// rest of this instruction behind it.
pub(crate) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    creature: Option<ObjectId>,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    if let Some(creature) = creature {
        let sector = match state.last_named_choice.take() {
            Some(ChoiceValue::Label(label)) => Sector::ALL
                .into_iter()
                .find(|sector| sector.name() == label),
            _ => None,
        };
        if let Some(object) = state.objects.get_mut(&creature) {
            object.sector = sector;
        }
    }
    let sculptors = sculptors(state);
    if let Some((player, next)) =
        next_unassigned(state, &sculptors).filter(|_| !sculptors.is_empty())
    {
        let mut rest = ability.clone();
        rest.effect = Effect::AssignSector {
            creature: Some(next),
        };
        rest.sub_ability = None;
        crate::game::effects::append_to_pending_continuation(state, Some(Box::new(rest)));
        let options: Vec<String> = Sector::ALL
            .into_iter()
            .map(|sector| sector.name().to_string())
            .collect();
        let choice_type = ChoiceType::Labeled {
            options: options.clone(),
        };
        state.waiting_for = WaitingFor::NamedChoice {
            decision_subject_id: Some(next),
            player,
            free_entry: choice_type.free_entry(),
            choice_type,
            options,
            source: None,
            persist_player: None,
        };
        return Ok(());
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::AssignSector,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
