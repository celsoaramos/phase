//! Equip that moves a keyword-only Equipment to a creature that gains nothing
//! (MagicFinder "jogada ruim do robô" ab5bbb83, 04/12/2026). In its own
//! precombat main phase on turn 22 the robot activated Lightning Greaves
//! ("Equipped creature has haste and shroud. Equip {0}") already attached to a
//! 3/3 Frog Lizard token and moved it onto a vanilla 3/3 Ape token that had been
//! on the battlefield for two turns: haste meant nothing to the Ape, and the
//! Frog Lizard lost shroud for nothing.
//!
//! Proof: when every static of the Equipment only grants keywords (no P/T
//! change, no trigger of its own), the grant is identical on any host. A target
//! creature that is not summoning sick (haste gains nothing, CR 302.6), has no
//! ability, keyword, power or toughness the current host lacks, is dominated by
//! the current host: moving the Equipment there cannot improve the board, and
//! takes the grant away from a creature at least as good. Everything else fails
//! open (an Equipment with a P/T bonus or a trigger, a target with any ability,
//! a summoning-sick target, an Equipment that is not attached to the robot's
//! own creature).

use engine::ai_support::current_target_selection_targets;
use engine::game::combat::has_summoning_sickness;
use engine::game::game_object::{AttachTarget, GameObject};
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{ContinuousModification, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::identifiers::ObjectId;
use engine::types::statics::StaticMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

fn trace(message: impl FnOnce() -> String) {
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!("{}", message());
    }
}

/// The robot's keyword-only Equipment and the creature of the robot's it is
/// attached to, when the candidate's whole effect is `Attach`.
fn keyword_equipment_host<'a>(
    ctx: &PolicyContext<'a>,
    equipment: &'a GameObject,
) -> Option<&'a GameObject> {
    if equipment.controller != ctx.ai_player
        || equipment.zone != Zone::Battlefield
        || !equipment
            .card_types
            .subtypes
            .iter()
            .any(|subtype| subtype == "Equipment")
    {
        return None;
    }
    let effects = ctx.effects();
    if effects.is_empty() || !effects.iter().all(|e| matches!(e, Effect::Attach { .. })) {
        return None;
    }
    if equipment
        .trigger_definitions
        .iter_unchecked()
        .next()
        .is_some()
    {
        return None;
    }
    let mut statics = equipment.static_definitions.iter_unchecked().peekable();
    statics.peek()?;
    let keyword_only = statics.all(|definition| {
        definition.mode == StaticMode::Continuous
            && definition.condition.is_none()
            && definition.per_player_condition.is_none()
            && !definition.modifications.is_empty()
            && definition
                .modifications
                .iter()
                .all(|m| matches!(m, ContinuousModification::AddKeyword { .. }))
    });
    if !keyword_only {
        return None;
    }
    let Some(AttachTarget::Object(host_id)) = equipment.attached_to else {
        return None;
    };
    let host = ctx.state.objects.get(&host_id)?;
    (host.zone == Zone::Battlefield
        && host.controller == ctx.ai_player
        && host.card_types.core_types.contains(&CoreType::Creature))
    .then_some(host)
}

/// `target` gains nothing over `host` from a keyword-only Equipment.
fn dominated_by_host(ctx: &PolicyContext<'_>, host: &GameObject, target_id: ObjectId) -> bool {
    if target_id == host.id {
        return true;
    }
    let Some(target) = ctx.state.objects.get(&target_id) else {
        return false;
    };
    if target.zone != Zone::Battlefield
        || target.controller != ctx.ai_player
        || !target.card_types.core_types.contains(&CoreType::Creature)
        || has_summoning_sickness(target)
        || !target.abilities.is_empty()
        || target.trigger_definitions.iter_unchecked().next().is_some()
        || target.static_definitions.iter_unchecked().next().is_some()
        || !target.keywords.iter().all(|k| host.keywords.contains(k))
    {
        return false;
    }
    match (target.power, target.toughness, host.power, host.toughness) {
        (Some(tp), Some(tt), Some(hp), Some(ht)) => tp <= hp && tt <= ht,
        _ => false,
    }
}

/// `ChooseTarget`/`SelectTargets` of an Equip: the chosen creature is dominated
/// by the Equipment's current host.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(target_id) = target else {
        return false;
    };
    let Some(equipment) = ctx.source_object() else {
        return false;
    };
    let Some(host) = keyword_equipment_host(ctx, equipment) else {
        return false;
    };
    if !dominated_by_host(ctx, host, *target_id) {
        return false;
    }
    // Only reject when the selection can still be answered: another legal
    // target the gate keeps, or none listed (fail open).
    let Some(legal) = current_target_selection_targets(ctx.state) else {
        return false;
    };
    let other = legal.iter().any(|other| match other {
        TargetRef::Object(id) => *id != *target_id && !dominated_by_host(ctx, host, *id),
        TargetRef::Player(_) => false,
    });
    if other {
        trace(|| {
            format!(
                "mf_flags_1205 reject equip target {:?}: dominated by host {:?}",
                ctx.state.objects[target_id].name, host.name
            )
        });
    }
    other
}

/// `ActivateAbility` of an Equip whose every legal target is the current host or
/// a creature it dominates.
pub(super) fn assess_futile_reequip(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let equipment = ctx.state.objects.get(source_id)?;
    let host = keyword_equipment_host(ctx, equipment)?;
    let effects = ctx.effects();
    let mut any_target = false;
    for effect in effects {
        let Effect::Attach { target, .. } = effect else {
            return None;
        };
        let legal = find_legal_targets(ctx.state, target, ctx.ai_player, *source_id);
        for target in &legal {
            any_target = true;
            match target {
                TargetRef::Object(id) if dominated_by_host(ctx, host, *id) => {}
                _ => return None,
            }
        }
    }
    if !any_target {
        return None;
    }
    trace(|| {
        format!(
            "mf_flags_1205 reject equip {:?}: every target dominated by host {:?}",
            equipment.name, host.name
        )
    });
    Some(GateDecision::Reject)
}
