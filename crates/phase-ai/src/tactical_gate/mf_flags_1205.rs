//! Equip that moves a keyword-only Equipment to a creature that gains nothing
//! (MagicFinder "jogada ruim do robô" ab5bbb83, 04/12/2026). In its own
//! precombat main phase on turn 22 the robot activated Lightning Greaves
//! ("Equipped creature has haste and shroud. Equip {0}") already attached to a
//! 3/3 Frog Lizard token and moved it onto a vanilla 3/3 Ape token that had been
//! on the battlefield for two turns: haste meant nothing to the Ape, and the
//! Frog Lizard lost shroud for nothing.
//!
//! Proof: when every static of the Equipment only grants keywords (no P/T
//! change, no trigger of its own), the grant is identical on any host, so what
//! a move is worth depends only on the two creatures. `host_rank` puts them in
//! one order that ignores the grant itself; the Equipment only moves up it.
//!
//! 31/12/2026 (flag bcf9b278, report caabb95c): the first version only compared
//! creatures without abilities and kept every other move open. With Equip {0}
//! and two creatures with abilities the robot moved Lightning Greaves back and
//! forth without end, and the player had to leave the game. An Equipment with a
//! P/T bonus or a trigger, or one not on the robot's own creature, stays open.

use engine::ai_support::current_target_selection_targets;
use engine::game::game_object::{AttachTarget, GameObject};
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{AbilityCost, ContinuousModification, Effect, TargetRef};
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

/// How much a creature gets out of a keyword-only Equipment. In order: the granted keywords
/// it can still use and does not have by itself; it is a commander; it has an ability worth
/// protecting; its size. Nothing here reads what the Equipment itself grants, so the order
/// is the same whoever carries it, and moving only upwards can never walk in a circle.
fn host_rank(
    ctx: &PolicyContext<'_>,
    equipment: &GameObject,
    creature: &GameObject,
) -> (usize, bool, bool, i32) {
    let granted: Vec<&Keyword> = equipment
        .static_definitions
        .iter_unchecked()
        .flat_map(|definition| &definition.modifications)
        .filter_map(|modification| match modification {
            ContinuousModification::AddKeyword { keyword } => Some(keyword),
            _ => None,
        })
        .collect();
    let useful = granted
        .iter()
        .filter(|keyword| {
            !creature.base_keywords.contains(keyword)
                && (!matches!(keyword, Keyword::Haste) || uses_haste(ctx, creature))
        })
        .count();
    let has_ability = !creature.abilities.is_empty()
        || creature
            .trigger_definitions
            .iter_unchecked()
            .next()
            .is_some()
        || creature
            .static_definitions
            .iter_unchecked()
            .next()
            .is_some()
        || creature
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_some()
        || creature
            .keywords
            .iter()
            .any(|keyword| !granted.contains(&keyword));
    let size = creature.power.unwrap_or(0) + creature.toughness.unwrap_or(0);
    (useful, creature.is_commander, has_ability, size)
}

/// CR 302.6 + CR 702.10b: haste only matters to an untapped creature that came under
/// control this turn, while it can still attack this turn or has an ability with {T}.
/// Reads the raw flag: the Equipment's own haste must not make its host look settled.
fn uses_haste(ctx: &PolicyContext<'_>, creature: &GameObject) -> bool {
    if !creature.summoning_sick || creature.tapped {
        return false;
    }
    let attack_ahead = ctx.state.active_player == ctx.ai_player
        && matches!(
            ctx.state.phase,
            Phase::Upkeep | Phase::Draw | Phase::PreCombatMain | Phase::BeginCombat
        )
        && creature.power.unwrap_or(0) > 0
        && !creature.keywords.contains(&Keyword::Defender);
    attack_ahead
        || creature
            .abilities
            .iter()
            .any(|ability| ability.cost.as_ref().is_some_and(taps_itself))
}

fn taps_itself(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Tap => true,
        AbilityCost::Composite { costs } => costs.iter().any(taps_itself),
        _ => false,
    }
}

/// A creature that is paid for being equipped or targeted. Worth a move that the order above
/// does not see, but not one move after another in the same turn.
fn wants_to_be_equipped(ctx: &PolicyContext<'_>, equipment: &GameObject, id: ObjectId) -> bool {
    let pays = ctx.state.objects.get(&id).is_some_and(|creature| {
        creature.trigger_definitions.iter_unchecked().any(|entry| {
            matches!(
                entry.definition.mode,
                TriggerMode::Attached
                    | TriggerMode::BecomesTarget
                    | TriggerMode::BecomesTargetOnce
            )
        })
    });
    pays && !ctx
        .state
        .abilities_activated_this_turn_by_player
        .get(&ctx.ai_player)
        .is_some_and(|records| records.iter().any(|record| record.source == equipment.id))
}

/// `target` gains nothing over `host` from a keyword-only Equipment.
fn dominated_by_host(
    ctx: &PolicyContext<'_>,
    equipment: &GameObject,
    host: &GameObject,
    target_id: ObjectId,
) -> bool {
    // CR 301.5c: attaching to the creature it is already attached to does nothing.
    if target_id == host.id {
        return true;
    }
    let Some(target) = ctx.state.objects.get(&target_id) else {
        return false;
    };
    target.zone == Zone::Battlefield
        && target.controller == ctx.ai_player
        && target.card_types.core_types.contains(&CoreType::Creature)
        && !wants_to_be_equipped(ctx, equipment, target_id)
        && host_rank(ctx, equipment, target) <= host_rank(ctx, equipment, host)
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
    if !dominated_by_host(ctx, equipment, host, *target_id) {
        return false;
    }
    // Only reject when the selection can still be answered: another legal
    // target the gate keeps, or none listed (fail open).
    let Some(legal) = current_target_selection_targets(ctx.state) else {
        return false;
    };
    let other = legal.iter().any(|other| match other {
        TargetRef::Object(id) => *id != *target_id && !dominated_by_host(ctx, equipment, host, *id),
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
                TargetRef::Object(id) if dominated_by_host(ctx, equipment, host, *id) => {}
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
