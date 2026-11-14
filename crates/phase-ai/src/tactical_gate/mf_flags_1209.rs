//! Copy of a pure creature boon retargeted onto the opponent's creature
//! (MagicFinder "jogada ruim do robô" 2e46b33e, 08/12/2026). The robot's Wild
//! Ride ("Target creature gets +3/+0 and gains haste until end of turn") was
//! copied and, at the copy's keep-or-retarget prompt, the robot moved the copy
//! from its own Slickshot Show-Off onto the human's Kinscaer Sentry: +3/+0 and
//! haste for the opponent.
//!
//! The cast-time target step already refuses a pure boon on an opponent's
//! permanent while the AI has its own (`anti_self_harm`, 29/09/2026), but the
//! `CopyRetarget` prompt (CR 707.10c) reads its effects from the copy on the
//! stack, which that check never sees.
//!
//! Proof: every effect of the copy's resolved chain is `Beneficial` and at
//! least one can reach a creature; the candidate moves the copy to a permanent
//! an opponent controls; and keeping the current target (the AI's own) or
//! another AI-controlled alternative is still legal. Anything else fails open.

use engine::game::players;
use engine::types::ability::{Effect, ResolvedAbility, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;

use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::{effect_polarity, targets_creatures, EffectPolarity};

fn copy_ability<'a>(ctx: &PolicyContext<'a>, copy_id: ObjectId) -> Option<&'a ResolvedAbility> {
    ctx.state
        .stack
        .iter()
        .find(|entry| entry.id == copy_id)
        .and_then(|entry| match &entry.kind {
            StackEntryKind::Spell { ability, .. } => ability.as_deref(),
            _ => None,
        })
}

fn chain_effects<'a>(ability: &'a ResolvedAbility, out: &mut Vec<&'a Effect>) {
    out.push(&ability.effect);
    if let Some(sub) = ability.sub_ability.as_deref() {
        chain_effects(sub, out);
    }
    if let Some(other) = ability.else_ability.as_deref() {
        chain_effects(other, out);
    }
}

fn is_pure_creature_boon(ability: &ResolvedAbility) -> bool {
    let mut effects = Vec::new();
    chain_effects(ability, &mut effects);
    effects
        .iter()
        .all(|effect| matches!(effect_polarity(effect), EffectPolarity::Beneficial))
        && effects.iter().any(|effect| targets_creatures(effect))
}

pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let WaitingFor::CopyRetarget {
        player,
        copy_id,
        target_slots,
        current_slot,
        ..
    } = &ctx.decision.waiting_for
    else {
        return false;
    };
    if *player != ctx.ai_player
        || !matches!(ctx.candidate.action, GameAction::ChooseTarget { .. })
    {
        return false;
    }
    let TargetRef::Object(id) = target else {
        return false;
    };
    let Some(object) = ctx.state.objects.get(id) else {
        return false;
    };
    if !players::is_opponent(ctx.state, ctx.ai_player, object.controller) {
        return false;
    }
    let Some(slot) = target_slots.get(*current_slot) else {
        return false;
    };
    let ours = |candidate: &TargetRef| match candidate {
        TargetRef::Object(other) => ctx
            .state
            .objects
            .get(other)
            .is_some_and(|o| o.controller == ctx.ai_player),
        TargetRef::Player(_) => false,
    };
    let own_option = (slot.can_keep && slot.current.as_ref().is_some_and(ours))
        || slot.legal_alternatives.iter().any(ours);
    if !own_option {
        return false;
    }
    copy_ability(ctx, *copy_id).is_some_and(is_pure_creature_boon)
}
