//! A creature spell that dies as it enters (MagicFinder "jogada ruim do robô",
//! 29/11/2026).
//!
//! - 046ddbaf: on turn 1, with a single Forest, the robot cast Wildwood Scourge
//!   ({X}{G}, 0/0, "This creature enters with X +1/+1 counters on it."). The only
//!   affordable X was 0 (CR 601.2b/f), so it entered as a 0/0 and was put into
//!   the graveyard by CR 704.5f — the card was spent for nothing.
//!
//! `XCastGatePolicy` deliberately abstains on this shape (its residual walk does
//! not price the enters-with-counters replacement). This gate proves the narrow
//! case and fails open on anything that could keep the creature alive or give
//! value on the way in or out.

use engine::game::max_x_value;
use engine::types::ability::{Effect, QuantityExpr, QuantityRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::replacements::ReplacementEvent;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `CastSpell` of an {X} creature whose printed toughness is 0 or less and whose
/// only way to grow is "enters with X +1/+1 counters", while X = 0 is the only
/// affordable value.
pub(super) fn assess_zero_toughness_x_creature(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    if !ctx.at_root() {
        return None;
    }
    let state = ctx.state;
    let object = state.objects.get(object_id)?;
    if !object.card_types.core_types.contains(&CoreType::Creature) {
        return None;
    }
    let ManaCost::Cost { shards, .. } = &object.mana_cost else {
        return None;
    };
    if !shards.iter().any(|s| matches!(s, ManaCostShard::X)) {
        return None;
    }
    // CR 704.5f: only a creature that enters at toughness 0 or less dies to SBA.
    if object.toughness.is_none_or(|t| t > 0) || object.modal.is_some() {
        return None;
    }
    // Anything that could raise the toughness or give value on the way in or out
    // (statics, keywords, enters/dies triggers, other replacements) fails open.
    if !object.keywords.is_empty()
        || object.static_definitions.iter_unchecked().next().is_some()
        || object.trigger_definitions.iter_unchecked().any(|entry| {
            matches!(
                entry.definition().valid_card,
                Some(engine::types::ability::TargetFilter::SelfRef)
            )
        })
    {
        return None;
    }
    let mut replacements = object.replacement_definitions.iter_unchecked().peekable();
    replacements.peek()?;
    for replacement in replacements {
        if replacement.event != ReplacementEvent::Moved
            || replacement.destination_zone != Some(Zone::Battlefield)
            || !matches!(
                replacement.valid_card,
                Some(engine::types::ability::TargetFilter::SelfRef)
            )
        {
            return None;
        }
        let execute = replacement.execute.as_deref()?;
        if execute.sub_ability.is_some() {
            return None;
        }
        let Effect::PutCounter {
            counter_type: CounterType::Plus1Plus1,
            count,
            ..
        } = execute.effect.as_ref()
        else {
            return None;
        };
        // The printed "enters with X counters" reads the X paid on cast.
        let reads_x = count.contains_x()
            || matches!(
                count,
                QuantityExpr::Ref {
                    qty: QuantityRef::CostXPaid
                }
            );
        if !reads_x {
            return None;
        }
    }
    // Anthems and "enters with an additional counter" live on other permanents:
    // any static or replacement on the battlefield fails open.
    let board_may_help = state.battlefield.iter().any(|id| {
        state.objects.get(id).is_some_and(|o| {
            o.static_definitions.iter_unchecked().next().is_some()
                || o.replacement_definitions.iter_unchecked().next().is_some()
        })
    });
    if board_may_help {
        return None;
    }
    if super::mf_flags_1124::controls_cast_trigger(state, ctx.ai_player) {
        return None;
    }
    if max_x_value(state, ctx.ai_player, &object.mana_cost, Some(*object_id)) != 0 {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1129 reject {:?}: X = 0 is the only value, enters as 0/0",
            object.name
        );
    }
    Some(GateDecision::Reject)
}
