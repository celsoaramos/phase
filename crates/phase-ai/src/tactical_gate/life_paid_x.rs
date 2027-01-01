//! X paid with life (MagicFinder, 31/12/2026). `XValuePolicy` prefers the largest legal X,
//! which is right when X is spare mana and ruinous when X is the robot's own life. Measured
//! against people over nine days, Toxic Deluge ("As an additional cost, pay X life. All
//! creatures get -X/-X") took the robot from 41 to 4, 40 to 4, 32 to 4 and 30 to 4, once to
//! kill two creatures with toughness 1, and it lost every one of those games.
//!
//! CR 119.4 + CR 601.2b: the life is paid whatever the spell does, so every point past the
//! toughness (or mana value) of the last creature worth killing buys nothing. For the two
//! mass shapes the outcome of each X is computable from the board, and one X is best:
//!
//! - `PumpAll` -X/-X: a creature dies when X reaches its toughness less its damage.
//! - `DestroyAll` "with mana value X or less": a permanent dies when X reaches its mana value.
//!
//! Any other life-paid X keeps every value that leaves a safe life total. A cast whose best
//! X is not worth its life and its card is rejected too. Unrecognized shapes fail open.

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::game::quantity::resolve_quantity;
use engine::types::ability::{
    AbilityCost, AdditionalCost, Comparator, Effect, FilterProp, PtValue, TargetFilter,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::player::PlayerId;

use super::GateDecision;
use crate::eval::evaluate_creature_intrinsic;
use crate::policies::context::PolicyContext;

/// What a mass removal has to earn past the life it costs: the card and the mana.
const CARD_WORTH: f64 = 4.0;
/// Life a card-drawing or damaging X never goes below while a smaller X is legal.
const SAFE_LIFE: i32 = 8;

fn life(state: &GameState, id: PlayerId) -> i32 {
    state
        .players
        .iter()
        .find(|p| p.id == id)
        .map_or(0, |p| p.life)
}

fn cost_pays_x_life(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::PayLife { amount } => amount.contains_x(),
        AbilityCost::Composite { costs } => costs.iter().any(cost_pays_x_life),
        _ => false,
    }
}

/// The spell's X is announced for its "pay X life" and for nothing else (no {X} in its cost).
pub(super) fn spell_pays_x_life(object: &GameObject) -> bool {
    matches!(&object.additional_cost, Some(AdditionalCost::Required(cost)) if cost_pays_x_life(cost))
        && !super::mana_cost_has_x(&object.mana_cost)
}

/// What a life point is worth on the way down: little at 40, everything at 1.
fn life_price(before: i32, after: i32) -> f64 {
    (after.max(0)..before)
        .map(|left| match left {
            20.. => 0.35,
            10..=19 => 0.7,
            5..=9 => 1.5,
            _ => 4.0,
        })
        .sum()
}

/// Value of losing this permanent, for either side. Toughness well past the power is a wall:
/// it is what makes the sweep dear, not what makes the creature worth it.
fn worth(state: &GameState, object: &GameObject) -> f64 {
    if object.card_types.core_types.contains(&CoreType::Creature) {
        let power = object.power.unwrap_or(0).max(0);
        let wall = (object.toughness.unwrap_or(0) - power - 2).max(0);
        (evaluate_creature_intrinsic(state, object.id) - f64::from(wall)).max(0.5)
    } else {
        f64::from(object.mana_cost.mana_value()) + 1.0
    }
}

/// The filter without its "mana value X or less" part; `None` when it has no such part.
fn without_x_mana_value(filter: &TargetFilter) -> Option<TargetFilter> {
    match filter {
        TargetFilter::Typed(typed) => {
            let mut typed = typed.clone();
            let printed = typed.properties.len();
            typed.properties.retain(|property| {
                !matches!(property, FilterProp::Cmc { comparator: Comparator::LE, value } if value.contains_x())
            });
            (typed.properties.len() + 1 == printed).then_some(TargetFilter::Typed(typed))
        }
        TargetFilter::Or { filters } => filters
            .iter()
            .map(without_x_mana_value)
            .collect::<Option<Vec<_>>>()
            .map(|filters| TargetFilter::Or { filters }),
        _ => None,
    }
}

