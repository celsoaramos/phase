//! Two ways of paying the opponent for nothing (MagicFinder "jogada ruim do robô" bd71d78f
//! and 41e097c7, 26/12/2026).
//!
//! - bd71d78f: with no creature of its own, the robot cast Collective Resistance ("Choose
//!   one or more — Destroy target artifact / Destroy target enchantment / Target creature
//!   gains hexproof and indestructible") when the only legal target of the whole card was
//!   the opponent's creature. `anti_self_harm` reads a modal spell's modes together, so the
//!   removal modes hid that the only one available was a gift.
//! - 41e097c7: the robot promised Scrapshooter's gift ("they draw a card") with no artifact
//!   or enchantment for the promised trigger to destroy.
//!
//! Rejects only on proof, and keeps the action otherwise (fail open):
//! - modal cast: every mode is one targeted effect; the modes with a legal target (at least
//!   one) are all beneficial and can only reach opponents' objects; nothing the robot
//!   controls rewards the cast;
//! - gift: the spell is a permanent with no static, replacement or spell ability that could
//!   read the promise, and everything the promise unlocks is an "enters" trigger whose
//!   single effect has no legal target now.

use engine::game::players::is_opponent;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, AdditionalCostOrigin, Effect, TargetRef,
    TriggerCondition,
};
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;

use super::GateDecision;
use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::{effect_polarity, EffectPolarity};

/// The legal targets of an ability that is exactly one targeted effect.
fn single_effect_targets(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
    ability: &AbilityDefinition,
) -> Option<Vec<TargetRef>> {
    if ability.sub_ability.is_some() || ability.else_ability.is_some() {
        return None;
    }
    let filter = ability.effect.target_filter()?;
    Some(find_legal_targets(state, filter, player, source))
}

/// `CastSpell` of a modal spell whose only available modes help an opponent's object.
pub(super) fn assess_modal_gift_to_an_opponent(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    let spell = ctx.cast_facts()?.object;
    let modal = spell.modal.as_ref()?;
    let modes: Vec<&AbilityDefinition> = spell
        .abilities
        .iter()
        .filter(|ability| ability.kind == AbilityKind::Spell)
        .collect();
    if modes.len() != modal.mode_count {
        return None;
    }
    let mut available = 0;
    for mode in modes {
        let targets = single_effect_targets(ctx.state, ctx.ai_player, spell.id, mode)?;
        if targets.is_empty() {
            continue;
        }
        available += 1;
        let only_opponents = targets.iter().all(|target| match target {
            TargetRef::Object(id) => ctx
                .state
                .objects
                .get(id)
                .is_some_and(|object| is_opponent(ctx.state, ctx.ai_player, object.controller)),
            TargetRef::Player(_) => false,
        });
        if !only_opponents || !matches!(effect_polarity(&mode.effect), EffectPolarity::Beneficial) {
            return None;
        }
    }
    if available == 0 || super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player) {
        return None;
    }
    trace("only an opponent's object to help", &spell.name);
    Some(GateDecision::Reject)
}

/// Whether promising the gift of the spell being cast unlocks nothing. Read by the
/// `OptionalCostChoice` answer in `search.rs`, which decides before any gate runs.
pub(crate) fn gift_unlocks_nothing(state: &GameState, player: PlayerId, spell: ObjectId) -> bool {
    gift_payoffs_without_a_target(state, player, spell).is_some_and(|payoffs| payoffs > 0)
}

/// How many triggers the promise unlocks when none of them has a legal target now;
/// `None` when that is not proven.
fn gift_payoffs_without_a_target(
    state: &GameState,
    player: PlayerId,
    spell: ObjectId,
) -> Option<usize> {
    let spell = state.objects.get(&spell)?;
    if spell.abilities.iter().any(|a| a.kind == AbilityKind::Spell)
        || spell.static_definitions.iter_unchecked().next().is_some()
        || spell
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_some()
    {
        return None;
    }
    let mut payoffs = 0;
    for entry in spell.trigger_definitions.iter_unchecked() {
        let trigger = &entry.definition;
        let execute = trigger.execute.as_deref()?;
        if matches!(&*execute.effect, Effect::GiftDelivery { .. }) {
            continue;
        }
        let promised = matches!(
            &trigger.condition,
            Some(TriggerCondition::AdditionalCostPaid {
                origin: Some(AdditionalCostOrigin::Gift),
                ..
            })
        ) || matches!(
            &execute.condition,
            Some(AbilityCondition::AdditionalCostPaid {
                origin: Some(AdditionalCostOrigin::Gift),
                ..
            })
        );
        // A trigger that does not read the promise in its own gate may read it further in.
        if !promised || !single_effect_targets(state, player, spell.id, execute)?.is_empty() {
            return None;
        }
        payoffs += 1;
    }
    trace("gift promised for nothing", &spell.name);
    Some(payoffs)
}

fn trace(reason: &str, name: &str) {
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!("mf_flags_1226b reject {name:?}: {reason}");
    }
}
