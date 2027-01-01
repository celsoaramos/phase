//! CR 702.65a + CR 701.12e: Resolver for `Effect::AuraSwap` — "You may exchange this
//! permanent with an Aura card in your hand." The chosen card enters attached to what this
//! Aura enchants as this one goes to its owner's hand. CR 702.65b: if either half can't be
//! completed, nothing happens.

use crate::game::game_object::AttachTarget;
use crate::game::zone_pipeline::{self, SimultaneousMoveResult, ZoneMoveRequest};
use crate::types::ability::{EffectError, EffectKind, ResolvedAbility, TargetRef};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    if let Some((card, host)) = exchange(state, ability) {
        let requests = vec![
            ZoneMoveRequest::effect(ability.source_id, Zone::Hand, ability.source_id),
            ZoneMoveRequest::effect(card, Zone::Battlefield, ability.source_id)
                .under_control_of(ability.controller)
                .attached_to(host),
        ];
        // CR 616.1: a replacement effect on one of them may ask a choice; the pipeline
        // finishes the batch once it is answered.
        if matches!(
            zone_pipeline::move_objects_simultaneously(state, requests, events),
            SimultaneousMoveResult::NeedsChoice(_)
        ) {
            return Ok(());
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::AuraSwap,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// The card to put onto the battlefield and what it will enchant, when both halves can be
/// completed. CR 701.12d: both cards must have one owner.
fn exchange(state: &GameState, ability: &ResolvedAbility) -> Option<(ObjectId, AttachTarget)> {
    let card = ability.targets.iter().find_map(|target| match target {
        TargetRef::Object(id) => Some(*id),
        TargetRef::Player(_) => None,
    })?;
    let aura = state.objects.get(&ability.source_id)?;
    let held = state.objects.get(&card)?;
    let host = aura.attached_to?;
    if aura.zone != Zone::Battlefield || held.zone != Zone::Hand || held.owner != aura.owner {
        return None;
    }
    let fits = match host {
        AttachTarget::Object(id) => {
            super::attach::can_attach_to_object_projected(state, card, Some(held), id)
        }
        AttachTarget::Player(player) => super::attach::can_attach_to_player(state, card, player),
    };
    fits.then_some((card, host))
}
