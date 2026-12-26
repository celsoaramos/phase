//! Older MagicFinder "jogada ruim do robô" flags, revisited on 25/12/2026.
//!
//! - d9e2c5a6: Spawning Pit ("Sacrifice a creature: Put a charge counter on ~.") fed the
//!   robot's own animated lands in the opponent's upkeep, with eleven counters banked.
//!   The counters only pay the Pit's other activation, so waiting costs nothing.
//! - 1e9bd33a: the same Pit fed Omnath, Locus of Rage, the robot's commander and only
//!   creature, for 3 damage to a Spider token.
//! - 7871705e: Lava Dart on Elves of Llanowar with Priest of Titania, five times the
//!   mana, a legal target that dies to it just the same.
//! - e74c7277: Mind Stone cast with the mana of a castable four-drop.
//!
//! All reject only on proof and keep the action otherwise (fail open).

use engine::ai_support::current_target_selection_targets;
use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::mana_abilities::is_mana_source_ability;
use engine::game::players;
use engine::game::quantity::try_resolve_quantity_in_source_context;
use engine::types::ability::{
    AbilityCost, AbilityDefinition, Effect, ManaProduction, QuantityExpr, TargetFilter, TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::{CoreType, Supertype};
use engine::types::counter::{CounterMatch, CounterType};
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

use super::mf_flags_1116::reads_leaving;
use super::GateDecision;
use crate::policies::context::PolicyContext;

/// Mana value from which a creature is worth more than a turn's delay of a mana rock.
const REAL_BODY_MANA_VALUE: u32 = 4;

/// The counter of a "Sacrifice a <permanent>: Put a counter on ~" with nothing else.
fn banked_counter(ability: &AbilityDefinition) -> Option<(&TargetFilter, &CounterType)> {
    let Some(AbilityCost::Sacrifice(cost)) = &ability.cost else {
        return None;
    };
    let Effect::PutCounter {
        counter_type,
        target: TargetFilter::SelfRef,
        ..
    } = ability.effect.as_ref()
    else {
        return None;
    };
    (!matches!(cost.target, TargetFilter::SelfRef)
        && cost.requirement.fixed_count() == Some(1)
        && ability.sub_ability.is_none()
        && ability.else_ability.is_none()
        && ability.condition.is_none()
        && ability.activation_restrictions.is_empty())
    .then_some((&cost.target, counter_type))
}

/// The cost removes counters of `kind` from the source itself.
fn spends(cost: &AbilityCost, kind: &CounterType) -> bool {
    match cost {
        AbilityCost::RemoveCounter {
            counter_type: CounterMatch::OfType(spent),
            target: None,
            ..
        } => spent == kind,
        AbilityCost::Composite { costs } => costs.iter().any(|cost| spends(cost, kind)),
        _ => false,
    }
}

/// `source` reads its `kind` counters only to pay for its own unrestricted activations:
/// counters put on it in response, or in combat, do exactly the same work.
fn only_a_currency(source: &GameObject, bank_index: usize, kind: &CounterType) -> bool {
    !source.card_types.core_types.contains(&CoreType::Creature)
        && source.trigger_definitions.iter_unchecked().next().is_none()
        && source.static_definitions.iter_unchecked().next().is_none()
        && source
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_none()
        && source.abilities.len() > 1
        && source.abilities.iter().enumerate().all(|(index, ability)| {
            index == bank_index
                || (ability.activation_restrictions.is_empty()
                    && ability.cost.as_ref().is_some_and(|cost| spends(cost, kind)))
        })
}

/// `ActivateAbility` that trades a permanent for a counter with an empty stack and no
/// combat: either nothing rewards the departure, or the robot's commander is all it has
/// to give up and its own trigger is worth less than the body.
pub(super) fn assess_sacrifice_for_currency(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !ctx.state.stack.is_empty()
        || ctx.state.combat.is_some()
    {
        return None;
    }
    let source = ctx.state.objects.get(source_id)?;
    let (fodder, kind) = banked_counter(source.abilities.get(*ability_index)?)?;
    if !only_a_currency(source, *ability_index, kind) {
        return None;
    }
    let rewarded = rewarding_sources(ctx.state, ctx.ai_player);
    if rewarded.is_empty() {
        return Some(GateDecision::Reject);
    }
    let filter_ctx = FilterContext::from_source(ctx.state, source.id);
    let payers: Vec<_> = ctx
        .state
        .battlefield
        .iter()
        .filter_map(|id| ctx.state.objects.get(id))
        .filter(|object| {
            object.controller == ctx.ai_player
                && matches_target_filter(ctx.state, object.id, fodder, &filter_ctx)
        })
        .collect();
    let [commander] = payers[..] else {
        return None;
    };
    (commander.is_commander
        && commander.owner == ctx.ai_player
        && rewarded.iter().all(|(reward, effect)| {
            reward.id == commander.id && deals_less_than_the_body(ctx, commander, effect)
        }))
    .then_some(GateDecision::Reject)
}

/// Everything the robot controls that triggers on a permanent leaving, with its effect.
fn rewarding_sources(
    state: &GameState,
    player: PlayerId,
) -> Vec<(&GameObject, Option<&AbilityDefinition>)> {
    battlefield_active_triggers(state)
        .filter(|(source, active)| {
            source.controller == player
                && reads_leaving(&active.definition.mode)
                && active.definition.destination != Some(Zone::Battlefield)
        })
        .map(|(source, active)| (source, active.definition.execute.as_deref()))
        .collect()
}

/// Fixed damage no bigger than one attack of the commander, and lethal to no opponent.
fn deals_less_than_the_body(
    ctx: &PolicyContext<'_>,
    commander: &GameObject,
    execute: &Option<&AbilityDefinition>,
) -> bool {
    execute.is_some_and(|execute| {
        execute.sub_ability.is_none()
            && matches!(
                execute.effect.as_ref(),
                Effect::DealDamage { amount: QuantityExpr::Fixed { value }, .. }
                    if commander.power.is_some_and(|power| *value <= power)
                        && ctx.state.players.iter().all(|player| {
                            !players::is_opponent(ctx.state, ctx.ai_player, player.id)
                                || player.life > *value
                        })
            )
    })
}

/// Mana one activation of the creature's or rock's only ability makes; `None` when the
/// permanent has any other text, so that nothing but the mana is being compared.
fn mana_from_its_only_text(state: &GameState, object: &GameObject) -> Option<i32> {
    let [ability] = &object.abilities[..] else {
        return None;
    };
    if !matches!(ability.cost, Some(AbilityCost::Tap))
        || object.trigger_definitions.iter_unchecked().next().is_some()
        || object.static_definitions.iter_unchecked().next().is_some()
        || object
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_some()
    {
        return None;
    }
    mana_made(state, object, ability)
}

fn mana_made(state: &GameState, object: &GameObject, ability: &AbilityDefinition) -> Option<i32> {
    let Effect::Mana { produced, .. } = ability.effect.as_ref() else {
        return None;
    };
    match produced {
        ManaProduction::Fixed { colors, .. } => i32::try_from(colors.len()).ok(),
        ManaProduction::Colorless { count }
        | ManaProduction::AnyOneColor { count, .. }
        | ManaProduction::AnyCombination { count, .. } => {
            try_resolve_quantity_in_source_context(state, count, object.controller, object.id)
        }
        _ => None,
    }
}

/// `ChooseTarget` of fixed damage or a destroy on a mana creature while another legal
/// target of the same player dies to it too, has the same body and makes more mana.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    if ctx.state.combat.is_some() {
        return false;
    }
    let creature = |target: &TargetRef| {
        let TargetRef::Object(id) = target else {
            return None;
        };
        ctx.state.objects.get(id).filter(|object| {
            object.zone == Zone::Battlefield
                && object.card_types.core_types.as_slice() == [CoreType::Creature]
                && object.counters.is_empty()
                && object.attachments.is_empty()
                && players::is_opponent(ctx.state, ctx.ai_player, object.controller)
        })
    };
    let Some(worse) = creature(target) else {
        return false;
    };
    let effects = ctx.effects();
    let [effect] = effects[..] else {
        return false;
    };
    let dies = |object: &GameObject| {
        super::can_be_destroyed(object)
            && match effect {
                Effect::Destroy { .. } => true,
                Effect::DealDamage {
                    amount: QuantityExpr::Fixed { value },
                    ..
                } => object
                    .toughness
                    .is_some_and(|toughness| toughness - object.damage_marked as i32 <= *value),
                _ => false,
            }
    };
    let Some(mana) = mana_from_its_only_text(ctx.state, worse) else {
        return false;
    };
    dies(worse)
        && current_target_selection_targets(ctx.state).is_some_and(|legal| {
            legal.iter().any(|other| {
                creature(other).is_some_and(|better| {
                    better.id != worse.id
                        && better.controller == worse.controller
                        && dies(better)
                        && better.power >= worse.power
                        && better.toughness >= worse.toughness
                        && worse.keywords.iter().all(|k| better.keywords.contains(k))
                        && mana_from_its_only_text(ctx.state, better)
                            .is_some_and(|other_mana| other_mana > mana)
                })
            })
        })
}

