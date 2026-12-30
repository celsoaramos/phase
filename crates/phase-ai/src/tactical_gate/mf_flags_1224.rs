//! Two instants spent for nothing (MagicFinder "jogada ruim do robô", handled 24/12/2026).
//!
//! - flag 17c4189b: Fling ("As an additional cost to cast this spell, sacrifice a
//!   creature. ~ deals damage equal to the sacrificed creature's power to any
//!   target") cast at the beginning of combat with a 2/3 Kraum as the robot's only
//!   creature, against 44 life and a board whose smallest toughness is 3. Two cards
//!   and the only blocker for 2 damage that killed nothing.
//!
//! - flag 51ba56e5: a second Monstrous Rage with the first one still on the stack, in a
//!   double block that already killed the attacker. The robot gets priority again after
//!   the first resolves (CR 117.3b, CR 117.4), so waiting loses nothing and shows what the
//!   first one did; the second Role would only have replaced the first (CR 704.5y).
//!
//! Both reject only on proof and keep the action otherwise (fail open).

use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::players;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{
    AbilityCost, AdditionalCost, Effect, ObjectScope, QuantityExpr, QuantityRef, TargetFilter,
    TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{StackEntryKind, WaitingFor};
use engine::types::phase::Phase;

use super::mf_flags_1116::reads_leaving;
use super::mf_flags_1124::{is_combat_trick_effect, is_protective_effect};
use super::{caster_has_cast_payoff_besides, GateDecision};
use crate::policies::context::{collect_ability_effects, PolicyContext};
use crate::policies::removal_lethality::{outcome_is_lethal, DamageOutcome};

/// The face damage is worth the two cards once it takes at least this share (1/N) of the
/// opponent's life.
const FACE_SHARE: i32 = 3;

pub(super) fn assess_fling_for_nothing(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    // The stack may hold the reason (the creature is being removed), a declared block may
    // have doomed it, and a delayed trigger may be about to take it away (a borrowed
    // creature, a token that leaves at the end step).
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !ctx.state.stack.is_empty()
        || matches!(
            ctx.state.phase,
            Phase::DeclareBlockers | Phase::CombatDamage
        )
        || !ctx.state.delayed_triggers.is_empty()
    {
        return None;
    }
    let spell = ctx.state.objects.get(object_id)?;
    let Some(AdditionalCost::Required(AbilityCost::Sacrifice(_))) = &spell.additional_cost else {
        return None;
    };
    let effects = ctx.effects();
    let [effect @ Effect::DealDamage {
        amount:
            QuantityExpr::Ref {
                qty:
                    QuantityRef::Power {
                        scope: ObjectScope::CostPaidObject,
                        ..
                    },
            },
        damage_source: None,
        ..
    }] = effects.as_slice()
    else {
        return None;
    };

    let own: Vec<_> = ctx
        .state
        .battlefield
        .iter()
        .filter_map(|id| ctx.state.objects.get(id))
        .filter(|object| {
            object.controller == ctx.ai_player
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
        .collect();
    // A borrowed creature is better sacrificed than given back.
    if own.is_empty() || own.iter().any(|object| object.owner != ctx.ai_player) {
        return None;
    }
    let damage = own.iter().filter_map(|object| object.power).max()?.max(0);

    let mut outcome = DamageOutcome::default();
    outcome.add_dealt(ctx.state, *object_id, u32::try_from(damage).ok()?, true);
    let worth_it = |target: &TargetRef| match target {
        TargetRef::Player(player) => {
            players::is_opponent(ctx.state, ctx.ai_player, *player)
                && ctx
                    .state
                    .players
                    .iter()
                    .find(|candidate| candidate.id == *player)
                    .is_none_or(|candidate| candidate.life <= damage.saturating_mul(FACE_SHARE))
        }
        TargetRef::Object(id) => ctx.state.objects.get(id).is_none_or(|object| {
            players::is_opponent(ctx.state, ctx.ai_player, object.controller)
                // CR 115.4: "any target" is a creature, player, planeswalker or battle. The
                // last two are left to scoring.
                && (object.card_types.core_types.iter().any(|core| {
                    matches!(core, CoreType::Planeswalker | CoreType::Battle)
                }) || object.card_types.core_types.contains(&CoreType::Creature)
                    && outcome_is_lethal(object, &outcome))
        }),
    };
    let targets = find_legal_targets(
        ctx.state,
        effect.target_filter()?,
        ctx.ai_player,
        *object_id,
    );
    if targets.is_empty() || targets.iter().any(worth_it) {
        return None;
    }
    // The only creature there is pays for the spell, so its own cast trigger never fires.
    let sacrificed = match own.as_slice() {
        [only] => Some(only.id),
        _ => None,
    };
    // CR 603.6c: a death or sacrifice trigger of the robot's own may be the point.
    let has_payoff = battlefield_active_triggers(ctx.state).any(|(source, active)| {
        source.controller == ctx.ai_player && reads_leaving(&active.definition.mode)
    }) || caster_has_cast_payoff_besides(ctx.state, *object_id, sacrificed);
    (!has_payoff).then_some(GateDecision::Reject)
}

/// A pump, or the Role that comes with it.
fn is_pump_or_its_role(effect: &Effect) -> bool {
    is_combat_trick_effect(effect)
        || matches!(
            effect,
            Effect::Token {
                attach_to: Some(TargetFilter::ParentTarget),
                ..
            }
        )
}

fn is_plain_pump(effects: &[&Effect]) -> bool {
    effects
        .iter()
        .any(|effect| matches!(effect, Effect::Pump { .. }))
        && effects
            .iter()
            .all(|effect| is_pump_or_its_role(effect) && !is_protective_effect(effect))
}

/// An instant pump in combat with the robot's own pump spell still to resolve and nothing
/// of anyone else's on the stack.
pub(super) fn assess_pump_over_own_pump(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !matches!(ctx.candidate.action, GameAction::CastSpell { .. })
        || !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || ctx.state.combat.is_none()
        || ctx
            .state
            .stack
            .iter()
            .any(|entry| entry.controller != ctx.ai_player)
    {
        return None;
    }
    let types = &ctx.cast_facts()?.object.card_types.core_types;
    if !types.contains(&CoreType::Instant) || types.contains(&CoreType::Creature) {
        return None;
    }
    let own_pump_waits = ctx.state.stack.iter().any(|entry| {
        matches!(entry.kind, StackEntryKind::Spell { .. })
            && entry
                .ability()
                .is_some_and(|ability| is_plain_pump(&collect_ability_effects(ability)))
    });
    (own_pump_waits && is_plain_pump(&ctx.effects())).then_some(GateDecision::Reject)
}
