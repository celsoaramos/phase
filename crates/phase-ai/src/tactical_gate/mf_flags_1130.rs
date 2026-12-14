//! Mass untap with nothing of the robot's to untap (MagicFinder "jogada ruim do
//! robô" 508dfe7c, 30/11/2026). In the opponent's upkeep, with only two untapped
//! lands on its side, the robot cast Dramatic Reversal ("Untap all nonland
//! permanents you control.") — no nonland permanent at all, so the card did
//! nothing.
//!
//! CR 701.26b: untapping an untapped permanent does nothing. This gate rejects an
//! instant or sorcery only when it can PROVE the spell is worthless to the robot:
//! every effect untaps, no tapped permanent the robot controls matches any of the
//! untap filters, the spell is not modal, and the robot controls no cast trigger
//! (prowess, "whenever you cast"). The single-target activated form is
//! `mf_flags_1125`. Anything else keeps the action (fail open).

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::types::ability::{Effect, TapStateChange, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `CastSpell` of an instant/sorcery whose whole effect untaps permanents the
/// robot does not have tapped.
pub(super) fn assess_futile_untap_spell(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    let object = state.objects.get(object_id)?;
    let types = &object.card_types.core_types;
    if !(types.contains(&CoreType::Instant) || types.contains(&CoreType::Sorcery))
        || types
            .iter()
            .any(|t| !matches!(t, CoreType::Instant | CoreType::Sorcery))
        || object.modal.is_some()
    {
        return None;
    }
    let effects = ctx.effects();
    if effects.is_empty() {
        return None;
    }
    let mut filters: Vec<&TargetFilter> = Vec::new();
    for effect in effects {
        let Effect::SetTapState {
            target,
            state: TapStateChange::Untap,
            ..
        } = effect
        else {
            return None;
        };
        filters.push(target);
    }
    if super::mf_flags_1124::controls_cast_trigger(state, ctx.ai_player) {
        return None;
    }
    let filter_ctx = FilterContext::from_source(state, object.id);
    let own_tapped = state.objects.values().any(|o| {
        o.zone == Zone::Battlefield
            && o.controller == ctx.ai_player
            && o.tapped
            && filters
                .iter()
                .any(|f| matches_target_filter(state, o.id, f, &filter_ctx))
    });
    if own_tapped {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1130 reject futile untap spell {:?}: no tapped permanent of the robot",
            object.name
        );
    }
    Some(GateDecision::Reject)
}