/// `CastSpell` of a mana rock in the robot's main phase whose cost leaves a castable
/// creature of mana value 4 or more uncastable. The rock is offered again after it.
pub(super) fn assess_rock_before_the_big_creature(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let state = ctx.state;
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !state.stack.is_empty()
        || state.active_player != ctx.ai_player
        || !matches!(state.phase, Phase::PreCombatMain | Phase::PostCombatMain)
    {
        return None;
    }
    let rock = state.objects.get(object_id)?;
    if rock.zone != Zone::Hand
        || rock.card_types.core_types.as_slice() != [CoreType::Artifact]
        || rock.trigger_definitions.iter_unchecked().next().is_some()
        || rock.static_definitions.iter_unchecked().next().is_some()
        || super::mf_flags_1124::controls_cast_trigger(state, ctx.ai_player)
    {
        return None;
    }
    let returned = rock
        .abilities
        .iter()
        .filter(|ability| {
            matches!(ability.cost, Some(AbilityCost::Tap)) && is_mana_source_ability(ability)
        })
        .filter_map(|ability| mana_made(state, rock, ability))
        .max()
        .and_then(|mana| u32::try_from(mana).ok())?;
    let rock_cost = rock.mana_cost.mana_value();
    // A rock that pays for itself never keeps anything uncast.
    if returned >= rock_cost {
        return None;
    }
    let left =
        crate::zone_eval::available_mana(state, ctx.ai_player).saturating_sub(rock_cost - returned);
    ctx.decision
        .candidates
        .iter()
        .any(|candidate| {
            let GameAction::CastSpell { object_id, .. } = &candidate.action else {
                return false;
            };
            state.objects.get(object_id).is_some_and(|spell| {
                let cost = spell.mana_cost.mana_value();
                spell.zone == Zone::Hand
                    && spell.card_types.core_types.contains(&CoreType::Creature)
                    && !super::mana_cost_has_x(&spell.mana_cost)
                    && cost >= REAL_BODY_MANA_VALUE
                    && cost > left
                    && !already_in_play(state, ctx.ai_player, spell)
            })
        })
        .then_some(GateDecision::Reject)
}

/// CR 704.5j: a second copy of a legendary permanent only replaces the first.
fn already_in_play(state: &GameState, player: PlayerId, spell: &GameObject) -> bool {
    spell.card_types.supertypes.contains(&Supertype::Legendary)
        && state.battlefield.iter().any(|id| {
            state
                .objects
                .get(id)
                .is_some_and(|object| object.controller == player && object.name == spell.name)
        })
}
