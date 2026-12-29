//! "Fights up to one target creature" aimed at a creature that kills the fighter and lives
//! (MagicFinder "jogada ruim do robô" 62112580, 28/12/2026). Tolsimir, Friend to Wolves made
//! a Voja shrunk to 1/1 and the robot had it fight an indestructible 7/7: Voja died for one
//! point of damage, when "up to one" let it choose nobody.
//!
//! CR 701.14a: each fighter deals damage equal to its power to the other. The target is
//! rejected when the prompt can be declined (CR 115.1b, an optional slot), the robot's own
//! fighter dies (CR 704.5g / CR 704.5h) and the target does not.
//!
//! Rejects only on proof and fails open otherwise: a fighter or target whose abilities could
//! care about the damage or the death is left to normal scoring.

use engine::game::game_object::GameObject;
use engine::game::keywords::{has_indestructible, has_keyword, protection_prevents_from};
use engine::types::ability::{Effect, ResolvedAbility, TargetFilter, TargetRef};
use engine::types::events::GameEvent;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::zones::Zone;

use crate::policies::context::PolicyContext;

/// The one `Fight` instruction of a triggered ability, when everything else in its chain
/// happens whether or not a creature is chosen.
fn only_fight(ability: &ResolvedAbility) -> Option<&TargetFilter> {
    let mut subject = None;
    let mut node = Some(ability);
    while let Some(current) = node {
        match &current.effect {
            Effect::Fight { subject: named, .. } if subject.is_none() => subject = Some(named),
            Effect::GainLife { .. } => {}
            _ => return None,
        }
        if current.else_ability.is_some() {
            return None;
        }
        node = current.sub_ability.as_deref();
    }
    subject
}

/// The creature that fights: the ability's own source, or the one whose arrival triggered it.
fn fighter_id(ctx: &PolicyContext<'_>) -> Option<ObjectId> {
    let WaitingFor::TriggerTargetSelection {
        target_slots,
        selection,
        source_id,
        trigger_event,
        ..
    } = &ctx.state.waiting_for
    else {
        return None;
    };
    if !target_slots.get(selection.current_slot)?.optional || target_slots.len() != 1 {
        return None;
    }
    match only_fight(&ctx.state.pending_trigger.as_ref()?.ability)? {
        TargetFilter::SelfRef => *source_id,
        TargetFilter::TriggeringSource => match trigger_event.as_ref()? {
            GameEvent::ZoneChanged { object_id, .. } => Some(*object_id),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `source`'s damage kills `victim`; protection prevents it (CR 702.16e).
fn kills(state: &GameState, source: &GameObject, victim: &GameObject) -> bool {
    let power = source.power.unwrap_or(0).max(0);
    if power == 0 || has_indestructible(victim) || protection_prevents_from(state, victim, source) {
        return false;
    }
    has_keyword(source, &Keyword::Deathtouch)
        || victim.toughness.is_some_and(|toughness| {
            i64::from(victim.damage_marked) + i64::from(power) >= i64::from(toughness)
        })
}

pub(super) fn throws_the_fighter_away(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(target_id) = target else {
        return false;
    };
    let Some(fighter_id) = fighter_id(ctx) else {
        return false;
    };
    let creature = |id: ObjectId| {
        ctx.state
            .objects
            .get(&id)
            .filter(|object| object.zone == Zone::Battlefield)
    };
    let (Some(fighter), Some(target)) = (creature(fighter_id), creature(*target_id)) else {
        return false;
    };
    fighter.controller == ctx.ai_player
        && target.controller != ctx.ai_player
        // Lifelink, a death or damage trigger: the damage itself is worth something.
        && fighter.trigger_definitions.iter_unchecked().next().is_none()
        && !has_keyword(fighter, &Keyword::Lifelink)
        && !has_keyword(fighter, &Keyword::Wither)
        && !has_keyword(fighter, &Keyword::Infect)
        && kills(ctx.state, target, fighter)
        && !kills(ctx.state, fighter, target)
}