/// Every permanent the sweep can take and the smallest X that takes it.
fn sweep_thresholds(
    state: &GameState,
    caster: PlayerId,
    source: ObjectId,
    effect: &Effect,
) -> Option<Vec<(ObjectId, i32)>> {
    let is_minus_x = |value: &PtValue| matches!(value, PtValue::Variable(name) if name == "-X");
    let (filter, shrinks) = match effect {
        Effect::PumpAll {
            toughness, target, ..
        } if is_minus_x(toughness) => (target.clone(), true),
        Effect::DestroyAll { target, .. } => (without_x_mana_value(target)?, false),
        _ => return None,
    };
    let filter_ctx = FilterContext::from_source_with_controller(source, caster);
    Some(
        state
            .battlefield
            .iter()
            .filter_map(|id| state.objects.get(id))
            .filter(|object| matches_target_filter(state, object.id, &filter, &filter_ctx))
            .filter_map(|object| {
                if shrinks {
                    // CR 704.5f + CR 704.5g: indestructible does not save it from 0 toughness.
                    let left = object.toughness? - object.damage_marked as i32;
                    Some((object.id, left.max(0)))
                } else {
                    (!object.has_keyword(&Keyword::Indestructible))
                        .then(|| (object.id, object.mana_cost.mana_value() as i32))
                }
            })
            .collect(),
    )
}

/// The best X in `range` and what it is worth to the caster after its life is paid.
fn best_sweep_x(
    state: &GameState,
    caster: PlayerId,
    source: ObjectId,
    effect: &Effect,
    range: std::ops::RangeInclusive<i32>,
) -> Option<(i32, f64)> {
    let thresholds = sweep_thresholds(state, caster, source, effect)?;
    let life = life(state, caster);
    let value_at = |x: i32| {
        let mut value = 0.0;
        let mut surviving_power = 0;
        for (id, threshold) in &thresholds {
            let object = &state.objects[id];
            let foe = is_opponent(state, caster, object.controller);
            if *threshold <= x {
                let worth = worth(state, object);
                value += if foe { worth } else { -worth };
            } else if foe {
                surviving_power += object.power.unwrap_or(0).max(0);
            }
        }
        let after = life - x;
        // CR 104.3b: paying down to zero loses; paying into the counterattack nearly does.
        if after <= 0 {
            return f64::NEG_INFINITY;
        }
        if surviving_power >= after {
            value -= 15.0;
        }
        value - life_price(life, after)
    };
    // Only X = min and the thresholds can be best: between them more X only costs life.
    let mut steps: Vec<i32> = thresholds
        .iter()
        .map(|(_, threshold)| *threshold)
        .filter(|x| range.contains(x))
        .chain([*range.start()])
        .collect();
    steps.sort_unstable();
    steps.dedup();
    let mut best: Option<(i32, f64)> = None;
    for x in steps {
        let value = value_at(x);
        // Strict: the smaller X wins a tie.
        if best.is_none_or(|(_, current)| value > current) {
            best = Some((x, value));
        }
    }
    best
}

/// The X to announce for a spell whose X is life, `None` when this module cannot say.
/// Shared with `search::fallback_action`, whose default is the largest X.
pub(crate) fn preferred_life_x(state: &GameState) -> Option<u32> {
    let WaitingFor::ChooseXValue {
        player,
        min,
        max,
        pending_cast,
        ..
    } = &state.waiting_for
    else {
        return None;
    };
    let object = state.objects.get(&pending_cast.object_id)?;
    if !spell_pays_x_life(object) {
        return None;
    }
    let range = i32::try_from(*min).ok()?..=i32::try_from(*max).ok()?;
    let best = best_sweep_x(
        state,
        *player,
        object.id,
        &pending_cast.ability.effect,
        range,
    )
    .map(|(x, _)| x)
    .unwrap_or_else(|| (life(state, *player) - SAFE_LIFE).max(0));
    u32::try_from(best).ok().map(|x| x.clamp(*min, *max))
}

