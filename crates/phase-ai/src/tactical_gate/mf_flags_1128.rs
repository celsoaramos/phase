//! MagicFinder "jogada ruim do robô" flag of 28/11/2026 (aff87b62).
//!
//! **Burn that cannot kill a creature while the opponent's face is a legal
//! target.** Hobgoblin Bandit Lord ("{R}, {T}: ~ deals damage equal to the
//! number of Goblins that entered the battlefield under your control this turn
//! to any target") dealt 1 damage to the player's Vigor, a 275/275, with the
//! opponent at 37 life as a legal target. CR 120.3e + CR 514.2: non-lethal
//! damage marked on a creature is removed at cleanup, so the hit changes nothing
//! that lasts; the same point on the player is a permanent loss of life
//! (CR 120.3a). `mf_flags_1107` already rejects the creature when ANOTHER
//! creature dies to the same damage; this covers the case where the only other
//! use is the opponent's face.
//!
//! [`reject_target`] fails open on everything it cannot prove: a non-damage
//! effect in the chain, a source or amount it cannot model, wither/infect
//! (-1/-1 counters last, CR 120.3d), damage the stack or the robot's queued
//! triggers would turn lethal (`lethality_bonus` > 0), any declared combat (the
//! damage may add up with combat damage, CR 510.1), and no opponent among the
//! legal targets.

use engine::ai_support::current_target_selection_targets;
use engine::game::players;
use engine::types::ability::{Effect, TargetRef};
use engine::types::card_type::CoreType;

use crate::policies::context::PolicyContext;
use crate::policies::removal_lethality::{
    lethality_bonus, outcome_is_lethal, pending_damage_to_object, PendingDamage,
};

fn trace(message: impl FnOnce() -> String) {
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!("{}", message());
    }
}

/// `ChooseTarget`/`SelectTargets`: the chosen opponent creature survives the
/// damage, nothing else makes the damage matter, and an opponent player is a
/// legal target of the same selection.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(object_id) = target else {
        return false;
    };
    let Some(object) = ctx.state.objects.get(object_id) else {
        return false;
    };
    if !object.card_types.core_types.contains(&CoreType::Creature)
        || !players::is_opponent(ctx.state, ctx.ai_player, object.controller)
    {
        return false;
    }
    // CR 510.1: combat damage adds up with this damage — not a proof.
    if ctx.state.combat.is_some() {
        return false;
    }
    let effects = ctx.effects();
    if effects.is_empty()
        || !effects
            .iter()
            .all(|effect| matches!(effect, Effect::DealDamage { .. }))
    {
        return false;
    }
    let PendingDamage::Dealt(outcome) = pending_damage_to_object(ctx, *object_id, object) else {
        return false;
    };
    if outcome.minus_counters > 0 || outcome.deathtouch || outcome_is_lethal(object, &outcome) {
        return false;
    }
    if lethality_bonus(ctx, *object_id, object) > 0.0 {
        return false;
    }
    let Some(legal) = current_target_selection_targets(ctx.state) else {
        return false;
    };
    let face = legal.iter().any(|other| {
        matches!(other, TargetRef::Player(player)
            if players::is_opponent(ctx.state, ctx.ai_player, *player))
    });
    if face {
        trace(|| {
            format!(
                "reject burn target {:?}: survives, opponent is a legal target",
                object.name
            )
        });
    }
    face
}
