//! Skullclamp shape moved around for nothing (MagicFinder "jogada ruim do robô" 3d54d9de,
//! 27/12/2026). In its own precombat main phase the robot paid {1} again and again to move
//! Skullclamp ("Equipped creature gets +1/-1. Whenever equipped creature dies, draw two
//! cards. Equip {1}") from a Goblin token onto one bigger Goblin after another.
//!
//! What this Equipment pays for is the death of its host. Moving it is worth mana when the
//! toughness penalty kills the new host (CR 704.5f), when the new host is a smaller body to
//! lose or makes more of the extra power (double strike, evasion), or when the new host can
//! attack or block and the current one cannot. A target that offers none of those only
//! repeats what the current host already does.
//! `mf_flags_1223` leaves every Equipment with a penalty or a trigger open, so this case had
//! only the soft penalty of `equipment_priority`, which also reads a bigger printed power as
//! an upgrade.
//!
//! Rejects only on proof and fails open otherwise.

use std::cmp::Reverse;

use engine::ai_support::current_target_selection_targets;
use engine::game::combat::has_summoning_sickness;
use engine::game::game_object::{AttachTarget, GameObject};
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{ContinuousModification, Effect, TargetFilter, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::statics::StaticMode;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// The robot's creature carrying the Equipment, and the power and toughness it adds.
struct Clamped<'a> {
    host: &'a GameObject,
    power: i32,
    toughness: i32,
}

/// `Some` when the candidate only equips, the Equipment is on the robot's own creature,
/// lowers toughness, and its only payoff is that creature dying.
fn clamped<'a>(ctx: &PolicyContext<'a>, equipment: &'a GameObject) -> Option<Clamped<'a>> {
    if equipment.controller != ctx.ai_player
        || equipment.zone != Zone::Battlefield
        || !equipment
            .card_types
            .subtypes
            .iter()
            .any(|subtype| subtype == "Equipment")
        || !equipment
            .abilities
            .iter()
            .all(|ability| matches!(&*ability.effect, Effect::Attach { .. }))
    {
        return None;
    }
    let effects = ctx.effects();
    if effects.is_empty() || !effects.iter().all(|e| matches!(e, Effect::Attach { .. })) {
        return None;
    }
    let mut triggers = equipment.trigger_definitions.iter_unchecked().peekable();
    triggers.peek()?;
    if !triggers.all(|entry| {
        let trigger = &entry.definition;
        trigger.mode == TriggerMode::ChangesZone
            && trigger.origin == Some(Zone::Battlefield)
            && trigger.destination == Some(Zone::Graveyard)
            && trigger.valid_card == Some(TargetFilter::AttachedTo)
    }) {
        return None;
    }
    let (mut power, mut toughness) = (0, 0);
    for definition in equipment.static_definitions.iter_unchecked() {
        if definition.mode != StaticMode::Continuous
            || definition.condition.is_some()
            || definition.per_player_condition.is_some()
        {
            return None;
        }
        for modification in &definition.modifications {
            match modification {
                ContinuousModification::AddPower { value } => power += value,
                ContinuousModification::AddToughness { value } => toughness += value,
                _ => return None,
            }
        }
    }
    let Some(AttachTarget::Object(host_id)) = equipment.attached_to else {
        return None;
    };
    let host = ctx.state.objects.get(&host_id)?;
    (toughness < 0
        && host.zone == Zone::Battlefield
        && host.controller == ctx.ai_player
        && host.card_types.core_types.contains(&CoreType::Creature))
    .then_some(Clamped {
        host,
        power,
        toughness,
    })
}

/// Keywords that do not make the extra power worth more on one creature than on another.
/// Evasion, trample, double strike, lifelink and everything not listed do.
fn indifferent_to_power(keyword: &Keyword) -> bool {
    matches!(
        keyword,
        Keyword::Haste
            | Keyword::FirstStrike
            | Keyword::Vigilance
            | Keyword::Reach
            | Keyword::Defender
            | Keyword::Hexproof
            | Keyword::Shroud
            | Keyword::Indestructible
    )
}

/// How good a host `creature` is while the penalty does not kill it; `body` is its size
/// without the Equipment. In order: it can attack (or block, after combat); it looks at what
/// is attached to it; it has more keywords that use the power; it is a smaller body to lose.
/// One total order, so the Equipment cannot walk back and forth between two creatures.
fn host_rank(
    ctx: &PolicyContext<'_>,
    creature: &GameObject,
    body: i32,
) -> (bool, bool, usize, Reverse<i32>) {
    let after_combat = ctx.state.phase == Phase::PostCombatMain;
    let acts = !creature.tapped && (after_combat || !has_summoning_sickness(creature));
    let looks_at_attachments = creature
        .static_definitions
        .iter_unchecked()
        .any(|definition| definition.condition.is_some())
        || creature
            .trigger_definitions
            .iter_unchecked()
            .any(|entry| entry.definition.mode == TriggerMode::Attached);
    let uses_power = creature
        .keywords
        .iter()
        .filter(|keyword| !indifferent_to_power(keyword))
        .count();
    (acts, looks_at_attachments, uses_power, Reverse(body))
}

/// `target` does nothing with the Equipment that its current host does not do already.
fn gains_nothing(ctx: &PolicyContext<'_>, clamped: &Clamped<'_>, target_id: ObjectId) -> bool {
    let host = clamped.host;
    // CR 301.5c: attaching to the creature it is already attached to does nothing.
    if target_id == host.id {
        return true;
    }
    let Some(target) = ctx.state.objects.get(&target_id) else {
        return false;
    };
    let (Some(host_power), Some(host_toughness), Some(power), Some(toughness)) =
        (host.power, host.toughness, target.power, target.toughness)
    else {
        return false;
    };
    let damage = i32::try_from(target.damage_marked).unwrap_or(i32::MAX);
    // CR 704.5f + CR 704.5g: the penalty would kill it, which is the payoff.
    let survives = toughness
        .saturating_add(clamped.toughness)
        .saturating_sub(damage)
        > 0;
    let host_body = (host_power - clamped.power) + (host_toughness - clamped.toughness);
    target.controller == ctx.ai_player
        && survives
        && host_rank(ctx, target, power + toughness) <= host_rank(ctx, host, host_body)
}

/// `ActivateAbility` of the Equip when no legal target gains anything.
pub(super) fn assess_futile_reequip(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let clamped = clamped(ctx, ctx.state.objects.get(source_id)?)?;
    let mut any_target = false;
    for effect in ctx.effects() {
        let Effect::Attach { target, .. } = effect else {
            return None;
        };
        for target in find_legal_targets(ctx.state, target, ctx.ai_player, *source_id) {
            match target {
                TargetRef::Object(id) if gains_nothing(ctx, &clamped, id) => any_target = true,
                _ => return None,
            }
        }
    }
    any_target.then_some(GateDecision::Reject)
}

/// The host choice of the same Equip, while another legal target does gain.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(target_id) = target else {
        return false;
    };
    let Some(clamped) = ctx.source_object().and_then(|e| clamped(ctx, e)) else {
        return false;
    };
    gains_nothing(ctx, &clamped, *target_id)
        && current_target_selection_targets(ctx.state).is_some_and(|legal| {
            legal.iter().any(|other| {
                matches!(other, TargetRef::Object(id) if !gains_nothing(ctx, &clamped, *id))
            })
        })
}
