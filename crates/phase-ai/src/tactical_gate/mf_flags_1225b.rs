//! A cost that takes the ability's own target away (MagicFinder "jogada ruim do robô"
//! d1582d0b, 09/12/2026): Wirewood Symbiote ("Return an Elf you control to its owner's
//! hand: Untap target creature.") aimed at High Perfect Morcant and then returned Morcant
//! himself to pay for it.
//!
//! Proof: every declared target is among the permanents given up, so on resolution all of
//! them are illegal and the ability does nothing (CR 608.2b), while another permanent
//! could pay the same cost. Fails open when the paid permanent has a trigger of its own
//! (an enters trigger bought again) or something of the robot's rewards the departure.

use engine::game::ability_utils::declared_targets_in_chain;
use engine::types::ability::TargetRef;
use engine::types::game_state::{PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;

use crate::policies::context::PolicyContext;

pub(super) fn reject_payment(ctx: &PolicyContext<'_>, cards: &[ObjectId]) -> bool {
    let waiting_for = &ctx.decision.waiting_for;
    let WaitingFor::PayCost {
        player,
        kind: PayCostKind::Sacrifice | PayCostKind::ReturnToHand,
        choices,
        ..
    } = waiting_for
    else {
        return false;
    };
    let Some(pending) = waiting_for.pending_cast_ref() else {
        return false;
    };
    let targets = declared_targets_in_chain(&pending.ability);
    let is_target = |id: &ObjectId| targets.contains(&TargetRef::Object(*id));
    let given_up =
        |target: &TargetRef| matches!(target, TargetRef::Object(id) if cards.contains(id));
    let spares = choices.iter().filter(|id| !is_target(id)).count();
    *player == ctx.ai_player
        && !targets.is_empty()
        && targets.iter().all(given_up)
        && spares >= cards.len()
        && cards.iter().filter(|id| is_target(id)).all(|id| {
            ctx.state
                .objects
                .get(id)
                .is_some_and(|object| object.trigger_definitions.iter_unchecked().next().is_none())
        })
        && !super::mf_flags_1224d::rewards_a_departure(ctx.state, ctx.ai_player)
}
