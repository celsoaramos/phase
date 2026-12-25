//! Removal spent for nothing or for next to nothing (MagicFinder "jogada ruim do robô",
//! handled 22/12/2026).
//!
//! - flag a4671171: Path to Exile ("Its controller may search their library for a
//!   basic land card, put that card onto the battlefield tapped") on a 1/1 Goblin
//!   token on turn 4. The robot loses a card, the opponent loses a third of one and
//!   gains a land. Assassin's Trophy has the same shape.
//!
//!   The token must have no ability, counter or attachment and at most
//!   [`SMALL_TOKEN_POWER`] power, and the opponents' creatures together must not
//!   threaten lethal.
//! - flag 1650d63d: Thrashing Brontodon ("{1}, Sacrifice ~: Destroy target artifact or
//!   enchantment") sacrificed with an indestructible Xenagos and the robot's own Sol
//!   Ring as the only legal targets: its only blocker gone, nothing destroyed.
//! - flag 12835245: Monstrous Rage on the robot's only attacker, a 6/3 about to be
//!   exiled by a Path to Exile already on the stack. The pump resolves first, the
//!   attacker still leaves, and the +2/+0 and the Role leave with it.
//!
//! All reject only on proof and keep the action otherwise (fail open).

use engine::ai_support::current_target_selection_targets;
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::players;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{AbilityCost, Effect, TargetFilter, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_flags_1116::reads_leaving;
use super::mf_flags_1124::{is_combat_trick_effect, is_protective_effect};
use super::{target_is_provably_futile, GateDecision};
use crate::policies::context::PolicyContext;
use crate::policies::stack_awareness::{
    can_be_destroyed, is_creature_permanent_controlled_by, removal_steps_acting_on, RemovalStep,
};

const SMALL_TOKEN_POWER: i32 = 1;

/// The single-target removal effect, when the same spell also lets the target's
/// controller search for a land.
fn compensated_removal<'a>(effects: &[&'a Effect]) -> Option<&'a Effect> {
    let compensates = effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::SearchLibrary {
                target_player: Some(TargetFilter::ParentTargetController),
                ..
            }
        )
    });
    if !compensates {
        return None;
    }
    effects.iter().copied().find(|effect| {
        matches!(
            effect,
            Effect::Destroy { .. }
                | Effect::ChangeZone {
                    destination: Zone::Exile,
                    ..
                }
        )
    })
}

fn is_opposing(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    matches!(target, TargetRef::Object(id) if ctx.state.objects.get(id).is_some_and(|object| {
        players::is_opponent(ctx.state, ctx.ai_player, object.controller)
    }))
}

fn is_small_textless_token(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(id) = target else {
        return false;
    };
    ctx.state.objects.get(id).is_some_and(|object| {
        object.is_token
            && object.card_types.core_types.as_slice() == [CoreType::Creature]
            && object.power.is_some_and(|power| power <= SMALL_TOKEN_POWER)
            && object.keywords.is_empty()
            && object.abilities.is_empty()
            && object.trigger_definitions.iter_unchecked().next().is_none()
            && object.static_definitions.iter_unchecked().next().is_none()
            && object.counters.is_empty()
            && object.attachments.is_empty()
    })
}

/// CR 704.5a: with lethal damage in play any body may be worth the card.
fn opposing_creatures_threaten_lethal(ctx: &PolicyContext<'_>) -> bool {
    let power: i32 = ctx
        .state
        .battlefield
        .iter()
        .filter_map(|id| ctx.state.objects.get(id))
        .filter(|object| {
            object.card_types.core_types.contains(&CoreType::Creature)
                && players::is_opponent(ctx.state, ctx.ai_player, object.controller)
        })
        .filter_map(|object| object.power)
        .map(|power| power.max(0))
        .sum();
    ctx.state
        .players
        .iter()
        .find(|player| player.id == ctx.ai_player)
        .is_none_or(|player| player.life <= power)
}

/// Cast gate: every opposing target is a small textless token.
pub(super) fn assess_compensated_removal_on_tokens(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    // CR 601.2b: a modal spell has not chosen its mode yet.
    if ctx.state.objects.get(object_id)?.modal.is_some() {
        return None;
    }
    let effects = ctx.effects();
    let filter = compensated_removal(&effects)?.target_filter()?;
    let opposing: Vec<_> = find_legal_targets(ctx.state, filter, ctx.ai_player, *object_id)
        .into_iter()
        .filter(|target| is_opposing(ctx, target))
        .collect();
    (!opposing.is_empty()
        && opposing
            .iter()
            .all(|target| is_small_textless_token(ctx, target))
        && !opposing_creatures_threaten_lethal(ctx))
    .then_some(GateDecision::Reject)
}

