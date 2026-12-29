//! Plays the robot made against itself (MagicFinder "jogada ruim do robô", 25/12/2026).
//!
//! - 86613c0d: Glóin, Dwarf Emissary ("{T}, Sacrifice a Treasure: Goad target creature.") on
//!   the opponent's 10/10 with menace. CR 701.15b: a goaded creature attacks each combat if
//!   able, and a player other than its goader if able. With a single opponent that other
//!   player does not exist, so the robot paid a Treasure to be attacked. Worth it only when
//!   its blockers can kill the creature.
//! - 7d09a1da: Axgard Cavalry ("{T}: Target creature gains haste until end of turn.") tapped
//!   at 25 life against 30 power, for a creature that then stayed home. The tapped Cavalry
//!   is a blocker less on the opponent's turn.
//!
//! - fd7e9778 (Chaos Warp) and 01ceb3ea (Curse of the Swine): the robot shuffled away or
//!   exiled its own commander, with an opposing permanent as a legal target. For Curse of the
//!   Swine the mistake is the announced X (CR 601.2b): more targets than the opponents have
//!   creatures forces the rest onto the robot's own.
//!
//! All reject only on proof and keep the action otherwise (fail open).

use engine::ai_support::current_target_selection_targets;
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::players;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{
    AbilityCost, ContinuousModification, Duration, Effect, TargetFilter, TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

pub(super) fn creatures(state: &GameState, player: PlayerId) -> impl Iterator<Item = &GameObject> {
    state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(move |object| {
            object.controller == player
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
}

pub(super) fn power(object: &GameObject) -> i32 {
    object.power.unwrap_or(0).max(0)
}

pub(super) fn sole_opponent(state: &GameState, player: PlayerId) -> Option<PlayerId> {
    match players::opponents(state, player)[..] {
        [opponent] => Some(opponent),
        _ => None,
    }
}

/// Activation or cast that only goads, in a duel, with no creature of the opponent's the
/// robot's untapped creatures could kill once it is forced to attack.
pub(super) fn assess_goad_in_a_duel(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let effects = ctx.effects();
    if effects.is_empty()
        || !effects
            .iter()
            .all(|effect| matches!(effect, Effect::Goad { .. } | Effect::GoadAll { .. }))
    {
        return None;
    }
    let opponent = sole_opponent(ctx.state, ctx.ai_player)?;
    let source = ctx.source_object()?;
    if rewards_the_goad(ctx.state, ctx.ai_player) {
        return None;
    }
    let taps_source = activation_cost(ctx).is_some_and(taps_itself);
    let blockers: Vec<_> = creatures(ctx.state, ctx.ai_player)
        .filter(|object| !object.tapped && !(taps_source && object.id == source.id))
        .collect();
    let blocked_damage: i32 = blockers.iter().map(|object| power(object)).sum();
    let deathtouch = blockers
        .iter()
        .any(|object| power(object) > 0 && object.has_keyword(&Keyword::Deathtouch));
    let some_dies = creatures(ctx.state, opponent).any(|attacker| {
        let left = attacker.toughness.unwrap_or(0) - attacker.damage_marked as i32;
        !attacker.has_keyword(&Keyword::Indestructible) && (deathtouch || blocked_damage >= left)
    });
    (!some_dies).then_some(GateDecision::Reject)
}

/// A trigger of the robot's that pays for creatures attacking or permanents leaving.
fn rewards_the_goad(state: &GameState, player: PlayerId) -> bool {
    super::mf_flags_1224d::rewards_a_departure(state, player)
        || battlefield_active_triggers(state).any(|(source, active)| {
            source.controller == player
                && active.definition.valid_card != Some(TargetFilter::SelfRef)
                && matches!(
                    active.definition.mode,
                    TriggerMode::Attacks | TriggerMode::AttackersDeclared
                )
        })
}

pub(super) fn activation_cost<'a>(ctx: &PolicyContext<'a>) -> Option<&'a AbilityCost> {
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    ctx.state
        .objects
        .get(source_id)?
        .abilities
        .get(*ability_index)?
        .cost
        .as_ref()
}

pub(super) fn taps_itself(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Tap => true,
        AbilityCost::Composite { costs } => costs.iter().any(taps_itself),
        _ => false,
    }
}

