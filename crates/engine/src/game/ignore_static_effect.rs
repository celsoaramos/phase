//! CR 116.2d: the "pay a cost to ignore a static ability's effect" special action.
//!
//! > 116.2d Some effects from static abilities allow a player to take an action
//! > to ignore the effect from that ability for a duration. Doing so is a
//! > special action. A player can take such an action any time they have
//! > priority.
//!
//! The shipped class with a mana cost is Leonin Arbiter ("Any player may pay
//! {2} for that player to ignore this effect until end of turn"). The
//! permission rides on the [`StaticDefinition`] that carries the effect
//! (`ignore_permission`), so nothing here knows which static mode it gates.
//! Paying records a [`StaticEffectIgnore`] pinned to the source's incarnation;
//! the static's enforcement sites skip a player holding one, and cleanup clears
//! them (CR 514.2).
//!
//! Mirrors `game::end_continuous_effect` (CR 116.2c): no phase gate, no
//! empty-stack gate and no active-player gate, because CR 116.2d grants the
//! action any time the player has priority. CR 116.1: special actions don't use
//! the stack, so nothing can respond to the payment.

use crate::types::ability::StaticDefinition;
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, ManaAbilityResume, StaticEffectIgnore, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::mana::{ManaCost, SpecialAction};
use crate::types::player::PlayerId;

use super::casting::{self, SpecialActionManaPayment};
use super::engine::{EngineError, PriorityAnnouncementFacadeAccess, PriorityPrincipal};

/// Engine-authored presentation payload for one legal CR 116.2d action.
///
/// The frontend displays these fields verbatim and echoes the enclosing
/// `GameAction` back. Dispatch revalidates `source` against live state and
/// never trusts the echoed name or cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoreStaticEffectCandidate {
    pub source: ObjectId,
    pub source_name: String,
    pub cost: ManaCost,
}

/// An engine-authored pay-to-ignore announcement for the Priority preflight.
pub(in crate::game) struct PriorityIgnoreStaticEffectAnnouncement {
    source: ObjectId,
    source_name: String,
    cost: ManaCost,
}

impl PriorityIgnoreStaticEffectAnnouncement {
    fn from_candidate(candidate: IgnoreStaticEffectCandidate) -> Self {
        Self {
            source: candidate.source,
            source_name: candidate.source_name,
            cost: candidate.cost,
        }
    }

    pub(in crate::game) fn source(&self, _access: &PriorityAnnouncementFacadeAccess) -> ObjectId {
        self.source
    }

    pub(in crate::game) fn source_name(&self, _access: &PriorityAnnouncementFacadeAccess) -> &str {
        &self.source_name
    }

    pub(in crate::game) fn cost(&self, _access: &PriorityAnnouncementFacadeAccess) -> &ManaCost {
        &self.cost
    }
}

/// CR 116.2d: whether `player` currently ignores `def`'s effect from `source`.
///
/// SINGLE AUTHORITY for the static enforcement sites: a static that carries no
/// ignore permission is never ignored, and a record from an earlier
/// incarnation of the source names a different object (CR 400.7).
pub(crate) fn player_ignores_static_effect(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
    def: &StaticDefinition,
) -> bool {
    if def.ignore_permission.is_none() {
        return false;
    }
    let Some(incarnation) = state.objects.get(&source).map(|obj| obj.incarnation) else {
        return false;
    };
    state
        .static_effect_ignores
        .iter()
        .flat_map(|records| records.iter())
        .any(|record| {
            record.player == player && record.source == source && record.incarnation == incarnation
        })
}

/// CR 116.2d: every functioning static with an ignore permission that `player`
/// does not already ignore, one entry per source object.
///
/// "Any player may pay": the permission is offered to every player, not only to
/// the source's controller. A player already ignoring the effect is not offered
/// a second payment, which would change nothing.
fn permissions_for(state: &GameState, player: PlayerId) -> Vec<IgnoreStaticEffectCandidate> {
    let mut candidates: Vec<IgnoreStaticEffectCandidate> = Vec::new();
    for (obj, def) in super::functioning_abilities::battlefield_active_statics(state) {
        let Some(permission) = def.ignore_permission.as_ref() else {
            continue;
        };
        if player_ignores_static_effect(state, player, obj.id, def)
            || candidates
                .iter()
                .any(|candidate| candidate.source == obj.id)
        {
            continue;
        }
        candidates.push(IgnoreStaticEffectCandidate {
            source: obj.id,
            source_name: obj.name.clone(),
            cost: permission.cost.clone(),
        });
    }
    candidates
}

/// CR 116.2d: the non-payment preconditions for ignoring `source`'s effect.
/// Kept separate from payment so a forged direct action fails before
/// auto-tapping any mana source.
fn validate_ignore_static_effect(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
) -> Result<IgnoreStaticEffectCandidate, EngineError> {
    permissions_for(state, player)
        .into_iter()
        .find(|candidate| candidate.source == source)
        .ok_or_else(|| {
            EngineError::InvalidAction(
                "No functioning static ability there lets you pay to ignore its effect".to_string(),
            )
        })
}

