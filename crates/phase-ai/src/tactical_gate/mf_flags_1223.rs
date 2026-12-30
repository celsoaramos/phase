//! Two activations/choices that throw value away (MagicFinder "jogada ruim do robô",
//! handled 23/12/2026).
//!
//! - flag 3ae630d7: Wizard's Staff ("Equip Wizard {1}. Equip {3}") attached to Vivi
//!   Ornitier, the robot's only Wizard, and activated again and again. "Equip Wizard"
//!   could only name Vivi, so every activation paid {1} for nothing; "Equip {3}" could
//!   only move it onto a 4/4 while Vivi was a 6/9.
//!   `equipment_priority` compares PRINTED power, and Vivi is printed 0/3.
//! - flag 806d90ce: Serra's Emissary ("You and creatures you control have protection
//!   from the chosen card type") entered naming Artifact against a board whose only
//!   threat was a creature. Every answer scored the same.
//!
//! Both reject only on proof and keep the action otherwise (fail open).

use engine::game::combat::has_summoning_sickness;
use engine::game::game_object::{AttachTarget, GameObject};
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{ChoiceType, ContinuousModification, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::keywords::{Keyword, ProtectionTarget};
use engine::types::statics::StaticMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `ActivateAbility` of an Equip whose every legal target is the current host, or a
/// creature that carries the Equipment no better than the host does.
pub(super) fn assess_equip_without_a_better_host(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let equipment = ctx.state.objects.get(source_id)?;
    if equipment.controller != ctx.ai_player
        || !equipment
            .card_types
            .subtypes
            .iter()
            .any(|subtype| subtype == "Equipment")
    {
        return None;
    }
    let Some(AttachTarget::Object(host_id)) = equipment.attached_to else {
        return None;
    };
    let host = ctx.state.objects.get(&host_id)?;
    // On an opponent's creature the Equipment is worth taking back.
    if host.zone != Zone::Battlefield || host.controller != ctx.ai_player {
        return None;
    }
    let effects = ctx.effects();
    if effects.is_empty() {
        return None;
    }
    let bonus = plain_power_bonus(equipment);
    let mut any_target = false;
    for effect in effects {
        let Effect::Attach { target, .. } = effect else {
            return None;
        };
        for target in find_legal_targets(ctx.state, target, ctx.ai_player, *source_id) {
            let TargetRef::Object(id) = target else {
                return None;
            };
            any_target = true;
            // CR 301.5c: attaching to the creature it is already attached to does nothing.
            if id == host_id {
                continue;
            }
            let other = ctx.state.objects.get(&id)?;
            if !bonus.is_some_and(|bonus| host_carries_as_well(host, other, bonus)) {
                return None;
            }
        }
    }
    any_target.then_some(GateDecision::Reject)
}

/// The power and toughness the Equipment itself adds, or `None` when moving it may pay
/// off for a reason the bodies do not show: a trigger or a non-mana ability besides
/// Equip, a P/T penalty (Skullclamp), a condition or a bonus this does not read.
fn plain_power_bonus(equipment: &GameObject) -> Option<(i32, i32)> {
    if equipment
        .trigger_definitions
        .iter_unchecked()
        .next()
        .is_some()
        || !equipment
            .abilities
            .iter()
            .all(|ability| matches!(&*ability.effect, Effect::Attach { .. }))
    {
        return None;
    }
    let (mut power, mut toughness) = (0, 0);
    for definition in equipment.static_definitions.iter_unchecked() {
        match definition.mode {
            StaticMode::DoubleTriggers { .. } => {}
            StaticMode::Continuous if definition.condition.is_none() => {
                for modification in &definition.modifications {
                    match modification {
                        ContinuousModification::AddKeyword { .. } => {}
                        ContinuousModification::AddPower { value } if *value >= 0 => power += value,
                        ContinuousModification::AddToughness { value } if *value >= 0 => {
                            toughness += value
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
    }
    Some((power, toughness))
}

/// The host, without what the Equipment gives it, is strictly bigger than `other` and
/// at least as able to attack this turn.
fn host_carries_as_well(host: &GameObject, other: &GameObject, bonus: (i32, i32)) -> bool {
    let (Some(host_power), Some(host_toughness), Some(power), Some(toughness)) =
        (host.power, host.toughness, other.power, other.toughness)
    else {
        return false;
    };
    host.card_types.core_types.contains(&CoreType::Creature)
        && host_power - bonus.0 > power
        && host_toughness - bonus.1 >= toughness
        && !host.tapped
        && !has_summoning_sickness(host)
        && other
            .keywords
            .iter()
            // CR 702.10b: haste adds nothing once the host can already attack.
            .all(|keyword| matches!(keyword, Keyword::Haste) || host.keywords.contains(keyword))
}

/// CR 702.16: "protection from the chosen card type" for the robot's side, while an
/// opponent has a creature in play: any answer but Creature leaves the attackers alone.
pub(super) fn assess_protection_from_card_type(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ChooseOption { choice } = &ctx.candidate.action else {
        return None;
    };
    let WaitingFor::NamedChoice {
        player,
        choice_type: ChoiceType::CardType { .. },
        options,
        source: Some(source),
        ..
    } = &ctx.decision.waiting_for
    else {
        return None;
    };
    if *player != ctx.ai_player || choice == "Creature" || !options.iter().any(|o| o == "Creature")
    {
        return None;
    }
    let object = ctx
        .state
        .objects
        .get(&source.prompt.identity.reference.object_id)?;
    let grants = object
        .static_definitions
        .iter_unchecked()
        .any(|definition| {
            definition.modifications.iter().any(|modification| {
                matches!(
                    modification,
                    ContinuousModification::AddKeyword {
                        keyword: Keyword::Protection(ProtectionTarget::ChosenCardType)
                    }
                )
            })
        });
    let facing_creatures = ctx.state.battlefield.iter().any(|id| {
        ctx.state.objects.get(id).is_some_and(|object| {
            object.controller != ctx.ai_player
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
    });
    (grants && facing_creatures).then_some(GateDecision::Reject)
}
