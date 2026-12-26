//! A cheap upper bound on the mana a player's untapped permanents could add
//! during one payment.
//!
//! The exact producer -> filter-land witness in `casting` runs the reducer once
//! per ordered pair of sources. On a board with several filter lands or Signets
//! that is hundreds of state clones, spent mostly on spells that cost more mana
//! than the whole board makes. [`ManaReach`] rules those spells out first.
//!
//! The bound is only ever used to answer "certainly not". Any source, trigger or
//! replacement outside the whitelisted shapes makes it unavailable, and the
//! caller falls back to the exact walk.
//!
//! [`dedupe_interchangeable`] shortens the walk itself: identical lands start
//! and continue identical routes, so one of each is enough.

use std::sync::Arc;

use crate::types::ability::{
    is_mana_ability, produces_mana_on_activation, AbilityCost, AbilityDefinition, Effect,
    ManaContribution, ManaProduction, QuantityExpr,
};
use crate::types::card_type::CoreType;
use crate::types::game_state::GameState;
use crate::types::mana::{ManaColor, ManaCost, ManaSourceSelection, ManaType};
use crate::types::player::PlayerId;
use crate::types::replacements::ReplacementEvent;
use crate::types::triggers::trigger_mode_observes_mana_event;
use crate::types::zones::Zone;

use super::casting::minimum_mana_units;
use super::game_object::GameObject;
use super::mana_payment::land_subtype_to_mana_type;
use super::mana_sources::mana_color_to_type;

/// Slot order of [`ManaReach::by_type`].
const MANA_TYPES: [ManaType; 6] = [
    ManaType::White,
    ManaType::Blue,
    ManaType::Black,
    ManaType::Red,
    ManaType::Green,
    ManaType::Colorless,
];

/// Upper bound of the mana a player could add with the sources in play, without
/// the mana already in the pool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct ManaReach {
    /// Units in total, net of each source's own mana cost.
    pub(crate) total: u32,
    /// Units of each type, in [`MANA_TYPES`] order. Gross: a source that costs
    /// mana is credited with everything it adds.
    by_type: [u32; 6],
}

impl ManaReach {
    pub(crate) fn of_type(&self, mana_type: ManaType) -> u32 {
        MANA_TYPES
            .iter()
            .position(|candidate| *candidate == mana_type)
            .map_or(0, |slot| self.by_type[slot])
    }

    /// The bound for `player` in `state`, whose layers must be flushed. `None`
    /// when some source can't be bounded by one tap of a fixed amount.
    pub(crate) fn compute(state: &GameState, player: PlayerId) -> Option<Self> {
        if mana_production_can_be_amplified(state) || has_off_battlefield_source(state, player) {
            return None;
        }
        let mut reach = Self::default();
        for object in state
            .battlefield
            .iter()
            .filter_map(|id| state.objects.get(id))
            .filter(|object| object.controller == player)
        {
            let source = source_reach(object)?;
            // CR 107.5: every bounded ability has {T} in its cost, so a tapped
            // permanent adds nothing and an untapped one is activated once.
            if object.tapped {
                continue;
            }
            reach.total = reach.total.saturating_add(source.total);
            for (sum, units) in reach.by_type.iter_mut().zip(source.by_type) {
                *sum = sum.saturating_add(units);
            }
        }
        Some(reach)
    }
}

/// Keeps one of each group of selections that differ only in which of two
/// interchangeable permanents they tap: a route through one Island leaves the
/// same mana, and the same sources, as a route through the next.
pub(super) fn dedupe_interchangeable(
    state: &GameState,
    selections: Vec<ManaSourceSelection>,
) -> Vec<ManaSourceSelection> {
    let mut kept: Vec<ManaSourceSelection> = Vec::with_capacity(selections.len());
    for selection in selections {
        if !kept
            .iter()
            .any(|other| selections_are_interchangeable(state, other, &selection))
        {
            kept.push(selection);
        }
    }
    kept
}

fn selections_are_interchangeable(
    state: &GameState,
    a: &ManaSourceSelection,
    b: &ManaSourceSelection,
) -> bool {
    a.ability_index == b.ability_index
        && a.mana_type == b.mana_type
        && a.output == b.output
        && a.atomic_combination == b.atomic_combination
        && a.restrictions == b.restrictions
        && a.penalty == b.penalty
        && a.taps_for_mana == b.taps_for_mana
        && state
            .objects
            .get(&a.source.object_id)
            .zip(state.objects.get(&b.source.object_id))
            .is_some_and(|(a, b)| permanents_are_interchangeable(a, b))
}

