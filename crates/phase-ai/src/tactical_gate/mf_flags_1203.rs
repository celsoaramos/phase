//! Adapt with the source already adapted (MagicFinder "jogada ruim do robô"
//! a026d40a and 991b00fa, 03/12/2026). In the opponent's upkeep and draw step the
//! robot activated Evolution Witness ("{1}{G}: Adapt 2.") three times in a row
//! while it already carried two +1/+1 counters: every activation paid mana for
//! nothing.
//!
//! CR 701.46a: "Adapt N" means "If this permanent has no +1/+1 counters on it,
//! put N +1/+1 counters on it." `RedundancyAvoidancePolicy` already scores this
//! shape -3.0, but a soft delta does not hold the action under search. This gate
//! rejects only when it can PROVE the activation is worthless: every effect of
//! the ability is `Adapt`, the source has a +1/+1 counter, and the cost is mana
//! and/or tapping the source (no sacrifice, discard or other cost the robot might
//! want to pay for its own sake). Anything else keeps the action (fail open).

use engine::types::ability::{AbilityCost, Effect};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `ActivateAbility` whose whole effect is `Adapt` on a source that already has a
/// +1/+1 counter.
pub(super) fn assess_adapt_already_adapted(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    let source = ctx.state.objects.get(source_id)?;
    let ability = source.abilities.get(*ability_index)?;
    let effects = ctx.effects();
    if effects.is_empty() || !effects.iter().all(|e| matches!(e, Effect::Adapt { .. })) {
        return None;
    }
    if !ability.cost.as_ref().is_none_or(is_mana_or_tap) {
        return None;
    }
    let counters = source
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    if counters == 0 {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1203 reject adapt {:?}: already has {counters} +1/+1 counter(s)",
            source.name
        );
    }
    Some(GateDecision::Reject)
}

fn is_mana_or_tap(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Mana { .. } | AbilityCost::Tap => true,
        AbilityCost::Composite { costs } => costs.iter().all(is_mana_or_tap),
        _ => false,
    }
}
