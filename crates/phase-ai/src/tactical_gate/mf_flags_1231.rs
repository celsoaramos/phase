//! An unblockable grant nobody could have blocked (MagicFinder "jogada ruim do robô",
//! 30/12/2026, flag f37a2fec): Waterbender Ascension ("Waterbend {4}: Target creature can't
//! be blocked this turn") with every creature of the opponent tapped, tapping four attackers
//! to pay. Rejects only on proof; anything unrecognized keeps the action (fail open).

use engine::game::players::is_opponent;
use engine::types::ability::{AbilityDefinition, ContinuousModification, Effect};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::player::PlayerId;
use engine::types::statics::StaticMode;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// The ability only makes creatures unblockable for the turn.
fn only_grants_unblockable(ability: &AbilityDefinition) -> bool {
    ability.sub_ability.is_none()
        && ability.else_ability.is_none()
        && ability.mode_abilities.is_empty()
        && matches!(
            ability.effect.as_ref(),
            Effect::GenericEffect { static_abilities, .. }
                if !static_abilities.is_empty()
                    && static_abilities.iter().all(|granted| {
                        granted.mode == StaticMode::CantBeBlocked
                            && granted.modifications.iter().all(|modification| {
                                matches!(
                                    modification,
                                    ContinuousModification::AddStaticMode {
                                        mode: StaticMode::CantBeBlocked
                                    }
                                )
                            })
                    })
        )
}

/// CR 509.1a: only an untapped creature can block.
fn an_opponent_could_block(state: &GameState, player: PlayerId) -> bool {
    state.battlefield.iter().any(|id| {
        state.objects.get(id).is_some_and(|object| {
            !object.tapped
                && object.card_types.core_types.contains(&CoreType::Creature)
                && is_opponent(state, player, object.controller)
        })
    })
}

/// `ActivateAbility` that makes a creature unblockable when nobody could block it.
pub(super) fn assess_unblockable_without_blockers(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !matches!(ctx.candidate.action, GameAction::ActivateAbility { .. })
        || !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
    {
        return None;
    }
    let ability = ctx.effective_activated_ability()?;
    (only_grants_unblockable(&ability) && !an_opponent_could_block(ctx.state, ctx.ai_player))
        .then_some(GateDecision::Reject)
}