/// Whether tapping `a` or `b` for mana leaves boards that differ only in which
/// of the two is tapped, for the question "can this cost still be paid". A
/// permanent with anything attached, or with a trigger, static or replacement
/// of its own, is never interchangeable.
fn permanents_are_interchangeable(a: &GameObject, b: &GameObject) -> bool {
    let plain = |object: &GameObject| {
        object.attached_to.is_none()
            && object.attachments.is_empty()
            && object.paired_with.is_none()
            && object.trigger_definitions.iter_all().next().is_none()
            && object.replacement_definitions.iter_all().next().is_none()
            && object.static_definitions.iter_all().next().is_none()
    };
    plain(a)
        && plain(b)
        && a.name == b.name
        && a.owner == b.owner
        && a.controller == b.controller
        && a.zone == b.zone
        && a.tapped == b.tapped
        && a.face_down == b.face_down
        && a.summoning_sick == b.summoning_sick
        && a.is_token == b.is_token
        && a.power == b.power
        && a.toughness == b.toughness
        && a.counters == b.counters
        && a.card_types == b.card_types
        && a.color == b.color
        && a.keywords == b.keywords
        && a.chosen_attributes == b.chosen_attributes
        && (Arc::ptr_eq(&a.abilities, &b.abilities) || a.abilities == b.abilities)
}

/// CR 605.1b + CR 106.12b: whether a triggered mana ability or a replacement
/// effect could add mana beyond what the tapped source's own ability adds. A
/// delayed trigger counts without a look at its condition.
fn mana_production_can_be_amplified(state: &GameState) -> bool {
    !state.delayed_triggers.is_empty()
        || !state.pending_damage_replacements.is_empty()
        || state
            .battlefield
            .iter()
            .chain(state.command_zone.iter())
            .filter_map(|id| state.objects.get(id))
            .any(|object| {
                object
                    .trigger_definitions
                    .iter_all()
                    .any(|entry| trigger_mode_observes_mana_event(&entry.definition.mode))
                    || object
                        .replacement_definitions
                        .iter_all()
                        .any(|replacement| replacement.event == ReplacementEvent::ProduceMana)
            })
}

/// Whether `player` has a card outside the battlefield with a mana ability that
/// works there (Simian Spirit Guide in hand).
fn has_off_battlefield_source(state: &GameState, player: PlayerId) -> bool {
    state.objects.values().any(|object| {
        object.owner == player
            && !matches!(object.zone, Zone::Battlefield | Zone::Library)
            && object.abilities.iter().any(|ability| {
                ability
                    .activation_zone
                    .is_some_and(|zone| zone != Zone::Battlefield)
                    && adds_mana(ability)
            })
    })
}

fn adds_mana(ability: &AbilityDefinition) -> bool {
    is_mana_ability(ability) || produces_mana_on_activation(ability)
}

/// The best one activation of `object` can do on each axis: its abilities are
/// alternatives, because each of them taps it.
fn source_reach(object: &GameObject) -> Option<ManaReach> {
    let mut best = ManaReach::default();
    // CR 305.6: a basic land type carries its own "{T}: Add" ability.
    if object.card_types.core_types.contains(&CoreType::Land) {
        for mana_type in object
            .card_types
            .subtypes
            .iter()
            .filter_map(|subtype| land_subtype_to_mana_type(subtype))
        {
            best.total = best.total.max(1);
            credit(&mut best.by_type, mana_type, 1);
        }
    }
    for ability in object.abilities.iter().filter(|ability| adds_mana(ability)) {
        let ability = ability_reach(ability)?;
        best.total = best.total.max(ability.total);
        for (mana_type, units) in MANA_TYPES.into_iter().zip(ability.by_type) {
            credit(&mut best.by_type, mana_type, units);
        }
    }
    Some(best)
}

fn credit(by_type: &mut [u32; 6], mana_type: ManaType, units: u32) {
    if let Some(slot) = MANA_TYPES.iter().position(|m| *m == mana_type) {
        by_type[slot] = by_type[slot].max(units);
    }
}

/// What one activation of `ability` adds at most, or `None` when the ability is
/// not a single tap for a fixed amount.
fn ability_reach(ability: &AbilityDefinition) -> Option<ManaReach> {
    if ability.sub_ability.as_deref().is_some_and(|sub| !is_inert_rider(sub))
        || ability.else_ability.is_some()
        || ability.repeat_for.is_some()
        || ability.repeat_until.is_some()
        || ability.modal.is_some()
        || !ability.mode_abilities.is_empty()
        || ability.player_scope.is_some()
        // CR 601.2f: "costs {N} less for each …" would shrink the mana cost the
        // net total subtracts.
        || ability.cost_reduction.is_some()
    {
        return None;
    }
    let mana_cost = tap_ability_mana_cost(ability.cost.as_ref()?)?;
    let Effect::Mana {
        produced,
        target: None,
        ..
    } = &*ability.effect
    else {
        return None;
    };
    let by_type = production_by_type(produced)?;
    let gross = production_total(produced)?;
    Some(ManaReach {
        total: gross.saturating_sub(mana_cost),
        by_type,
    })
}

