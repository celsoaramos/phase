use crate::types::ability::{
    ContinuousModification, Duration, Effect, EffectError, EffectKind, PtStat, ResolvedAbility,
    TargetFilter, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

/// CR 701.12g: exchange a power or toughness value between two creatures
/// ("exchange its power and the power of target creature it's blocking" —
/// Serene Master).
///
/// Each value becomes equal to the previous value of the other, so both are
/// read before either changes. Each creature then gets a layer-7b continuous
/// effect setting that stat to the other's previous value (CR 613.4b), lasting
/// for the ability's duration ("until end of combat"), indefinitely without
/// one. CR 701.12a: if the entire exchange can't be completed — either creature
/// is gone or has no such value — no part of it occurs.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::ExchangeStat { other, stat, .. } = &ability.effect else {
        return Ok(());
    };
    let kind = EffectKind::from(&ability.effect);

    let target = ability
        .live_object_targets(state)
        .iter()
        .find_map(|target| match target {
            TargetRef::Object(id) => Some(*id),
            TargetRef::Player(_) => None,
        });
    let other = exchanged_object(state, ability, other);

    // CR 701.12a: read both previous values before either changes.
    let pair = target
        .zip(other)
        .filter(|(first, second)| first != second)
        .and_then(|(first, second)| {
            Some((
                (first, stat_value(state, first, *stat)?),
                (second, stat_value(state, second, *stat)?),
            ))
        });
    if let Some(((first, first_value), (second, second_value))) = pair {
        let duration = ability.duration.clone().unwrap_or(Duration::Permanent);
        for (id, value) in [(first, second_value), (second, first_value)] {
            // CR 613.4b: the exchanged value is a characteristic-setting
            // effect in layer 7b.
            let modification = match stat {
                PtStat::Power => ContinuousModification::SetPower { value },
                PtStat::Toughness => ContinuousModification::SetToughness { value },
                PtStat::TotalPowerToughness => {
                    return Err(EffectError::InvalidParam(
                        "total power and toughness is not exchangeable as a single stat"
                            .to_string(),
                    ));
                }
            };
            state.add_transient_continuous_effect(
                ability.source_id,
                ability.controller,
                duration.clone(),
                TargetFilter::SpecificObject { id },
                vec![modification],
                None,
            );
        }
    }

    events.push(GameEvent::EffectResolved {
        kind,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// The creature named by context: `SelfRef` is the ability's source ("its"),
/// any other context reference resolves against the trigger event.
fn exchanged_object(
    state: &GameState,
    ability: &ResolvedAbility,
    other: &TargetFilter,
) -> Option<ObjectId> {
    match other {
        TargetFilter::SelfRef => Some(ability.source_id),
        _ => match crate::game::targeting::resolve_event_context_target(
            state,
            other,
            ability.source_id,
        )? {
            TargetRef::Object(id) => Some(id),
            TargetRef::Player(_) => None,
        },
    }
}

/// The current value of `stat` of a creature on the battlefield; `None` when
/// the object is gone, off the battlefield, or has no such value.
fn stat_value(state: &GameState, id: ObjectId, stat: PtStat) -> Option<i32> {
    let object = state
        .objects
        .get(&id)
        .filter(|object| object.zone == Zone::Battlefield)?;
    match stat {
        PtStat::Power => object.power,
        PtStat::Toughness => object.toughness,
        PtStat::TotalPowerToughness => None,
    }
}
