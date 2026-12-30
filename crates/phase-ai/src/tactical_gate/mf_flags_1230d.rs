//! Spells spent on nothing (MagicFinder "jogada ruim do robô", 30/12/2026).
//!
//! - 70d52239: Inspiring Call ("Draw a card for each creature you control with a +1/+1
//!   counter on it. Those creatures gain indestructible…") with no creature at all.
//! - 67713d22: Savage Summoning ("The next creature spell you cast this turn…") on turn 1
//!   with its only land: no creature spell could follow.
//! - 73498fe8: Phyrexian Arena with two mana open, the third from Ashnod's Altar, whose
//!   only creature to sacrifice was Edgar Markov, the commander.
//! - 56cd2b8f: Chaos Warp aimed at Orzhov Signet with Drivnod and Bolas's Citadel legal.
//!
//! All reject only on proof; anything unrecognized keeps the action (fail open).

use engine::ai_support::current_target_selection_targets;
use engine::game::casting::can_pay_cost_after_auto_tap;
use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::game_object::GameObject;
use engine::game::mana_abilities::is_mana_ability;
use engine::game::players::is_opponent;
use engine::types::ability::{
    AbilityCost, Effect, PlayerScope, QuantityExpr, QuantityRef, TargetFilter, TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

use super::mf_flags_1224d::rewards_a_departure;
use super::{caster_has_cast_payoff, caster_has_cast_payoff_besides, GateDecision};
use crate::policies::context::PolicyContext;

/// Mana value from which a sacrificed creature counts as a real body.
const REAL_BODY_MANA_VALUE: u32 = 3;

/// The object of a `CastSpell` made with priority and an empty stack.
fn quiet_cast<'a>(ctx: &PolicyContext<'a>) -> Option<&'a GameObject> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. })
        || !ctx.state.stack.is_empty()
    {
        return None;
    }
    ctx.state.objects.get(object_id)
}

/// No permanent on the battlefield matches a filter that reads the battlefield.
fn matches_no_permanent(state: &GameState, source: ObjectId, filter: &TargetFilter) -> bool {
    let TargetFilter::Typed(typed) = filter else {
        return false;
    };
    let reads_another_zone = typed
        .properties
        .iter()
        .any(|property| matches!(property, engine::types::ability::FilterProp::InZone { .. }));
    let filter_ctx = FilterContext::from_source(state, source);
    !reads_another_zone
        && !state
            .battlefield
            .iter()
            .any(|id| matches_target_filter(state, *id, filter, &filter_ctx))
}

/// Instant or sorcery that only draws per permanent and grants to permanents, with not one
/// of those permanents on the battlefield (CR 608.2c, CR 107.1b).
pub(super) fn assess_spell_for_an_empty_group(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let spell = quiet_cast(ctx)?;
    let state = ctx.state;
    let effects = ctx.effects();
    if effects.is_empty()
        || spell.modal.is_some()
        || !spell
            .card_types
            .core_types
            .iter()
            .any(|t| matches!(t, CoreType::Instant | CoreType::Sorcery))
        || caster_has_cast_payoff(state, spell.id)
    {
        return None;
    }
    effects
        .iter()
        .all(|effect| match effect {
            Effect::Draw {
                count:
                    QuantityExpr::Ref {
                        qty: QuantityRef::ObjectCount { filter },
                    },
                ..
            } => matches_no_permanent(state, spell.id, filter),
            Effect::GenericEffect {
                static_abilities,
                target: None,
                ..
            } => {
                !static_abilities.is_empty()
                    && static_abilities.iter().all(|granted| {
                        granted
                            .affected
                            .as_ref()
                            .is_some_and(|filter| matches_no_permanent(state, spell.id, filter))
                    })
            }
            _ => false,
        })
        .then_some(GateDecision::Reject)
}

/// Both printed costs together; `None` when either has no plain mana cost.
fn combined_cost(first: &ManaCost, second: &ManaCost) -> Option<ManaCost> {
    let (
        ManaCost::Cost { shards, generic },
        ManaCost::Cost {
            shards: more,
            generic: extra,
        },
    ) = (first, second)
    else {
        return None;
    };
    Some(ManaCost::Cost {
        shards: shards.iter().chain(more).cloned().collect(),
        generic: generic + extra,
    })
}

/// Every effect modifies "the next <filter> spell you cast this turn", and the robot has no
/// such spell it could still pay for after this one (CR 601.2f, CR 601.2h).
pub(super) fn assess_next_spell_grant_without_a_spell(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let spell = quiet_cast(ctx)?;
    let state = ctx.state;
    let effects = ctx.effects();
    let mut filters = Vec::new();
    for effect in &effects {
        let Effect::GrantNextSpellAbility {
            player: PlayerScope::Controller,
            spell_filter: Some(filter),
            ..
        } = effect
        else {
            return None;
        };
        filters.push(filter);
    }
    if filters.is_empty() || spell.modal.is_some() || caster_has_cast_payoff(state, spell.id) {
        return None;
    }
    let filter_ctx = FilterContext::from_source(state, spell.id);
    let a_spell_can_follow = state.objects.values().any(|card| {
        card.owner == ctx.ai_player
            && card.id != spell.id
            && matches!(
                card.zone,
                Zone::Hand | Zone::Command | Zone::Exile | Zone::Graveyard
            )
            && (matches!(card.zone, Zone::Hand | Zone::Command)
                || !card.casting_permissions.is_empty())
            // Another cost may be cheaper than the printed one.
            && (!card.casting_options.is_empty()
                || !filters
                    .iter()
                    .all(|filter| !matches_target_filter(state, card.id, filter, &filter_ctx))
                    && combined_cost(&spell.mana_cost, &card.mana_cost).is_none_or(|cost| {
                        can_pay_cost_after_auto_tap(state, ctx.ai_player, spell.id, &cost)
                    }))
    });
    (!a_spell_can_follow).then_some(GateDecision::Reject)
}

