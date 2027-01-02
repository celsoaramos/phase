//! CR 113.1b + CR 605.1a + CR 605.3a: activated mana abilities a player has.
//!
//! An effect can grant a player an ability (CR 113.1b): "Until end of turn, any
//! time you could activate a mana ability, you may pay 1 life. If you do, add
//! {C}." (Channel) gives its controller the activated mana ability "Pay 1
//! life: Add {C}." for the turn. The grant lives on a player-scoped continuous
//! effect (`ContinuousModification::GrantAbility` on
//! `TargetFilter::SpecificPlayer`), so its duration is the effect's and ends
//! with it. No object has the ability: it is activated by the player through
//! `GameAction::ActivatePlayerManaAbility`, whenever the player could activate
//! a mana ability (CR 605.3a), and resolves immediately (CR 605.3b).
//!
//! Supported shape: a life payment as the whole cost and a mana production that
//! needs no choice. Any other granted mana ability is never offered, and the
//! reducer refuses it, so an unsupported grant fails closed instead of playing
//! wrong.

use crate::game::effects::mana as mana_effect;
use crate::game::engine::EngineError;
use crate::game::life_costs::{self, PayLifeCostResult};
use crate::game::mana_abilities;
use crate::game::static_abilities;
use crate::game::static_abilities::LifeCostPurpose;
use crate::types::ability::{
    AbilityCost, AbilityDefinition, AbilityKind, QuantityExpr, ResolvedAbility,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::mana::PlayerManaAbilityRef;
use crate::types::player::PlayerId;

/// One live activated mana ability `player` has, with the source of the
/// continuous effect that grants it (the mana's source for provenance).
#[derive(Debug, Clone)]
pub(crate) struct PlayerManaAbility<'a> {
    pub reference: PlayerManaAbilityRef,
    pub source_id: ObjectId,
    pub definition: &'a AbilityDefinition,
}

/// CR 113.1b + CR 605.1a: every live activated mana ability granted to
/// `player` by a player-scoped continuous effect.
pub(crate) fn player_mana_abilities(
    state: &GameState,
    player: PlayerId,
) -> impl Iterator<Item = PlayerManaAbility<'_>> {
    static_abilities::player_scoped_transient_granted_abilities(state, player).filter_map(
        |(effect_id, modification, source_id, definition)| {
            (definition.kind == AbilityKind::Activated
                && mana_abilities::is_mana_ability(definition))
            .then_some(PlayerManaAbility {
                reference: PlayerManaAbilityRef {
                    effect_id,
                    modification,
                },
                source_id,
                definition,
            })
        },
    )
}

fn find(
    state: &GameState,
    player: PlayerId,
    reference: PlayerManaAbilityRef,
) -> Option<PlayerManaAbility<'_>> {
    player_mana_abilities(state, player).find(|ability| ability.reference == reference)
}

/// CR 118.1 + CR 119.4: the life a supported granted mana ability costs — a
/// fixed life payment and nothing else. `None` for any other cost.
fn life_cost(definition: &AbilityDefinition) -> Option<u32> {
    match definition.cost.as_ref()? {
        AbilityCost::PayLife {
            amount: QuantityExpr::Fixed { value },
        } => u32::try_from(*value).ok(),
        _ => None,
    }
}

/// CR 605.3a + CR 119.4 + CR 605.1a: whether `player` can activate `ability`
/// now, given that they could activate a mana ability: the cost is a payable
/// life payment (a "can't pay life" static that exempts mana abilities lets it
/// through) and the production needs no choice.
fn activatable(state: &GameState, player: PlayerId, ability: &PlayerManaAbility<'_>) -> bool {
    let Some(amount) = life_cost(ability.definition) else {
        return false;
    };
    ability.definition.sub_ability.is_none()
        && mana_abilities::mana_choice_prompt(
            &ability.definition.effect,
            state,
            ability.source_id,
            None,
            None,
        )
        .is_none()
        && life_costs::can_pay_life_cast_or_activation_cost_for(
            state,
            player,
            amount,
            LifeCostPurpose::ManaAbility,
        )
}