/// CR 116.2d: the effects `player` may pay to ignore right now, including
/// affordability after automatic mana-source activation.
///
/// SINGLE AUTHORITY for the legal-action offering (`ai_support::candidates`).
pub fn ignore_static_effect_candidates(
    state: &GameState,
    player: PlayerId,
) -> Vec<IgnoreStaticEffectCandidate> {
    permissions_for(state, player)
        .into_iter()
        .filter(|candidate| {
            casting::can_pay_special_action_mana_cost_after_auto_tap(
                state,
                player,
                None,
                &candidate.cost,
                SpecialAction::IgnoreStaticEffect,
                // Live payment carries `ManaAbilityResume::IgnoreStaticEffect`.
                casting::PausedManaPayment::Resumable,
            )
        })
        .collect()
}

/// Enumerates the CR 116.2d offers for the current Priority holder as opaque
/// reducer primers.
pub(in crate::game) fn priority_ignore_static_effect_announcements(
    state: &GameState,
    principal: &PriorityPrincipal,
) -> Vec<PriorityIgnoreStaticEffectAnnouncement> {
    ignore_static_effect_candidates(state, principal.semantic_holder())
        .into_iter()
        .map(PriorityIgnoreStaticEffectAnnouncement::from_candidate)
        .collect()
}

/// CR 116.2d + CR 118.1: pay the permission's printed cost.
///
/// `PaymentContext::SpecialAction(IgnoreStaticEffect)` makes mana restricted to
/// casting spells or activating abilities ineligible here: this payment is
/// neither (CR 116.1).
fn pay_ignore_static_effect_cost(
    state: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    incarnation: u64,
    cost: &ManaCost,
    events: &mut Vec<GameEvent>,
) -> Result<SpecialActionManaPayment, EngineError> {
    let resume = ManaAbilityResume::IgnoreStaticEffect {
        player,
        source,
        incarnation,
        cost: cost.clone(),
    };
    casting::pay_special_action_mana_cost_with_resume(
        state,
        player,
        None,
        cost,
        SpecialAction::IgnoreStaticEffect,
        Some(&resume),
        events,
    )
}

/// CR 116.2d: commit the ignore only after full payment succeeds. `incarnation`
/// was latched at initiation, so a source that changed zones while a payment
/// prompt was pending is a new object and is not ignored (CR 400.7).
///
/// Also clears the player's undoable mana-tap record for this non-mana action
/// (mirroring `end_continuous_effect::finish_paid_end_continuous_effect`).
pub(crate) fn finish_paid_ignore_static_effect(
    state: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    incarnation: u64,
    _events: &mut Vec<GameEvent>,
) -> WaitingFor {
    let record = StaticEffectIgnore {
        player,
        source,
        incarnation,
    };
    let records = state
        .static_effect_ignores
        .get_or_insert_with(Default::default);
    if !records.contains(&record) {
        records.push(record);
    }
    state.lands_tapped_for_mana.remove(&player);
    WaitingFor::Priority { player }
}

/// CR 116.2d: initiate the pay-to-ignore special action. Preflight occurs
/// before automatic mana activation, so an unaffordable or forged action cannot
/// mutate mana, waiting state, the ignore records, or undo tracking.
pub fn handle_ignore_static_effect(
    state: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    events: &mut Vec<GameEvent>,
) -> Result<WaitingFor, EngineError> {
    let candidate = validate_ignore_static_effect(state, player, source)?;
    if !casting::can_pay_special_action_mana_cost_after_auto_tap(
        state,
        player,
        None,
        &candidate.cost,
        SpecialAction::IgnoreStaticEffect,
        // Live payment carries `ManaAbilityResume::IgnoreStaticEffect`.
        casting::PausedManaPayment::Resumable,
    ) {
        return Err(EngineError::ActionNotAllowed(
            "Cannot pay the cost to ignore that effect".to_string(),
        ));
    }
    let incarnation = state
        .objects
        .get(&source)
        .map(|obj| obj.incarnation)
        .ok_or_else(|| EngineError::InvalidAction("Source not found".to_string()))?;
    match pay_ignore_static_effect_cost(
        state,
        player,
        source,
        incarnation,
        &candidate.cost,
        events,
    )? {
        SpecialActionManaPayment::Paid => Ok(finish_paid_ignore_static_effect(
            state,
            player,
            source,
            incarnation,
            events,
        )),
        SpecialActionManaPayment::Paused => Ok(state.waiting_for.clone()),
    }
}

/// CR 116.2d + CR 605.3b + CR 616.1: resume a pay-to-ignore payment after a
/// mana-source cost replacement choice. `cost` was latched at initiation and
/// is not re-derived from a board that may have changed meanwhile.
pub(crate) fn resume_ignore_static_effect_payment(
    state: &mut GameState,
    player: PlayerId,
    source: ObjectId,
    incarnation: u64,
    cost: ManaCost,
    events: &mut Vec<GameEvent>,
) -> Result<WaitingFor, EngineError> {
    match pay_ignore_static_effect_cost(state, player, source, incarnation, &cost, events)? {
        SpecialActionManaPayment::Paid => Ok(finish_paid_ignore_static_effect(
            state,
            player,
            source,
            incarnation,
            events,
        )),
        SpecialActionManaPayment::Paused => Ok(state.waiting_for.clone()),
    }
}
