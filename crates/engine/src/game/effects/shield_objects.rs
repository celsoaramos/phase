//! CR 615.1 + CR 611.2c: one prevention shield for each object the instruction describes as it
//! resolves ("target creature and each other creature that shares a color with it").

use crate::game::filter::{
    concretize_mass_population_parent_legs, matches_target_filter, FilterContext,
};
use crate::types::ability::{
    Effect, EffectError, EffectKind, ReplacementDefinition, ResolvedAbility, RuntimeHandler,
    TargetFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::replacements::ReplacementEvent;

pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::RuntimeHandled {
        handler:
            RuntimeHandler::ShieldObjects {
                amount,
                shielded,
                condition,
            },
    } = &ability.effect
    else {
        return Err(EffectError::InvalidParam(
            "Expected ShieldObjects".to_string(),
        ));
    };
    let shielded = concretize_mass_population_parent_legs(state, ability, shielded);
    let context = FilterContext::from_ability(ability);
    let described: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| matches_target_filter(state, *id, &shielded, &context))
        .collect();
    let mut shield = ReplacementDefinition::new(ReplacementEvent::DamageDone)
        .prevention_shield(*amount)
        .with_resolution_shield_expiry()
        .description("Prevent damage".to_string());
    shield.valid_card = Some(TargetFilter::SelfRef);
    shield.condition = condition.clone();
    for id in described {
        if let Some(object) = state.objects.get_mut(&id) {
            // CR 400.7: the shield is this object's, not the card's.
            let mut shield = shield.clone();
            shield.target_recipient_incarnation = Some(object.incarnation);
            object.install_resolution_replacement(shield);
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::from(&ability.effect),
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
