//! CR 106.12b + CR 614.1a: "If you tap a land for mana, it produces [one] mana of a color of your
//! choice instead of any other type [and amount]." (Harvest Mage, Pulse of Llanowar)
//!
//! The color is chosen as the mana ability resolves, and the lands "could produce" every color
//! meanwhile (CR 106.7), so the replacement is read off the lands' tap abilities themselves, as
//! the layer pass derives them: each produces mana of any one color while it applies.

use std::sync::Arc;

use crate::game::filter::{matches_target_filter, FilterContext};
use crate::types::ability::{
    Effect, ManaContribution, ManaModification, ManaProduction, QuantityExpr,
    ReplacementDefinition, TargetFilter,
};
use crate::types::card_type::CoreType;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;
use crate::types::mana::ManaColor;
use crate::types::player::PlayerId;

/// `Some(true)` when the whole production becomes one mana, `Some(false)` when it keeps its amount.
pub(crate) fn lets_choose_color(definition: &ReplacementDefinition) -> Option<bool> {
    match definition.mana_modification {
        Some(ManaModification::ColorOfYourChoice { single }) => Some(single),
        _ => None,
    }
}

/// CR 613.1f: rewrite the tap-for-mana abilities of the lands among `permanents` that such a
/// replacement reaches.
pub(crate) fn apply(state: &mut GameState, permanents: &[ObjectId]) {
    let lands: Vec<ObjectId> = permanents
        .iter()
        .copied()
        .filter(|id| {
            state
                .objects
                .get(id)
                .is_some_and(|object| object.card_types.core_types.contains(&CoreType::Land))
        })
        .collect();
    if lands.is_empty() {
        return;
    }
    let standing = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|source| !source.is_phased_out())
        .flat_map(|source| {
            source
                .replacement_definitions
                .iter_all()
                .filter_map(|definition| {
                    Some((
                        lets_choose_color(definition)?,
                        definition.valid_card.clone(),
                        source.id,
                        source.controller,
                    ))
                })
        });
    let floating = state
        .pending_damage_replacements
        .iter()
        .filter(|definition| !definition.is_consumed)
        .filter_map(|definition| {
            Some((
                lets_choose_color(definition)?,
                definition.valid_card.clone(),
                definition.source_object.unwrap_or(ObjectId(0)),
                definition.source_controller?,
            ))
        });
    let rewrites: Vec<(bool, Option<TargetFilter>, ObjectId, PlayerId)> =
        standing.chain(floating).collect();
    for (single, filter, source, controller) in rewrites {
        let context = FilterContext::from_source_with_controller(source, controller);
        for &land in &lands {
            if filter
                .as_ref()
                .is_some_and(|filter| !matches_target_filter(state, land, filter, &context))
            {
                continue;
            }
            if let Some(object) = state.objects.get_mut(&land) {
                for ability in Arc::make_mut(&mut object.abilities).iter_mut() {
                    if !crate::game::mana_sources::has_tap_component(&ability.cost) {
                        continue;
                    }
                    if let Effect::Mana { produced, .. } = ability.effect.as_mut() {
                        let count = if single {
                            QuantityExpr::Fixed { value: 1 }
                        } else {
                            amount(produced)
                        };
                        *produced = ManaProduction::AnyOneColor {
                            count,
                            color_options: ManaColor::ALL.to_vec(),
                            contribution: ManaContribution::Base,
                        };
                    }
                }
            }
        }
    }
}

/// How much mana `produced` adds.
fn amount(produced: &ManaProduction) -> QuantityExpr {
    let fixed = |value: usize| QuantityExpr::Fixed {
        value: i32::try_from(value).unwrap_or(i32::MAX),
    };
    match produced {
        ManaProduction::Fixed { colors, .. } => fixed(colors.len()),
        ManaProduction::Mixed {
            colorless_count,
            colors,
            ..
        } => fixed(*colorless_count as usize + colors.len()),
        ManaProduction::ChoiceAmongCombinations { options } => {
            fixed(options.iter().map(Vec::len).max().unwrap_or(1))
        }
        other => {
            let mut count = None;
            other.for_each_quantity_expr(&mut |expr| count = Some(expr.clone()));
            count.unwrap_or(QuantityExpr::Fixed { value: 1 })
        }
    }
}
