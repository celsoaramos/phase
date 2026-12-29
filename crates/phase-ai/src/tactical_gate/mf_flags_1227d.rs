//! Creature that deals the damage of a one-sided fight (MagicFinder "jogada ruim do robô"
//! bbde4f0d, 27/12/2026). "Target creature you control deals damage equal to its power to
//! target creature an opponent controls": the robot named Oracle of Mul Daya (2/2) with
//! Evercoat Ursine (6/5) also legal, so the spell could only kill a 2/2 token while Archon
//! of Cruelty (6/6) was on the other side.
//!
//! The source is declared first (CR 601.2c) and takes no damage back, so a source whose best
//! kill is worth less than the best kill of another legal source is never the better choice.
//! `removal_lethality` reads the kill only once the source is bound, one choice too late.
//!
//! Rejects only on proof and fails open otherwise.

use engine::game::keywords::object_has_effective_keyword_kind;
use engine::types::ability::{
    DamageSource, Effect, ObjectScope, QuantityExpr, QuantityRef, TargetRef,
};
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::KeywordKind;

use crate::damage_reflection::{
    has_damage_reflection_to_controller, has_damage_reflection_to_player,
};
use crate::eval::evaluate_creature;
use crate::policies::context::PolicyContext;
use crate::policies::removal_lethality::{outcome_is_lethal, DamageOutcome};

/// The spell only names a source and has it deal damage equal to its power.
fn is_plain_bite(ctx: &PolicyContext<'_>) -> bool {
    let mut bites = 0;
    for effect in ctx.effects() {
        match effect {
            Effect::TargetOnly { .. } => {}
            Effect::DealDamage {
                amount:
                    QuantityExpr::Ref {
                        qty:
                            QuantityRef::Power {
                                scope: ObjectScope::Target,
                                ..
                            },
                    },
                damage_source: Some(DamageSource::Target),
                ..
            } => bites += 1,
            _ => return false,
        }
    }
    bites == 1
}

/// The legal sources and recipients while the source is being chosen.
fn source_choice<'a>(ctx: &'a PolicyContext<'_>) -> Option<(&'a [TargetRef], &'a [TargetRef])> {
    let (WaitingFor::TargetSelection {
        target_slots,
        selection,
        ..
    }
    | WaitingFor::TriggerTargetSelection {
        target_slots,
        selection,
        ..
    }) = &ctx.decision.waiting_for
    else {
        return None;
    };
    let [_, recipients] = target_slots.as_slice() else {
        return None;
    };
    (selection.current_slot == 0).then_some((
        selection.current_legal_targets.as_slice(),
        recipients.legal_targets.as_slice(),
    ))
}

/// Value of the best opposing creature `source` kills, 0 when it kills none. `None` when a
/// recipient's answer to the damage is not modelled here.
fn best_kill(ctx: &PolicyContext<'_>, source: ObjectId, recipients: &[TargetRef]) -> Option<f64> {
    let source_object = ctx.state.objects.get(&source)?;
    let power = u32::try_from(source_object.power?.max(0)).ok()?;
    let mut best = 0.0_f64;
    for recipient in recipients {
        let TargetRef::Object(id) = recipient else {
            return None;
        };
        let target = ctx.state.objects.get(id)?;
        // CR 702.16e: protection prevents damage from some sources and not from others.
        if target.controller == ctx.ai_player
            || !target.card_types.core_types.contains(&CoreType::Creature)
            || object_has_effective_keyword_kind(ctx.state, *id, KeywordKind::Protection)
            || has_damage_reflection_to_player(target)
            || has_damage_reflection_to_controller(target)
        {
            return None;
        }
        let mut outcome = DamageOutcome::default();
        outcome.add_dealt(ctx.state, source, power, true);
        if outcome_is_lethal(target, &outcome) {
            best = best.max(evaluate_creature(ctx.state, *id));
        }
    }
    Some(best)
}

/// `target` as the source, while another legal source kills something worth more.
pub(super) fn reject_source(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(source) = target else {
        return false;
    };
    let Some((sources, recipients)) = source_choice(ctx) else {
        return false;
    };
    if !is_plain_bite(ctx) {
        return false;
    }
    let mut own = None;
    let mut best = 0.0_f64;
    for candidate in sources {
        let TargetRef::Object(id) = candidate else {
            return false;
        };
        if ctx
            .state
            .objects
            .get(id)
            .is_none_or(|object| object.controller != ctx.ai_player)
        {
            return false;
        }
        let Some(kill) = best_kill(ctx, *id, recipients) else {
            return false;
        };
        if id == source {
            own = Some(kill);
        }
        best = best.max(kill);
    }
    own.is_some_and(|own| own < best)
}
