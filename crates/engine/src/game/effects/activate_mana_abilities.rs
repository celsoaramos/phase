use crate::game::engine::EngineError;
use crate::game::filter::{matches_target_filter, FilterContext};
use crate::game::mana_sources::{self, PriorityManaRoute};
use crate::types::ability::{Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, ManaAbilityResume, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::mana::ManaSourceSelection;
use crate::types::player::PlayerId;
use crate::types::zones::Zone;

/// How far a forced activation sweep got before it returned.
pub(crate) enum ForcedActivationProgress {
    /// Every listed permanent either had its mana ability activated or has
    /// none the player can activate.
    Done,
    /// `state.waiting_for` holds a prompt: the player's pick among the
    /// remaining permanents' mana abilities, or one a mana ability raised.
    Paused,
}

/// CR 605.3 + CR 608.2c: "target player activates a mana ability of each land
/// they control" (Drain Power, Pygmy Hippo). The player activates one mana
/// ability of each permanent matching the filter that they control, choosing
/// the ability and the mana it makes. A permanent with no mana ability the
/// player can activate (already tapped, an unpayable cost) is skipped.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::ActivateManaAbilityOfEach { player, filter } = &ability.effect else {
        return Ok(());
    };
    if let Some(player) = super::resolve_player_for_context_ref(state, ability, player) {
        let ctx = FilterContext::from_ability(ability);
        let permanents: Vec<ObjectId> =
            state
                .battlefield
                .iter()
                .copied()
                .filter(|id| {
                    state.objects.get(id).is_some_and(|obj| {
                        obj.zone == Zone::Battlefield && obj.controller == player
                    }) && matches_target_filter(state, *id, filter, &ctx)
                })
                .collect();
        advance(state, player, ability.source_id, permanents, events)
            .map_err(|error| EffectError::InvalidParam(error.to_string()))?;
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::ActivateManaAbilityOfEach,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// The mana abilities `player` can activate now among `remaining`, one row per
/// ability and mana choice (CR 605.3a).
fn remaining_options(
    state: &GameState,
    player: PlayerId,
    remaining: &[ObjectId],
) -> Vec<ManaSourceSelection> {
    mana_sources::activatable_mana_source_selections(state, player)
        .into_iter()
        .filter(|selection| remaining.contains(&selection.source.object_id))
        .collect()
}

/// CR 605.3 + CR 608.2c: activate the mana abilities still owed. A permanent
/// whose mana abilities allow only one activation is activated directly (no
/// choice exists); when a choice remains the player is asked, and the sweep
/// continues from their answer.
pub(crate) fn advance(
    state: &mut GameState,
    player: PlayerId,
    source_id: ObjectId,
    mut remaining: Vec<ObjectId>,
    events: &mut Vec<GameEvent>,
) -> Result<ForcedActivationProgress, EngineError> {
    loop {
        let options = remaining_options(state, player, &remaining);
        remaining.retain(|id| {
            options
                .iter()
                .any(|selection| selection.source.object_id == *id)
        });
        if remaining.is_empty() {
            return Ok(ForcedActivationProgress::Done);
        }
        let forced = remaining.iter().find_map(|id| {
            let mut rows = options
                .iter()
                .filter(|selection| selection.source.object_id == *id);
            match (rows.next(), rows.next()) {
                (Some(only), None) => Some(only.clone()),
                _ => None,
            }
        });
        let Some(selection) = forced else {
            state.waiting_for = WaitingFor::ForcedManaActivation {
                player,
                source_id,
                remaining,
                options,
            };
            return Ok(ForcedActivationProgress::Paused);
        };
        if activate(state, player, source_id, &selection, &mut remaining, events)?.is_paused() {
            return Ok(ForcedActivationProgress::Paused);
        }
    }
}

impl ForcedActivationProgress {
    fn is_paused(&self) -> bool {
        matches!(self, ForcedActivationProgress::Paused)
    }
}

/// CR 605.3a + CR 605.3b + CR 605.4a: activate `selection`'s mana ability for
/// the sweep. It resolves at once; a prompt the ability raises (a color
/// choice, a replacement choice) pauses the sweep, which its completion
/// resumes through `ManaAbilityResume::ForcedManaActivation`.
fn activate(
    state: &mut GameState,
    player: PlayerId,
    source_id: ObjectId,
    selection: &ManaSourceSelection,
    remaining: &mut Vec<ObjectId>,
    events: &mut Vec<GameEvent>,
) -> Result<ForcedActivationProgress, EngineError> {
    let land = selection.source.object_id;
    remaining.retain(|id| *id != land);
    let resume = ManaAbilityResume::ForcedManaActivation {
        player,
        source_id,
        remaining: remaining.clone(),
    };
    let events_before = events.len();
    // The sweep's marker stands while its activation runs inline: a completion
    // that reaches the mana root without a prompt hands it back
    // (`resume_after_activation`) instead of carrying the sweep on from inside
    // this call.
    let prior = std::mem::replace(
        &mut state.waiting_for,
        sweep_marker(player, source_id, remaining.clone()),
    );
    let waiting_for = match mana_sources::priority_mana_route(state, selection) {
        Some(PriorityManaRoute::LandTap) => {
            crate::game::engine::handle_tap_land_for_mana(state, player, selection, resume, events)?
        }
        _ => {
            mana_sources::activate_mana_source_selection(state, player, selection, events, resume)?
        }
    };
    // CR 605.4a: triggered mana abilities of this activation resolve with it.
    crate::game::triggers::resolve_tap_mana_triggers_inline(state, events, events_before);
    if is_sweep_resume(&waiting_for) {
        state.waiting_for = prior;
        return Ok(ForcedActivationProgress::Done);
    }
    state.waiting_for = waiting_for;
    Ok(ForcedActivationProgress::Paused)
}

/// The sweep's own resume marker: a forced-activation prompt with no options,
/// which the sweep recomputes. A mana ability that resolved without a prompt
/// hands it back (`mana_abilities::resume_waiting_for`).
pub(crate) fn sweep_marker(
    player: PlayerId,
    source_id: ObjectId,
    remaining: Vec<ObjectId>,
) -> WaitingFor {
    WaitingFor::ForcedManaActivation {
        player,
        source_id,
        remaining,
        options: Vec::new(),
    }
}

fn is_sweep_resume(waiting_for: &WaitingFor) -> bool {
    matches!(waiting_for, WaitingFor::ForcedManaActivation { options, .. } if options.is_empty())
}

/// CR 605.3b + CR 608.2c: a sweep activation's mana ability completed. Inline
/// (the sweep's marker still stands, `activate` is on the call stack) the
/// marker goes back to `activate`, which carries the sweep on; after a prompt
/// that activation raised was answered, the sweep resumes from here.
pub(crate) fn resume_after_activation(
    state: &mut GameState,
    player: PlayerId,
    source_id: ObjectId,
    remaining: Vec<ObjectId>,
    events: &mut Vec<GameEvent>,
) -> Result<WaitingFor, EngineError> {
    if is_sweep_resume(&state.waiting_for) {
        return Ok(sweep_marker(player, source_id, remaining));
    }
    resume(state, player, source_id, remaining, events)
}

/// CR 605.3a + CR 608.2c: the player answered the forced-activation prompt
/// with one of its rows; activate it and carry the sweep on. Returns the next
/// prompt, or the resumed resolution once nothing is owed.
pub(crate) fn answer(
    state: &mut GameState,
    player: PlayerId,
    source_id: ObjectId,
    mut remaining: Vec<ObjectId>,
    options: &[ManaSourceSelection],
    selection: &ManaSourceSelection,
    events: &mut Vec<GameEvent>,
) -> Result<WaitingFor, EngineError> {
    if !options.contains(selection) {
        return Err(EngineError::InvalidAction(
            "That mana ability is not one this effect makes you activate".to_string(),
        ));
    }
    if activate(state, player, source_id, selection, &mut remaining, events)?.is_paused() {
        return Ok(state.waiting_for.clone());
    }
    resume(state, player, source_id, remaining, events)
}

/// CR 608.2c: continue the sweep after one of its activations completed —
/// directly, or once a prompt that activation raised was answered. When
/// nothing is owed, the rest of the resolution runs.
pub(crate) fn resume(
    state: &mut GameState,
    player: PlayerId,
    source_id: ObjectId,
    remaining: Vec<ObjectId>,
    events: &mut Vec<GameEvent>,
) -> Result<WaitingFor, EngineError> {
    match advance(state, player, source_id, remaining, events)? {
        ForcedActivationProgress::Paused => Ok(state.waiting_for.clone()),
        ForcedActivationProgress::Done => {
            state.waiting_for = WaitingFor::Priority { player };
            state.priority_player = player;
            crate::game::engine::resume_pending_continuation_if_priority(state, events)?;
            Ok(state.waiting_for.clone())
        }
    }
}