/// `{T}` of an untapped creature that only grants haste, while the opponent's board has
/// lethal power for its next attack and the robot's own attack cannot win this turn.
pub(super) fn assess_haste_grant_for_a_blocker(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if ctx.state.active_player != ctx.ai_player
        || !matches!(
            ctx.state.phase,
            Phase::Upkeep | Phase::Draw | Phase::PreCombatMain | Phase::BeginCombat
        )
        || !activation_cost(ctx).is_some_and(taps_itself)
    {
        return None;
    }
    let source = ctx.source_object()?;
    let effects = ctx.effects();
    if source.tapped
        || !source.card_types.core_types.contains(&CoreType::Creature)
        || effects.is_empty()
        || !effects.iter().all(|effect| grants_only_haste(effect))
    {
        return None;
    }
    let opponent = sole_opponent(ctx.state, ctx.ai_player)?;
    let life = |id: PlayerId| {
        ctx.state
            .players
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.life)
    };
    let crackback: i32 = creatures(ctx.state, opponent).map(power).sum();
    let attack: i32 = creatures(ctx.state, ctx.ai_player)
        .filter(|object| !object.tapped && object.id != source.id)
        .map(|object| {
            if object.has_keyword(&Keyword::DoubleStrike) {
                2 * power(object)
            } else {
                power(object)
            }
        })
        .sum();
    (crackback >= life(ctx.ai_player)? && attack < life(opponent)?).then_some(GateDecision::Reject)
}

fn grants_only_haste(effect: &Effect) -> bool {
    let Effect::GenericEffect {
        static_abilities,
        duration: Some(Duration::UntilEndOfTurn),
        ..
    } = effect
    else {
        return false;
    };
    !static_abilities.is_empty()
        && static_abilities.iter().all(|stat| {
            !stat.modifications.is_empty()
                && stat.modifications.iter().all(|modification| {
                    matches!(
                        modification,
                        ContinuousModification::AddKeyword {
                            keyword: Keyword::Haste
                        }
                    )
                })
        })
}

/// The target of a spell that takes a permanent away for good and gives its controller at
/// most a token or a random card: exile, destroy, or "shuffles it into their library". Any
/// other instruction (a return, a draw) may be the reason to aim it at one's own.
fn removal_target<'a>(effects: &[&'a Effect]) -> Option<&'a TargetFilter> {
    let shuffled_away = effects.iter().any(|effect| {
        matches!(
            effect,
            Effect::ChangeZoneAll {
                destination: Zone::Library,
                target: TargetFilter::ParentTarget,
                ..
            }
        )
    });
    let mut chosen = None;
    for effect in effects {
        let target = match effect {
            Effect::Destroy { target, .. }
            | Effect::ChangeZone {
                origin: None | Some(Zone::Battlefield),
                destination: Zone::Exile,
                target,
                ..
            } => target,
            Effect::TargetOnly { target } if shuffled_away => target,
            Effect::Token { .. } => continue,
            Effect::ChangeZoneAll { .. }
            | Effect::Shuffle { .. }
            | Effect::RevealTop { .. }
            | Effect::ChangeZone {
                destination: Zone::Battlefield,
                target: TargetFilter::ParentTarget,
                ..
            } if shuffled_away => continue,
            _ => return None,
        };
        if chosen.replace(target).is_some() {
            return None;
        }
    }
    chosen
}

fn opposing_targets(ctx: &PolicyContext<'_>, filter: &TargetFilter, source: ObjectId) -> usize {
    find_legal_targets(ctx.state, filter, ctx.ai_player, source)
        .iter()
        .filter(|target| is_opposing(ctx, target))
        .count()
}

fn is_opposing(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    matches!(target, TargetRef::Object(id) if ctx.state.objects.get(id).is_some_and(|object| {
        players::is_opponent(ctx.state, ctx.ai_player, object.controller)
    }))
}

