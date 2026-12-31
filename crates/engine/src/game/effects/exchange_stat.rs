use crate::game::text_substitution::current_rules_text;
use crate::types::ability::{
    ContinuousModification, Duration, Effect, EffectError, EffectKind, ExchangedQuality, PtStat,
    ResolvedAbility, TargetFilter, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

/// CR 701.12g + CR 701.12h: exchange a power or toughness value, or the text
/// boxes, of two creatures ("exchange its power and the power of target creature
/// it's blocking" — Serene Master; "exchange the text boxes of those creatures" —
/// Exchange of Words).
///
/// Each value becomes equal to the previous value of the other, so both are
/// read before either changes. Each creature then gets a continuous effect (layer
/// 7b for a stat, CR 613.4b; layer 3 for the text, CR 613.1c) setting it to the
/// other's previous value, lasting
/// for the ability's duration ("until end of combat"), indefinitely without
/// one. CR 701.12a: if the entire exchange can't be completed — either creature
/// is gone or has no such value — no part of it occurs.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::ExchangeStat {
        target,
        other,
        quality,
    } = &ability.effect
    else {
        return Ok(());
    };
    let kind = EffectKind::from(&ability.effect);

    let target = if target.is_context_ref() {
        exchanged_object(state, ability, target)
    } else {
        ability
            .live_object_targets(state)
            .iter()
            .find_map(|target| match target {
                TargetRef::Object(id) => Some(*id),
                TargetRef::Player(_) => None,
            })
    };
    let other = exchanged_object(state, ability, other);

    // CR 701.12a: read both previous values before either changes.
    let pair = target
        .zip(other)
        .filter(|(first, second)| first != second)
        .and_then(|(first, second)| {
            Some((
                (first, exchanged_value(state, first, *quality)?),
                (second, exchanged_value(state, second, *quality)?),
            ))
        });
    if let Some(((first, first_value), (second, second_value))) = pair {
        let duration = ability.duration.clone().unwrap_or(Duration::Permanent);
        for (id, modification) in [(first, second_value), (second, first_value)] {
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

/// The creature an anaphor names: the ability's source ("its"), one chosen earlier
/// ("those creatures"), or one from the trigger event.
fn exchanged_object(
    state: &GameState,
    ability: &ResolvedAbility,
    filter: &TargetFilter,
) -> Option<ObjectId> {
    crate::game::targeting::resolved_object_ids_for_filter(state, ability, filter)
        .first()
        .copied()
}

/// The effect that gives a creature the current value `id` has; `None` when the
/// object is gone, off the battlefield, or has no such value.
fn exchanged_value(
    state: &GameState,
    id: ObjectId,
    quality: ExchangedQuality,
) -> Option<ContinuousModification> {
    let object = state
        .objects
        .get(&id)
        .filter(|object| object.zone == Zone::Battlefield && !object.is_phased_out_permanent())?;
    match quality {
        ExchangedQuality::Stat(PtStat::Power) => object
            .power
            .map(|value| ContinuousModification::SetPower { value }),
        ExchangedQuality::Stat(PtStat::Toughness) => object
            .toughness
            .map(|value| ContinuousModification::SetToughness { value }),
        // CR 701.12g: a total is not one value a creature has.
        ExchangedQuality::Stat(PtStat::TotalPowerToughness) => None,
        ExchangedQuality::TextBox => {
            current_rules_text(state, id).map(|text| ContinuousModification::SetRulesText {
                text: Box::new(text),
            })
        }
    }
}