/// What a mana ability sacrifices besides its own source (Ashnod's Altar).
fn sacrificed_for_mana(cost: &AbilityCost) -> Option<&TargetFilter> {
    match cost {
        AbilityCost::Sacrifice(sacrifice) if !matches!(sacrifice.target, TargetFilter::SelfRef) => {
            Some(&sacrifice.target)
        }
        AbilityCost::Composite { costs } => costs.iter().find_map(sacrificed_for_mana),
        _ => None,
    }
}

/// `CastSpell` the robot can pay only by sacrificing, for mana, a real creature worth more
/// than the spell itself (CR 701.21a: it does not come back).
pub(super) fn assess_spell_paid_with_a_better_body(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let spell = quiet_cast(ctx)?;
    let state = ctx.state;
    let me: PlayerId = ctx.ai_player;
    // Convoke, delve and the like pay without mana, and a cast payoff may be worth it.
    if !spell.keywords.is_empty()
        || !spell.casting_options.is_empty()
        || rewards_a_departure(state, me)
        || can_pay_cost_after_auto_tap(state, me, spell.id, &spell.mana_cost)
    {
        return None;
    }
    let mine = || {
        state
            .battlefield
            .iter()
            .filter_map(|id| state.objects.get(id))
            .filter(move |object| object.controller == me)
    };
    let mut bodies: Vec<ObjectId> = Vec::new();
    for outlet in mine() {
        for ability in outlet.abilities.iter() {
            if !is_mana_ability(ability) {
                continue;
            }
            let Some(filter) = ability.cost.as_ref().and_then(sacrificed_for_mana) else {
                continue;
            };
            let filter_ctx = FilterContext::from_source(state, outlet.id);
            for body in mine().filter(|b| matches_target_filter(state, b.id, filter, &filter_ctx)) {
                if !bodies.contains(&body.id) {
                    bodies.push(body.id);
                }
                if body.is_token
                    || body.owner != me
                    || !body.card_types.core_types.contains(&CoreType::Creature)
                    || body.effective_mana_value() < REAL_BODY_MANA_VALUE
                    || body.effective_mana_value() <= spell.effective_mana_value()
                {
                    return None;
                }
            }
        }
    }
    // The sacrificed creature has left before the spell becomes cast and sees nothing.
    let gone = match bodies.as_slice() {
        [] => return None,
        [only] => Some(*only),
        _ => None,
    };
    (!caster_has_cast_payoff_besides(state, spell.id, gone)).then_some(GateDecision::Reject)
}

/// A land or mana rock whose every ability makes mana.
fn is_mana_source(object: &GameObject) -> bool {
    !object.abilities.is_empty()
        && object.abilities.iter().all(is_mana_ability)
        && !object.card_types.core_types.contains(&CoreType::Creature)
        && (object.card_types.core_types.contains(&CoreType::Land)
            || (object.trigger_definitions.iter_unchecked().next().is_none()
                && object.static_definitions.iter_unchecked().next().is_none()))
}

/// `better` is a creature at least as big as the creature `worse`.
fn is_a_bigger_creature(better: &GameObject, worse: &GameObject) -> bool {
    let creature = |o: &GameObject| o.card_types.core_types.contains(&CoreType::Creature);
    creature(better)
        && creature(worse)
        && matches!(
            (better.power, better.toughness, worse.power, worse.toughness),
            (Some(bp), Some(bt), Some(wp), Some(wt)) if bp > wp && bt >= wt
        )
}

/// Chaos Warp: "The owner of target permanent shuffles it into their library, then reveals
/// the top card". The owner gets a random card back, so a mana source, or a creature with a
/// bigger one beside it, is a poor target while the same player has a permanent worth two or
/// more mana above it. Only outside combat, where which body fights matters more.
pub(super) fn reject_tuck_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let effects = ctx.effects();
    if ctx.state.combat.is_some()
        || !matches!(effects.first(), Some(Effect::TargetOnly { .. }))
        || !effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::ChangeZoneAll {
                    destination: Zone::Library,
                    target: TargetFilter::ParentTarget,
                    ..
                }
            )
        })
    {
        return false;
    }
    let theirs = |target: &TargetRef| match target {
        TargetRef::Object(id) => ctx.state.objects.get(id).filter(|object| {
            object.zone == Zone::Battlefield
                && is_opponent(ctx.state, ctx.ai_player, object.controller)
        }),
        _ => None,
    };
    let Some(chosen) = theirs(target) else {
        return false;
    };
    current_target_selection_targets(ctx.state).is_some_and(|legal| {
        legal.iter().filter_map(theirs).any(|other| {
            other.controller == chosen.controller
                && other.owner == other.controller
                && !other.is_token
                // CR 903.9a: a commander would go back to the command zone.
                && !other.is_commander
                && !is_mana_source(other)
                && other.effective_mana_value() >= chosen.effective_mana_value() + 2
                && (is_mana_source(chosen) || is_a_bigger_creature(other, chosen))
        })
    })
}
