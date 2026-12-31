//! CR 508.4: an effect states that a creature is attacking (Tahngarth, First
//! Mate: "~ is attacking that player or planeswalker").
//!
//! The resolver picks the creature and the legal destinations; seating the
//! attacker and journaling it belong to `combat::enter_attacking_at_target`.
//! A creature that becomes attacking this way was never declared, so CR 508.3a
//! "whenever ~ attacks" abilities don't trigger.

use crate::game::combat::{self, AttackTarget};
use crate::types::ability::{Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::card_type::CoreType;
use crate::types::events::GameEvent;
use crate::types::game_state::{AttackTargetChoicePurpose, GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

/// CR 508.4 + CR 608.2d: resolve `Effect::BecomeAttacking`. The ability's
/// controller chooses the destination ("choose a player or planeswalker that
/// opponent is attacking"); a single legal destination is applied directly,
/// several park `WaitingFor::EntryAttackTargetChoice { purpose: EnterAttacking }`.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::BecomeAttacking {
        target,
        destination,
        attacked_by,
    } = &ability.effect
    else {
        return Err(EffectError::MissingParam(
            "BecomeAttacking target".to_string(),
        ));
    };
    let ids = super::resolved_effect_object_ids(state, ability, target);
    match ids.as_slice() {
        // CR 608.2b: an illegal target leaves nothing to make attack.
        [] => {}
        [creature] => {
            let candidates = legal_destinations(state, *creature, destination)
                .into_iter()
                .filter(|candidate| is_named_destination(state, ability, destination, *candidate))
                .filter(|candidate| {
                    attacked_by.as_ref().is_none_or(|player| {
                        is_attacked_by_matching_player(state, ability, player, *candidate)
                    })
                })
                .collect::<Vec<_>>();
            match candidates.as_slice() {
                [] => {}
                [only] => seat(state, *creature, *only),
                _ => {
                    state.waiting_for = WaitingFor::EntryAttackTargetChoice {
                        player: ability.controller,
                        object_id: *creature,
                        valid_targets: candidates,
                        purpose: AttackTargetChoicePurpose::EnterAttacking,
                    };
                }
            }
        }
        _ => {
            return Err(EffectError::InvalidParam(
                "BecomeAttacking names one creature".to_string(),
            ));
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::BecomeAttacking,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// CR 506.2 + CR 506.3 + CR 508.4: the destinations `creature` may be made to
/// attack. Only a creature on the battlefield, controlled by the attacking
/// player and not already attacking, during combat, can become attacking; a
/// battle never can (CR 506.3f, CR 506.3g). Its destinations are the defending
/// players, planeswalkers and battles legal for its controller, of `domain`'s
/// kinds.
fn legal_destinations(
    state: &GameState,
    creature: ObjectId,
    domain: &crate::types::ability::EntryAttackDestination,
) -> Vec<AttackTarget> {
    let Some(combat_state) = state.combat.as_ref() else {
        return Vec::new();
    };
    if combat_state
        .attackers
        .iter()
        .any(|info| info.object_id == creature)
    {
        return Vec::new();
    }
    let Some(object) = state.objects.get(&creature) else {
        return Vec::new();
    };
    let types = &object.card_types.core_types;
    if object.zone != Zone::Battlefield
        || !object.is_phased_in()
        || !types.contains(&CoreType::Creature)
        || types.contains(&CoreType::Battle)
        || object.controller != state.active_player
    {
        return Vec::new();
    }
    combat::valid_entry_attack_targets(state, object.controller, domain)
}

/// CR 508.6: a player is attacking a destination when they control a creature
/// attacking it. `player` names that player relative to the resolving ability
/// ("that opponent" — the triggering player).
/// CR 508.4 + CR 506.3: "it's attacking that player" — only the player the
/// destination names, read relative to the resolving ability.
fn is_named_destination(
    state: &GameState,
    ability: &ResolvedAbility,
    destination: &crate::types::ability::EntryAttackDestination,
    candidate: AttackTarget,
) -> bool {
    use crate::types::ability::{EntryAttackDestination, NamedDefenderScope};
    let names = |player_filter, id| {
        super::matches_player_scope(
            state,
            id,
            player_filter,
            ability.controller,
            ability.source_id,
        )
    };
    match (destination, candidate) {
        (EntryAttackDestination::Player { player, .. }, AttackTarget::Player(id)) => {
            names(player, id)
        }
        // CR 508.4 + CR 506.2: "that player or a planeswalker they control" also
        // offers each planeswalker the named player controls.
        (
            EntryAttackDestination::Player {
                player,
                scope: NamedDefenderScope::PlayerOrPlaneswalker,
            },
            AttackTarget::Planeswalker(walker),
        ) => state
            .objects
            .get(&walker)
            .is_some_and(|object| names(player, object.controller)),
        (EntryAttackDestination::Player { .. }, _) => false,
        _ => true,
    }
}

fn is_attacked_by_matching_player(
    state: &GameState,
    ability: &ResolvedAbility,
    player: &crate::types::ability::PlayerFilter,
    destination: AttackTarget,
) -> bool {
    state.combat.as_ref().is_some_and(|combat_state| {
        combat_state.attackers.iter().any(|info| {
            info.attack_target == destination
                && combat::is_attacker_in_play(state, info.object_id)
                && state.objects.get(&info.object_id).is_some_and(|attacker| {
                    super::matches_player_scope(
                        state,
                        attacker.controller,
                        player,
                        ability.controller,
                        ability.source_id,
                    )
                })
        })
    })
}

/// CR 508.4 + CR 508.4b: seat `creature` attacking `destination` if it is
/// still a legal one for its controller.
fn seat(state: &mut GameState, creature: ObjectId, destination: AttackTarget) {
    let Some(controller) = state.objects.get(&creature).map(|object| object.controller) else {
        return;
    };
    if let Some(defending_player) =
        combat::entry_attack_target_defender(state, controller, destination)
    {
        combat::enter_attacking_at_target(state, creature, defending_player, destination);
    }
}