/// A follow-up instruction that neither adds mana nor changes what other
/// sources can add (the painland's damage).
fn is_inert_rider(rider: &AbilityDefinition) -> bool {
    matches!(
        &*rider.effect,
        Effect::DealDamage { .. } | Effect::LoseLife { .. } | Effect::GainLife { .. }
    ) && rider.sub_ability.is_none()
        && rider.else_ability.is_none()
}

/// CR 107.5 + CR 605.1a: the mana part of a cost that includes {T}, counting
/// only symbols that must be paid with mana. `None` for a cost without {T} or
/// with a part that could repeat the ability or feed another source.
fn tap_ability_mana_cost(cost: &AbilityCost) -> Option<u32> {
    fn walk(cost: &AbilityCost, taps: &mut bool, mana: &mut u32) -> Option<()> {
        match cost {
            AbilityCost::Tap => *taps = true,
            AbilityCost::Mana {
                cost: ManaCost::Cost { shards, generic },
            } => {
                *mana = mana
                    .saturating_add(*generic)
                    .saturating_add(shards.iter().copied().map(minimum_mana_units).sum());
            }
            AbilityCost::PayLife { .. } | AbilityCost::RemoveCounter { .. } => {}
            AbilityCost::Composite { costs } => {
                for cost in costs {
                    walk(cost, taps, mana)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
    let (mut taps, mut mana) = (false, 0);
    walk(cost, &mut taps, &mut mana)?;
    taps.then_some(mana)
}

fn fixed(count: &QuantityExpr) -> Option<u32> {
    match count {
        QuantityExpr::Fixed { value } => Some((*value).max(0) as u32),
        _ => None,
    }
}

fn production_total(produced: &ManaProduction) -> Option<u32> {
    match produced {
        ManaProduction::Fixed {
            colors,
            contribution: ManaContribution::Base,
        } => Some(colors.len() as u32),
        ManaProduction::Mixed {
            colorless_count,
            colors,
        } => Some(colorless_count.saturating_add(colors.len() as u32)),
        ManaProduction::Colorless { count }
        | ManaProduction::AnyCombination { count, .. }
        | ManaProduction::AnyProduceableBy { count, .. }
        | ManaProduction::AnyOneColor {
            count,
            contribution: ManaContribution::Base,
            ..
        }
        | ManaProduction::ChosenColor {
            count,
            contribution: ManaContribution::Base,
            ..
        }
        | ManaProduction::AnyInCommandersColorIdentity {
            count,
            contribution: ManaContribution::Base,
            ..
        } => fixed(count),
        ManaProduction::ChoiceAmongCombinations { options } => {
            options.iter().map(|option| option.len() as u32).max()
        }
        _ => None,
    }
}

/// Units of each type, assuming every type when the production doesn't name its
/// options (Reflecting Pool, a chosen color).
fn production_by_type(produced: &ManaProduction) -> Option<[u32; 6]> {
    let total = production_total(produced)?;
    let mut by_type = [0; 6];
    let mut add_colors = |colors: &[ManaColor]| {
        for mana_type in MANA_TYPES {
            let units = colors
                .iter()
                .filter(|color| mana_color_to_type(color) == mana_type)
                .count() as u32;
            credit(&mut by_type, mana_type, units);
        }
    };
    match produced {
        ManaProduction::Fixed { colors, .. } => add_colors(colors),
        ManaProduction::Mixed {
            colorless_count,
            colors,
        } => {
            add_colors(colors);
            credit(&mut by_type, ManaType::Colorless, *colorless_count);
        }
        ManaProduction::ChoiceAmongCombinations { options } => {
            options.iter().for_each(|option| add_colors(option));
        }
        ManaProduction::Colorless { .. } => {
            credit(&mut by_type, ManaType::Colorless, total);
        }
        ManaProduction::AnyOneColor { color_options, .. }
        | ManaProduction::AnyCombination { color_options, .. } => {
            for color in color_options {
                credit(&mut by_type, mana_color_to_type(color), total);
            }
        }
        _ => by_type = [total; 6],
    }
    Some(by_type)
}