/// Target gate: the token is not chosen while another opposing target is worth more.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    if !is_small_textless_token(ctx, target)
        || !is_opposing(ctx, target)
        || compensated_removal(&ctx.effects()).is_none()
    {
        return false;
    }
    current_target_selection_targets(ctx.state).is_some_and(|legal| {
        legal.iter().any(|other| {
            is_opposing(ctx, other)
                && !is_small_textless_token(ctx, other)
                && is_creature(ctx, other)
        })
    })
}

fn is_creature(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    matches!(target, TargetRef::Object(id) if ctx.state.objects.get(id).is_some_and(|object| {
        object.card_types.core_types.contains(&CoreType::Creature)
    }))
}

pub(super) fn sacrifices(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Sacrifice(_) => true,
        AbilityCost::Composite { costs } => costs.iter().any(sacrifices),
        _ => false,
    }
}

/// "Sacrifice …: Destroy target …" with nothing the robot wants destroyed: every
/// opposing target survives (CR 702.12b, or a ward the robot cannot pay) and every
/// other one is the robot's own.
pub(super) fn assess_sacrifice_to_destroy_nothing(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    // The stack may hold the reason (the source is being stolen or removed), and with
    // blockers declared a sacrifice denies combat damage and its triggers.
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !ctx.state.stack.is_empty()
        || ctx.state.phase == Phase::DeclareBlockers
    {
        return None;
    }
    let ability = ctx.effective_activated_ability()?;
    if ability.sub_ability.is_some()
        || ability.else_ability.is_some()
        || ability.modal.is_some()
        || !ability.cost.as_ref().is_some_and(sacrifices)
        || !matches!(ability.effect.as_ref(), Effect::Destroy { .. })
    {
        return None;
    }
    let targets = find_legal_targets(
        ctx.state,
        ability.effect.target_filter()?,
        ctx.ai_player,
        *source_id,
    );
    let effects = [ability.effect.as_ref()];
    let gains_nothing = !targets.is_empty()
        && targets.iter().all(|target| {
            matches!(target, TargetRef::Object(id) if ctx.state.objects.get(id)
                .is_some_and(|object| object.controller == ctx.ai_player))
                || target_is_provably_futile(ctx, &effects, target)
        });
    // CR 603.6c: a death, sacrifice or leaves-the-battlefield trigger of the robot's own
    // may be what the sacrifice is for.
    let has_payoff = battlefield_active_triggers(ctx.state).any(|(source, active)| {
        source.controller == ctx.ai_player && reads_leaving(&active.definition.mode)
    });
    (gains_nothing && !has_payoff).then_some(GateDecision::Reject)
}

/// CR 405.5: whether an entry already on the stack takes `id` off the battlefield, which
/// no pump prevents. Damage is left to the pump window gate.
fn stack_removes(ctx: &PolicyContext<'_>, id: ObjectId) -> bool {
    ctx.state.objects.get(&id).is_some_and(|object| {
        removal_steps_acting_on(ctx.state, id)
            .iter()
            .any(|(step, _)| match step {
                RemovalStep::Destroy => can_be_destroyed(object),
                RemovalStep::Bounce | RemovalStep::ChangeZone { .. } => true,
                RemovalStep::Counter | RemovalStep::Damage => false,
            })
    })
}

/// An instant pump cast in combat while the stack removes every creature the robot has
/// in that combat. The robot gets priority again once the stack resolves (CR 117.3b), so
/// waiting loses nothing. A protective piece (hexproof, a return on death) answers the
/// removal and keeps the cast.
pub(super) fn assess_pump_on_a_doomed_combatant(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !matches!(ctx.candidate.action, GameAction::CastSpell { .. })
        || !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || ctx.state.stack.is_empty()
    {
        return None;
    }
    let types = &ctx.cast_facts()?.object.card_types.core_types;
    if !types.contains(&CoreType::Instant) || types.contains(&CoreType::Creature) {
        return None;
    }
    let effects = ctx.effects();
    let on_the_target = |effect: &&Effect| {
        is_combat_trick_effect(effect)
            || matches!(
                effect,
                Effect::Token {
                    attach_to: Some(TargetFilter::ParentTarget),
                    ..
                }
            )
    };
    if !effects
        .iter()
        .any(|effect| matches!(effect, Effect::Pump { .. }))
        || !effects.iter().all(on_the_target)
        || effects.iter().any(|effect| is_protective_effect(effect))
    {
        return None;
    }
    let combat = ctx.state.combat.as_ref()?;
    let mut combatants = combat
        .attackers
        .iter()
        .map(|attacker| attacker.object_id)
        .chain(combat.blocker_to_attacker.keys().copied())
        .filter(|id| {
            ctx.state
                .objects
                .get(id)
                .is_some_and(|object| is_creature_permanent_controlled_by(object, ctx.ai_player))
        })
        .peekable();
    (combatants.peek().is_some() && combatants.all(|id| stack_removes(ctx, id)))
        .then_some(GateDecision::Reject)
}