/// `ChooseX` of a spell that pays X life: the one X worth it for a sweep, and never below a
/// safe life total for anything else while a safer X is on offer.
pub(super) fn assess_life_x(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ChooseX { value } = &ctx.candidate.action else {
        return None;
    };
    let WaitingFor::ChooseXValue {
        player,
        max,
        pending_cast,
        ..
    } = &ctx.decision.waiting_for
    else {
        return None;
    };
    let preferred = preferred_life_x(ctx.state)?;
    let is_sweep = sweep_thresholds(
        ctx.state,
        *player,
        pending_cast.object_id,
        &pending_cast.ability.effect,
    )
    .is_some();
    if is_sweep {
        return (*value != preferred).then_some(GateDecision::Reject);
    }
    // Bond of Agony for the whole table is a win, not a price.
    let wins = matches!(pending_cast.ability.effect, Effect::LoseLife { .. })
        && ctx
            .state
            .players
            .iter()
            .filter(|p| !p.is_eliminated && is_opponent(ctx.state, *player, p.id))
            .all(|p| p.life <= *max as i32);
    (!wins && *value > preferred && preferred > 0).then_some(GateDecision::Reject)
}

/// `CastSpell` of a life-paid sweep whose best X is not worth the life and the card.
pub(super) fn assess_life_x_sweep(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let object = ctx.state.objects.get(object_id)?;
    if !spell_pays_x_life(object) {
        return None;
    }
    // A sweep that also feeds the robot's own death triggers is worth more than this counts.
    if super::mf_flags_1224d::rewards_a_departure(ctx.state, ctx.ai_player) {
        return None;
    }
    let effects = ctx.effects();
    let [effect] = effects.as_slice() else {
        return None;
    };
    let most = life(ctx.state, ctx.ai_player) - 1;
    let (_, value) = best_sweep_x(
        ctx.state,
        ctx.ai_player,
        *object_id,
        effect,
        0..=most.max(0),
    )?;
    (value < CARD_WORTH).then_some(GateDecision::Reject)
}

/// `ActivateAbility` that pays life only to draw (War Room: "{3}, {T}, Pay life equal to the
/// number of colors in your commander's color identity: Draw a card"), down to a life total
/// the board can take. Nine days of games: 20 to 15 to 10 to 5, all lost.
pub(super) fn assess_life_for_a_card(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let ability = ctx.effective_activated_ability()?;
    if !matches!(ability.effect.as_ref(), Effect::Draw { .. })
        || ability.sub_ability.is_some()
        || ability.else_ability.is_some()
    {
        return None;
    }
    fn life_paid(state: &GameState, cost: &AbilityCost, player: PlayerId, source: ObjectId) -> i32 {
        match cost {
            AbilityCost::PayLife { amount } if !amount.contains_x() => {
                resolve_quantity(state, amount, player, source).max(0)
            }
            AbilityCost::Composite { costs } => costs
                .iter()
                .map(|cost| life_paid(state, cost, player, source))
                .sum(),
            _ => 0,
        }
    }
    let paid = life_paid(ctx.state, ability.cost.as_ref()?, ctx.ai_player, *source_id);
    if paid == 0 {
        return None;
    }
    let opposing_power: i32 = ctx
        .state
        .battlefield
        .iter()
        .filter_map(|id| ctx.state.objects.get(id))
        .filter(|object| {
            object.card_types.core_types.contains(&CoreType::Creature)
                && is_opponent(ctx.state, ctx.ai_player, object.controller)
        })
        .map(|object| object.power.unwrap_or(0).max(0))
        .sum();
    let after = life(ctx.state, ctx.ai_player) - paid;
    (after < (paid * 3).max(SAFE_LIFE).max(opposing_power + 1)).then_some(GateDecision::Reject)
}