/// `CastSpell` of a removal with no opposing permanent to take, on an empty stack.
pub(super) fn assess_removal_without_an_opposing_target(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let spell = ctx.state.objects.get(object_id)?;
    if !ctx.state.stack.is_empty()
        || spell.modal.is_some()
        || spell
            .card_types
            .core_types
            .iter()
            .any(|kind| !matches!(kind, CoreType::Instant | CoreType::Sorcery))
        || super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player)
    {
        return None;
    }
    let effects = ctx.effects();
    let filter = removal_target(&effects)?;
    if rewards_this_removal(ctx.state, ctx.ai_player, &effects) {
        return None;
    }
    let targets = find_legal_targets(ctx.state, filter, ctx.ai_player, *object_id);
    (!targets.is_empty()
        && targets
            .iter()
            .all(|target| is_healthy_own_permanent(ctx, target)))
    .then_some(GateDecision::Reject)
}

/// `ChooseX` of a removal with X targets: never more than the opponents have, and never
/// zero while they have one.
pub(super) fn assess_x_past_the_opposing_targets(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ChooseX { value } = &ctx.candidate.action else {
        return None;
    };
    let WaitingFor::ChooseXValue { pending_cast, .. } = &ctx.decision.waiting_for else {
        return None;
    };
    if !pending_cast
        .ability
        .multi_target
        .as_ref()
        .is_some_and(|spec| spec.min.contains_x())
    {
        return None;
    }
    let effects = super::collect_ability_effects(&pending_cast.ability);
    let filter = removal_target(&effects)?;
    let opposing = opposing_targets(ctx, filter, pending_cast.object_id) as u32;
    let fits = |x: u32| (1..=opposing).contains(&x);
    // Something has to stay on offer.
    let has_fitting =
        ctx.decision.candidates.iter().any(
            |candidate| matches!(candidate.action, GameAction::ChooseX { value } if fits(value)),
        );
    (has_fitting && !fits(*value)).then_some(GateDecision::Reject)
}

/// `ChooseTarget` of a removal on the robot's own permanent while an opposing one is legal.
pub(super) fn reject_own_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    matches!(ctx.candidate.action, GameAction::ChooseTarget { .. })
        && is_healthy_own_permanent(ctx, target)
        && removal_target(&ctx.effects()).is_some()
        && !rewards_this_removal(ctx.state, ctx.ai_player, &ctx.effects())
        && current_target_selection_targets(ctx.state)
            .is_some_and(|legal| legal.iter().any(|other| is_opposing(ctx, other)))
}

/// Whether `player` has a trigger that this removal of their own permanent could set off.
/// 28/12/2026 (flag f0c7d441): Cruel Celebrant's "dies" excused Chaos Warp on the robot's
/// own creature, but a permanent shuffled away or exiled does not die (CR 700.4).
fn rewards_this_removal(state: &GameState, player: PlayerId, effects: &[&Effect]) -> bool {
    let dies = effects
        .iter()
        .any(|effect| matches!(effect, Effect::Destroy { .. }));
    if dies {
        return super::mf_flags_1224d::rewards_a_departure(state, player);
    }
    battlefield_active_triggers(state).any(|(source, active)| {
        source.controller == player
            && match active.definition.mode {
                TriggerMode::ChangesZone | TriggerMode::ChangesZoneAll => {
                    active.definition.destination != Some(Zone::Graveyard)
                        && (active.definition.origin == Some(Zone::Battlefield)
                            || active.definition.destination != Some(Zone::Battlefield))
                }
                TriggerMode::LeavesBattlefield => true,
                _ => false,
            }
    })
}

/// The robot's own permanent, not already lost: nothing of an opponent's is attached to it
/// and no removal on the stack is about to take it.
fn is_healthy_own_permanent(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let TargetRef::Object(id) = target else {
        return false;
    };
    ctx.state.objects.get(id).is_some_and(|object| {
        object.controller == ctx.ai_player
            && object.owner == ctx.ai_player
            && !object.attachments.iter().any(|attached| {
                ctx.state.objects.get(attached).is_some_and(|attached| {
                    players::is_opponent(ctx.state, ctx.ai_player, attached.controller)
                })
            })
            && !super::has_pending_removal(ctx.state, *id)
    })
}
