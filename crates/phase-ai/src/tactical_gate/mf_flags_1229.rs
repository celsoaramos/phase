//! Two MagicFinder "jogada ruim do robô" flags, 28/12/2026.
//!
//! - 3d154ab2: Blessed Respite ("Target player shuffles their graveyard into their
//!   library. Prevent all combat damage that would be dealt this turn.") in the robot's
//!   own upkeep, with nobody attacking and one land in the graveyards. A Fog with no
//!   attacker declared prevents nothing.
//! - f56b7c0c: Academic Dispute on the opponent's only creature in the opponent's own
//!   upkeep. A creature blocks only on another player's turn (CR 509.1a: the defending
//!   player chooses blockers), so "blocks this turn if able" asks nothing of it.
//!
//! Both reject only a proven loss; anything unrecognized keeps the action (fail open).

use engine::types::ability::{Effect, PreventionAmount, PreventionScope};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::zones::Zone;

use super::{caster_has_cast_payoff, mf_flags_1224d, GateDecision};
use crate::policies::context::PolicyContext;

/// Graveyards up to this size are not worth a card to shuffle away.
const NEGLIGIBLE_GRAVEYARD: usize = 3;

/// `CastSpell` of an instant that only prevents combat damage (and at most shuffles a
/// negligible graveyard) while no creature is attacking. An instant keeps: the same card
/// is there once attackers are declared (CR 508.1 / CR 117.1a).
pub(super) fn assess_fog_without_attackers(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !mf_flags_1224d::cast_on_an_empty_stack(ctx)
        || ctx
            .state
            .combat
            .as_ref()
            .is_some_and(|combat| !combat.attackers.is_empty())
    {
        return None;
    }
    let spell = ctx.source_object()?;
    if !spell.card_types.core_types.contains(&CoreType::Instant) || spell.zone != Zone::Hand {
        return None;
    }
    let effects = ctx.effects();
    let prevents = |effect: &Effect| {
        matches!(
            effect,
            Effect::PreventDamage {
                amount: PreventionAmount::All,
                scope: PreventionScope::CombatDamage,
                ..
            }
        )
    };
    if !effects.iter().any(|effect| prevents(effect))
        || !effects.iter().all(|effect| {
            prevents(effect)
                || matches!(effect, Effect::TargetOnly { .. } | Effect::Shuffle { .. })
                || matches!(
                    effect,
                    Effect::ChangeZoneAll {
                        origin: Some(Zone::Graveyard),
                        destination: Zone::Library,
                        ..
                    }
                )
        })
        || ctx
            .state
            .players
            .iter()
            .any(|player| player.graveyard.len() > NEGLIGIBLE_GRAVEYARD)
        || caster_has_cast_payoff(ctx.state, spell.id)
    {
        return None;
    }
    Some(GateDecision::Reject)
}

/// `CastSpell` of a pure combat requirement (as in flag 3aaea67a) on the turn of the only
/// opponent left, when the robot has no creature of its own to give the requirement to.
pub(super) fn assess_block_requirement_on_the_attacker(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    if !mf_flags_1224d::cast_on_an_empty_stack(ctx)
        || state.active_player == ctx.ai_player
        || state.players.iter().filter(|p| !p.is_eliminated).count() != 2
        || state.battlefield.iter().any(|id| {
            state.objects.get(id).is_some_and(|object| {
                object.controller == ctx.ai_player
                    && object.card_types.core_types.contains(&CoreType::Creature)
            })
        })
        || !mf_flags_1224d::is_only_a_combat_requirement(ctx)
        || caster_has_cast_payoff(state, *object_id)
    {
        return None;
    }
    Some(GateDecision::Reject)
}
