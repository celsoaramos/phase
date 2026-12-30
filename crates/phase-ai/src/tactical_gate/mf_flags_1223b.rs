//! Evoke with nothing to hit (MagicFinder "jogada ruim do robô" b8bac02f,
//! 23/12/2026). On turn 1, in the opponent's upkeep, with no permanent in play, the
//! robot cast Solitude for its evoke cost ("Exile a white card from your hand"):
//! two cards for nothing, because the evoked creature is sacrificed on entering
//! (CR 702.74a) and its trigger had no creature to exile.
//!
//! The AI already prefers the normal cost when both can be paid. When evoke is the
//! only payable cost there is no such choice, so the cast itself is the decision.
//! Rejects only when the engine proves that every immediate effect lacks a target
//! worth hitting; an unrecognized effect keeps the action (fail open).

use engine::ai_support::{evoke_only_cast_outcome, EvokeImmediateOutcome};
use engine::types::actions::GameAction;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `CastSpell` payable only by evoke whose enters effects have no useful target.
pub(super) fn assess_evoke_without_a_target(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    (evoke_only_cast_outcome(ctx.state, ctx.ai_player, *object_id)?
        == EvokeImmediateOutcome::NoBeneficialTarget)
        .then_some(GateDecision::Reject)
}
