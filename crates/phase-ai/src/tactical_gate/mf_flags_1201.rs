//! Burn ability paid with a card from hand that only reaches the opponent's face
//! (MagicFinder "jogada ruim do robô" 2d05afc8, 30/11/2026). In the opponent's
//! upkeep the robot activated Bullseye, Death Dealer ("{3}, {T}, Sacrifice an
//! artifact or discard a nonland card: ~ deals 2 damage to any target.") with no
//! artifact to sacrifice, discarding a creature card to deal 2 damage to a
//! player at 32 life — turn after turn, until the hand was gone.
//!
//! The discard is a whole card (CR 701.9a) traded for damage that neither kills
//! a permanent nor ends the game. This gate rejects an activated ability only
//! when it can PROVE that trade: every effect is fixed `DealDamage`, every
//! payable branch of the cost discards a card, an opponent player is a legal
//! target, no opponent is at or below the damage, no legal opponent creature
//! dies to it (marked damage counted; deathtouch/wither/infect fail open), no
//! opponent planeswalker or battle is a legal target, and the robot has no
//! discard payoff (a discard trigger or madness in hand). Anything else keeps the
//! action (fail open).

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::players;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{AbilityCost, Effect, QuantityExpr, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::KeywordKind;
use engine::types::player::PlayerId;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `ActivateAbility` that discards a card to deal non-lethal damage, with the
/// opponent's face the only thing it can hurt.
pub(super) fn assess_discard_face_burn(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    let state = ctx.state;
    let source = state.objects.get(source_id)?;
    let ability = source.abilities.get(*ability_index)?;
    let cost = ability.cost.as_ref()?;
    if !requires_discard(state, ctx.ai_player, source.id, cost) {
        return None;
    }
    if [
        KeywordKind::Deathtouch,
        KeywordKind::Wither,
        KeywordKind::Infect,
    ]
    .into_iter()
    .any(|kind| source.has_keyword_kind(kind))
    {
        return None;
    }
    let effects = ctx.effects();
    if effects.is_empty() {
        return None;
    }
    let mut damage = 0u32;
    let mut face = false;
    for effect in effects {
        let Effect::DealDamage {
            amount: QuantityExpr::Fixed { value },
            target,
            damage_source: None,
            ..
        } = effect
        else {
            return None;
        };
        let amount = u32::try_from(*value).ok()?;
        damage = damage.max(amount);
        for legal in find_legal_targets(state, target, ctx.ai_player, source.id) {
            match legal {
                TargetRef::Player(player) => {
                    if players::is_opponent(state, ctx.ai_player, player) {
                        face = true;
                    }
                }
                TargetRef::Object(id) => {
                    if opponent_object_matters(state, ctx.ai_player, id, amount) {
                        return None;
                    }
                }
            }
        }
    }
    if !face || damage == 0 {
        return None;
    }
    let lethal_reach = state.players.iter().any(|p| {
        players::is_opponent(state, ctx.ai_player, p.id)
            && p.life <= i32::try_from(damage).unwrap_or(i32::MAX)
    });
    if lethal_reach || has_discard_payoff(state, ctx.ai_player) {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1201 reject {:?}: discards a card for {damage} non-lethal damage to the face",
            source.name
        );
    }
    Some(GateDecision::Reject)
}

/// Every payable way to pay `cost` discards a card. A `OneOf` branch that
/// sacrifices a permanent the robot does not control is unpayable.
fn requires_discard(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
    cost: &AbilityCost,
) -> bool {
    match cost {
        AbilityCost::Discard { .. } => true,
        AbilityCost::Composite { costs } => costs
            .iter()
            .any(|c| requires_discard(state, player, source, c)),
        AbilityCost::OneOf { costs } => {
            !costs.is_empty()
                && costs.iter().all(|c| {
                    requires_discard(state, player, source, c)
                        || unpayable(state, player, source, c)
                })
        }
        _ => false,
    }
}

fn unpayable(state: &GameState, player: PlayerId, source: ObjectId, cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Sacrifice(sac) => {
            let filter_ctx = FilterContext::from_source(state, source);
            !state.objects.values().any(|o| {
                o.zone == Zone::Battlefield
                    && o.controller == player
                    && matches_target_filter(state, o.id, &sac.target, &filter_ctx)
            })
        }
        AbilityCost::Composite { costs } => {
            costs.iter().any(|c| unpayable(state, player, source, c))
        }
        _ => false,
    }
}

/// A legal opponent object the damage would matter to: a creature it kills, or
/// any planeswalker/battle (loyalty/defense are not modelled here).
fn opponent_object_matters(state: &GameState, player: PlayerId, id: ObjectId, amount: u32) -> bool {
    let Some(object) = state.objects.get(&id) else {
        return true;
    };
    if !players::is_opponent(state, player, object.controller) {
        return false;
    }
    let types = &object.card_types.core_types;
    if types.contains(&CoreType::Planeswalker) || types.contains(&CoreType::Battle) {
        return true;
    }
    if !types.contains(&CoreType::Creature) {
        return false;
    }
    if object.has_keyword_kind(KeywordKind::Indestructible) {
        return false;
    }
    let toughness = object.toughness.unwrap_or(0);
    if toughness <= 0 {
        return false;
    }
    let remaining = i64::from(toughness) - i64::from(object.damage_marked);
    remaining <= i64::from(amount)
}

/// The robot gains from discarding: a discard trigger it controls, or madness in hand.
fn has_discard_payoff(state: &GameState, player: PlayerId) -> bool {
    let trigger = battlefield_active_triggers(state).any(|(source, active)| {
        source.controller == player
            && matches!(
                active.definition.mode,
                TriggerMode::Discarded | TriggerMode::DiscardedAll | TriggerMode::CycledOrDiscarded
            )
    });
    trigger
        || state.objects.values().any(|o| {
            o.zone == Zone::Hand && o.owner == player && o.has_keyword_kind(KeywordKind::Madness)
        })
}
