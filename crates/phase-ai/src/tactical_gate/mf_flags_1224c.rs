//! Board sweep cast with the game already won on the attack (MagicFinder "jogada ruim do
//! robô" c1b7648a, 24/12/2026). In its precombat main phase the robot had 28 creatures
//! able to attack an opponent at 30 life behind 6 untapped creatures, and cast Vanquish
//! the Horde ("Destroy all creatures.") on both boards.
//!
//! Rejects the cast only when the attack wins on the numbers on the battlefield: the
//! declaration is legal and untaxed, and the power left after every untapped creature of
//! the only opponent stops the largest attacker available is still lethal. Combat tricks
//! are not modelled: holding the sweep one combat costs nothing, since the robot can
//! still cast it in its second main phase.

use engine::game::combat::{
    compute_attack_tax, get_valid_attacker_ids, validate_attackers, AttackTarget,
};
use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::players;
use engine::types::ability::Effect;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `CastSpell` of a mass removal that takes an attacker from a winning attack.
pub(super) fn assess_sweep_before_lethal_attack(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !matches!(ctx.candidate.action, GameAction::CastSpell { .. })
        || ctx.state.active_player != ctx.ai_player
        || !matches!(
            ctx.state.phase,
            Phase::Upkeep | Phase::Draw | Phase::PreCombatMain | Phase::BeginCombat
        )
    {
        return None;
    }
    let source = ctx.source_object()?;
    let filter_ctx = FilterContext::from_source(ctx.state, source.id);
    let effects = ctx.effects();
    let swept: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::DestroyAll { target, .. } | Effect::DamageAll { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    if swept.is_empty() {
        return None;
    }
    lethal_attackers(ctx.state, ctx.ai_player)?
        .iter()
        .any(|&id| {
            swept
                .iter()
                .any(|target| matches_target_filter(ctx.state, id, target, &filter_ctx))
        })
        .then_some(GateDecision::Reject)
}

/// The creatures `player` can attack with, when attacking with all of them kills the only
/// opponent through the best one-for-one block (CR 509.1a, CR 510.1c).
fn lethal_attackers(state: &GameState, player: PlayerId) -> Option<Vec<ObjectId>> {
    let [opponent] = players::opponents(state, player)[..] else {
        return None;
    };
    let mut attackers = get_valid_attacker_ids(state);
    attackers.retain(|id| {
        state
            .objects
            .get(id)
            .is_some_and(|object| object.controller == player)
    });
    let declaration: Vec<_> = attackers
        .iter()
        .map(|&id| (id, AttackTarget::Player(opponent)))
        .collect();
    if validate_attackers(state, &attackers).is_err()
        || compute_attack_tax(state, &declaration).is_some()
    {
        return None;
    }
    let blockers = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|object| {
            object.controller == opponent
                && !object.tapped
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
        .count();
    let mut powers: Vec<i32> = attackers
        .iter()
        .filter_map(|id| state.objects.get(id)?.power)
        .map(|power| power.max(0))
        .collect();
    powers.sort_unstable_by(|a, b| b.cmp(a));
    let damage: i32 = powers.iter().skip(blockers).sum();
    let life = state.players.iter().find(|p| p.id == opponent)?.life;
    (damage >= life).then_some(attackers)
}
