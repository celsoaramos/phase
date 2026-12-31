//! Plays that hand the opponent a card (MagicFinder "jogada ruim do robô", 30/12/2026).
//!
//! - 4e91bef0, accb88f0: Myrel, Shield of Argive cast into Nether Void ("Whenever a player
//!   casts a spell, counter it unless that player pays {3}."), with the {3} never paid.
//! - b9fd1dbc: Call for Aid in a duel. "You can't attack that player this turn. You can't
//!   sacrifice those creatures this turn." leaves the borrowed creatures nothing to do.
//!
//! All reject only on proof; anything unrecognized keeps the action (fail open).

use engine::game::casting::{can_pay_cost_after_auto_tap, effective_spell_cost};
use engine::game::effects::unless_payment_countered_stack_ids;
use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::players::is_opponent;
use engine::types::ability::{
    AbilityCost, Effect, GameRestriction, ProhibitedActivity, RestrictionPlayerScope, TargetFilter,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::statics::StaticMode;
use engine::types::triggers::TriggerMode;

use super::{caster_has_cast_payoff, GateDecision};
use crate::policies::context::PolicyContext;

/// Mana every caster must pay for `spell` not to be countered: "whenever a player casts a
/// spell, counter it unless that player pays {N}" (CR 118.12a). Zero when nothing asks.
fn counter_tax(state: &GameState, spell: ObjectId) -> u32 {
    battlefield_active_triggers(state)
        .filter_map(|(source, active)| {
            let trigger = &active.definition;
            let unless = trigger.unless_pay.as_ref()?;
            let AbilityCost::Mana {
                cost: ManaCost::Cost { shards, generic },
            } = &unless.cost
            else {
                return None;
            };
            let execute = trigger.execute.as_deref()?;
            (trigger.mode == TriggerMode::SpellCast
                && trigger.condition.is_none()
                && trigger.constraint.is_none()
                && trigger.valid_target.is_none()
                && !trigger.optional
                && unless.payer == TargetFilter::TriggeringPlayer
                && shards.is_empty()
                && matches!(
                    &*execute.effect,
                    Effect::Counter {
                        target: TargetFilter::ParentTarget,
                        ..
                    }
                )
                && trigger.valid_card.as_ref().is_none_or(|filter| {
                    matches_target_filter(
                        state,
                        spell,
                        filter,
                        &FilterContext::from_source(state, source.id),
                    )
                }))
            .then_some(*generic)
        })
        .sum()
}

/// `CastSpell` that a permanent on the battlefield counters, because the mana left after the
/// cast does not cover the payment.
pub(super) fn assess_spell_into_an_unpayable_tax(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    let spell = state.objects.get(object_id)?;
    let tax = counter_tax(state, spell.id);
    if tax == 0
        // Another way to pay may cost less than the mana cost read below.
        || !spell.casting_options.is_empty()
        || spell
            .static_definitions
            .iter_unchecked()
            .any(|st| st.mode == StaticMode::CantBeCountered)
        || caster_has_cast_payoff(state, spell.id)
    {
        return None;
    }
    let ManaCost::Cost { shards, generic } = effective_spell_cost(state, ctx.ai_player, spell.id)?
    else {
        return None;
    };
    let with_tax = ManaCost::Cost {
        shards,
        generic: generic + tax,
    };
    (!can_pay_cost_after_auto_tap(state, ctx.ai_player, spell.id, &with_tax))
        .then_some(GateDecision::Reject)
}

/// Declines a mana payment the robot can make while the only thing it saves is the robot's
/// own spell (CR 118.12a): the card, and the mana already spent on it, would be lost.
pub(super) fn abandons_its_own_spell(ctx: &PolicyContext<'_>) -> bool {
    if !matches!(
        ctx.candidate.action,
        GameAction::PayUnlessCost { pay: false }
    ) {
        return false;
    }
    let WaitingFor::UnlessPayment {
        player,
        cost: AbilityCost::Mana { cost },
        pending_effect,
        trigger_event,
        ..
    } = &ctx.decision.waiting_for
    else {
        return false;
    };
    let countered =
        unless_payment_countered_stack_ids(ctx.state, pending_effect, trigger_event.as_ref());
    *player == ctx.ai_player
        && can_pay_cost_after_auto_tap(ctx.state, ctx.ai_player, pending_effect.source_id, cost)
        && !countered.is_empty()
        && countered.iter().all(|id| {
            ctx.state
                .stack
                .iter()
                .any(|entry| entry.id == *id && entry.controller == ctx.ai_player)
        })
}

/// Borrows every creature of an opponent that the same spell forbids attacking, in a duel and
/// with no planeswalker of theirs to attack instead (CR 508.1a).
pub(super) fn assess_borrowed_army_without_an_attack(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    let effects = ctx.effects();
    let borrows = effects
        .iter()
        .any(|effect| matches!(effect, Effect::GainControlAll { .. }));
    let forbids_the_attack = effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::AddRestriction {
                restriction: GameRestriction::ProhibitActivity {
                    affected_players: RestrictionPlayerScope::SourceController,
                    activity: ProhibitedActivity::Attack { .. },
                    ..
                },
                ..
            }
        )
    });
    if !borrows
        || !forbids_the_attack
        || state.players.iter().filter(|p| !p.is_eliminated).count() != 2
        || state.battlefield.iter().any(|id| {
            state.objects.get(id).is_some_and(|object| {
                is_opponent(state, ctx.ai_player, object.controller)
                    && object
                        .card_types
                        .core_types
                        .iter()
                        .any(|t| matches!(t, CoreType::Planeswalker | CoreType::Battle))
            })
        })
        || caster_has_cast_payoff(state, *object_id)
    {
        return None;
    }
    Some(GateDecision::Reject)
}
