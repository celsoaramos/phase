//! A creature card cast face down for the mana that could have paid for it (Illusionary Mask).

use crate::types::ability::{
    AbilityDefinition, AbilityKind, Chooser, Effect, EffectError, EffectKind, FaceDownCause,
    FaceDownProfile, ResolvedAbility, SubAbilityLink, TargetFilter, TargetRef,
    ZoneChoiceCandidateSource, ZoneOwner,
};
use crate::types::card_type::CoreType;
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::mana::{ManaPool, ManaUnit};
use crate::types::zones::Zone;

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    casting: bool,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::MaskedCast,
        source_id: ability.source_id,
        subject: None,
    });
    let follow_up = if casting {
        cast_face_down(state, ability)
    } else {
        offer_choice(state, ability)
    };
    match follow_up {
        Some(next) => super::resolve_ability_chain(state, &next, events, 1),
        None => Ok(()),
    }
}

/// CR 107.3 + CR 202.1: the creature cards in hand whose mana cost the mana spent on {X} could pay,
/// whole or in part.
fn payable_creatures(state: &GameState, ability: &ResolvedAbility) -> Vec<ObjectId> {
    let mut spent = ManaPool::default();
    for color in ability
        .noted_mana_payment
        .iter()
        .flat_map(|payment| &payment.types)
    {
        spent.add(ManaUnit::new(*color, ability.source_id, false, vec![]));
    }
    state
        .players
        .iter()
        .filter(|player| player.id == ability.controller)
        .flat_map(|player| player.hand.iter().copied())
        .filter(|card| {
            state.objects.get(card).is_some_and(|card| {
                card.card_types.core_types.contains(&CoreType::Creature)
                    && crate::game::mana_payment::can_pay(&spent, &card.mana_cost)
            })
        })
        .collect()
}

/// "You may choose a creature card …" — up to one of them, then the cast.
fn offer_choice(state: &GameState, ability: &ResolvedAbility) -> Option<ResolvedAbility> {
    let filters: Vec<_> = payable_creatures(state, ability)
        .into_iter()
        .map(|id| TargetFilter::SpecificObject { id })
        .collect();
    if filters.is_empty() {
        return None;
    }
    let mut cast = AbilityDefinition::new(AbilityKind::Spell, Effect::MaskedCast { casting: true });
    cast.sub_link = SubAbilityLink::ContinuationStep;
    let mut choice = AbilityDefinition::new(
        AbilityKind::Spell,
        Effect::ChooseFromZone {
            count: 1,
            zone: Zone::Hand,
            additional_zones: Vec::new(),
            zone_owner: ZoneOwner::Controller,
            filter: Some(TargetFilter::Or { filters }),
            chooser: Chooser::Controller.into(),
            candidate_source: ZoneChoiceCandidateSource::Direct,
            reciprocal_role: None,
            gather_role: None,
            up_to: true,
            selection: Default::default(),
            constraint: None,
        },
    );
    choice.sub_ability = Some(Box::new(cast));
    Some(crate::game::ability_utils::build_resolved_from_def(
        &choice,
        ability.source_id,
        ability.controller,
    ))
}

/// CR 708.4 + CR 708.2a: the card is turned face down before it is put onto the stack, so it is
/// cast as a 2/2 creature spell with no other characteristics.
fn cast_face_down(state: &mut GameState, ability: &ResolvedAbility) -> Option<ResolvedAbility> {
    let card = ability
        .targets
        .iter()
        .rev()
        .find_map(|target| match target {
            TargetRef::Object(card) => Some(*card),
            TargetRef::Player(_) => None,
        })?;
    if state.objects.get(&card)?.zone != Zone::Hand {
        return None;
    }
    let profile = FaceDownProfile::vanilla_2_2().caused_by(FaceDownCause::Morph);
    crate::game::zone_pipeline::apply_face_down_entry_profile(state, card, &profile);
    state.objects.get_mut(&card)?.masked = true;
    let mut cast = super::cast_from_zone::offer_during_resolution(card, ability.controller, true);
    cast.optional = false;
    Some(cast)
}