/// CR 605.3a: the references of the granted mana abilities `player` can
/// activate now. Callers gate on the player being able to activate mana
/// abilities at all (priority or a mana payment), exactly as for object mana
/// sources.
pub(crate) fn activatable_player_mana_abilities(
    state: &GameState,
    player: PlayerId,
) -> Vec<PlayerManaAbilityRef> {
    player_mana_abilities(state, player)
        .filter(|ability| activatable(state, player, ability))
        .map(|ability| ability.reference)
        .collect()
}

/// CR 605.3a + CR 605.3b + CR 106.4: activate `player`'s granted mana ability
/// `reference`: pay its life cost, then add its mana to the player's pool, all
/// immediately and without the stack. The caller has already checked that the
/// player may activate a mana ability in the current window.
pub(crate) fn activate_player_mana_ability(
    state: &mut GameState,
    player: PlayerId,
    reference: PlayerManaAbilityRef,
    events: &mut Vec<GameEvent>,
) -> Result<(), EngineError> {
    let (source_id, definition) = {
        let ability = find(state, player, reference).ok_or_else(|| {
            EngineError::InvalidAction("That granted mana ability has ended".to_string())
        })?;
        if !activatable(state, player, &ability) {
            return Err(EngineError::ActionNotAllowed(
                "That granted mana ability can't be activated now".to_string(),
            ));
        }
        (ability.source_id, ability.definition.clone())
    };
    let amount = life_cost(&definition).ok_or_else(|| {
        EngineError::ActionNotAllowed("Unsupported granted mana ability cost".to_string())
    })?;

    // CR 616.1: paying life is a life-loss event that replacement effects can
    // modify. A payment that would leave a replacement choice pending is
    // refused before anything changes, so the ability is either paid and
    // resolved here or not activated at all.
    let mut probe = state.clone();
    let mut probe_events = Vec::new();
    if !matches!(
        life_costs::pay_life_as_cast_or_activation_cost_for(
            &mut probe,
            player,
            amount,
            LifeCostPurpose::ManaAbility,
            &mut probe_events,
        ),
        PayLifeCostResult::Paid { .. }
    ) {
        return Err(EngineError::ActionNotAllowed(
            "That life payment can't be completed immediately".to_string(),
        ));
    }
    drop(probe);

    // CR 118.1 + CR 119.4: pay the cost.
    match life_costs::pay_life_as_cast_or_activation_cost_for(
        state,
        player,
        amount,
        LifeCostPurpose::ManaAbility,
        events,
    ) {
        PayLifeCostResult::Paid { .. } => {}
        _ => {
            return Err(EngineError::ActionNotAllowed(
                "That life payment can't be completed immediately".to_string(),
            ))
        }
    }

    // CR 605.3b + CR 106.4: the ability resolves immediately, adding its mana.
    let resolved =
        ResolvedAbility::new((*definition.effect).clone(), Vec::new(), source_id, player);
    mana_effect::resolve(state, &resolved, events)
        .map_err(|error| EngineError::InvalidAction(format!("{error:?}")))
}

/// An engine-authored player-mana-ability announcement for the Priority
/// preflight (CR 605.3a: activatable whenever the player has priority).
pub(in crate::game) struct PriorityPlayerManaAbilityAnnouncement {
    ability: PlayerManaAbilityRef,
}

impl PriorityPlayerManaAbilityAnnouncement {
    pub(in crate::game) fn ability(
        &self,
        _access: &crate::game::engine::PriorityAnnouncementFacadeAccess,
    ) -> PlayerManaAbilityRef {
        self.ability
    }
}

/// Enumerates the Priority holder's activatable granted mana abilities as
/// opaque reducer primers.
pub(in crate::game) fn priority_player_mana_ability_announcements(
    state: &GameState,
    principal: &crate::game::engine::PriorityPrincipal,
) -> Vec<PriorityPlayerManaAbilityAnnouncement> {
    activatable_player_mana_abilities(state, principal.semantic_holder())
        .into_iter()
        .map(|ability| PriorityPlayerManaAbilityAnnouncement { ability })
        .collect()
}
