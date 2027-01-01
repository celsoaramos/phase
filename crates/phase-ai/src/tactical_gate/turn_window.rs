//! Abilities and instants bought in the wrong window of the turn (MagicFinder, 31/12/2026).
//! The flags of the previous weeks fixed this card by card; the recorded games show it is one
//! class. In nine days of games against people the robot animated Mutavault up to four times
//! in the opponent's upkeep and draw step (69 times in one day outside any useful window),
//! pumped Dragons with Lathliss in every upkeep and end step, and made Gingerbrute
//! unblockable ten times in a row in the opponent's turn — and then had no mana for the turn.
//!
//! - [`assess_combat_effect_outside_combat`]: an activated ability whose whole effect is a
//!   combat bonus until end of turn (power, evasion, haste, "becomes a creature") only matters
//!   in the combat of the same turn (CR 506, CR 514.2). Before the main phase, after combat,
//!   or in the opponent's turn before attackers, it buys nothing that waiting does not.
//! - [`assess_repeated_grant`]: the same evasion or keyword granted to itself again while the
//!   first grant still applies (CR 611.2a) changes nothing.
//! - [`assess_mana_spent_before_the_main_phase`]: with an empty stack in its own upkeep or
//!   draw step, the main phase of the same turn offers the same spell with the drawn card and
//!   the land drop known (CR 500.5, CR 504.1), and the mana does not come back for it.
//!
//! Everything rejects only the proven shape, with an empty stack and no mana floating.

use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::types::ability::{
    AbilityCondition, AbilityCost, AbilityDefinition, ContinuousModification, Effect, PtStat,
    PtValue, TargetFilter,
};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::statics::StaticMode;
use engine::types::triggers::TriggerMode;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// The robot has priority with nothing on the stack and nothing floating that would be lost.
fn quiet_priority(ctx: &PolicyContext<'_>) -> bool {
    matches!(ctx.decision.waiting_for, WaitingFor::Priority { player } if player == ctx.ai_player)
        && ctx.state.stack.is_empty()
        && ctx
            .state
            .players
            .iter()
            .find(|p| p.id == ctx.ai_player)
            .is_some_and(|p| p.mana_pool.total() == 0)
}

/// Activating pays by itself: "whenever you activate an ability", or an extra cost that is
/// the point of the play (a sacrifice, a discard) is not judged here.
fn activation_is_rewarded(state: &GameState, player: PlayerId) -> bool {
    battlefield_active_triggers(state).any(|(source, active)| {
        source.controller == player
            && matches!(
                active.definition.mode,
                TriggerMode::AbilityActivated | TriggerMode::SpellAbilityCast
            )
    })
}

fn only_mana_and_tap(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Mana { .. } | AbilityCost::Tap => true,
        AbilityCost::Composite { costs } => costs.iter().all(only_mana_and_tap),
        _ => false,
    }
}

/// What the turn's combat has to look like for the bonus to matter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CombatBonus {
    /// Only an attacker that has not been blocked yet gains from it.
    Evasion,
    /// Power (or a keyword that changes damage): attacking or blocking.
    Strength,
    /// A creature that was not one: attacking or blocking.
    Body,
}

fn keyword_bonus(keyword: &Keyword) -> Option<CombatBonus> {
    match keyword {
        Keyword::Flying
        | Keyword::Menace
        | Keyword::Fear
        | Keyword::Intimidate
        | Keyword::Skulk
        | Keyword::Shadow
        | Keyword::Horsemanship
        | Keyword::Haste => Some(CombatBonus::Evasion),
        Keyword::Trample
        | Keyword::FirstStrike
        | Keyword::DoubleStrike
        | Keyword::Deathtouch
        | Keyword::Lifelink => Some(CombatBonus::Strength),
        _ => None,
    }
}

fn modification_bonus(modification: &ContinuousModification) -> Option<CombatBonus> {
    match modification {
        ContinuousModification::AddPower { value }
        | ContinuousModification::AddToughness { value } => {
            (*value >= 0).then_some(CombatBonus::Strength)
        }
        ContinuousModification::AddKeyword { keyword } => keyword_bonus(keyword),
        ContinuousModification::AddStaticMode { mode } => is_evasion_static(mode),
        _ => None,
    }
}

fn is_evasion_static(mode: &StaticMode) -> Option<CombatBonus> {
    matches!(
        mode,
        StaticMode::CantBeBlocked
            | StaticMode::CantBeBlockedExceptBy { .. }
            | StaticMode::CantBeBlockedBy { .. }
            | StaticMode::CantBeBlockedByMoreThan { .. }
    )
    .then_some(CombatBonus::Evasion)
}

/// Flying on a blocker matters too, so a mixed grant counts as the wider of its parts.
fn wider(a: CombatBonus, b: CombatBonus) -> CombatBonus {
    if a == b {
        a
    } else if a == CombatBonus::Body || b == CombatBonus::Body {
        CombatBonus::Body
    } else {
        CombatBonus::Strength
    }
}

fn effect_bonus(effect: &Effect) -> Option<CombatBonus> {
    let boost = |value: &PtValue| matches!(value, PtValue::Fixed(n) if *n >= 0);
    match effect {
        Effect::Pump {
            power, toughness, ..
        }
        | Effect::PumpAll {
            power, toughness, ..
        } => (boost(power) && boost(toughness)).then_some(CombatBonus::Strength),
        Effect::GenericEffect {
            static_abilities, ..
        } => static_abilities
            .iter()
            .flat_map(|granted| granted.modifications.iter())
            .map(modification_bonus)
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .reduce(wider),
        _ => None,
    }
}

/// "When you do, if ~'s power became N this way, …" (Inferno of the Star Mounts), out of
/// reach of all the mana the robot has: the pump is only a pump.
fn is_unreachable_power_payoff(
    ctx: &PolicyContext<'_>,
    source: ObjectId,
    sub: &AbilityDefinition,
) -> bool {
    fn goal(condition: &AbilityCondition) -> Option<i32> {
        match condition {
            AbilityCondition::SourceStatBecameThisWay {
                stat: PtStat::Power,
                value,
            } => Some(*value),
            AbilityCondition::And { conditions } => conditions.iter().find_map(goal),
            _ => None,
        }
    }
    let Some(goal) = sub.condition.as_ref().and_then(goal) else {
        return false;
    };
    let power = ctx
        .state
        .objects
        .get(&source)
        .and_then(|object| object.power)
        .unwrap_or(0);
    power + (crate::zone_eval::available_mana(ctx.state, ctx.ai_player) as i32) < goal
}

/// The ability is nothing but a combat bonus until end of turn.
fn ability_bonus(
    ctx: &PolicyContext<'_>,
    source: ObjectId,
    ability: &AbilityDefinition,
) -> Option<CombatBonus> {
    if !ability.mode_abilities.is_empty() || ability.else_ability.is_some() {
        return None;
    }
    if crate::manland::animates_source(ability) {
        return (crate::manland::animation_ends_this_turn(ability)
            && crate::manland::repeat_only_resets_characteristics(ability))
        .then_some(CombatBonus::Body);
    }
    // `Pump` and `PumpAll` last until end of turn unless they say otherwise (CR 611.2a).
    if !matches!(
        ability.duration,
        Some(engine::types::ability::Duration::UntilEndOfTurn)
    ) {
        return None;
    }
    let bonus = effect_bonus(&ability.effect)?;
    match ability.sub_ability.as_deref() {
        None => Some(bonus),
        Some(sub) if is_unreachable_power_payoff(ctx, source, sub) => Some(bonus),
        Some(sub) if sub.condition.is_none() && sub.sub_ability.is_none() => {
            effect_bonus(&sub.effect).map(|other| wider(bonus, other))
        }
        Some(_) => None,
    }
}

/// Whether the bonus can still matter in this turn's combat if it is bought now rather
/// than later in the same turn.
fn window_is_open(state: &GameState, robot: PlayerId, bonus: CombatBonus) -> bool {
    if state.active_player == robot {
        match state.phase {
            // Combat math before attackers is the planner's: it sees the bonus on the board.
            Phase::BeginCombat | Phase::DeclareAttackers => true,
            // Whether to animate at all, and only once, is the land animation policy's call.
            Phase::PreCombatMain => bonus != CombatBonus::Strength,
            Phase::DeclareBlockers => bonus != CombatBonus::Evasion,
            // First strike damage first, then regular damage (CR 510.4).
            Phase::CombatDamage => bonus == CombatBonus::Strength,
            _ => !state.extra_phases.is_empty(),
        }
    } else {
        // CR 509.1a: a blocker (or a stronger one) matters once there are attackers.
        bonus != CombatBonus::Evasion
            && matches!(
                state.phase,
                Phase::DeclareAttackers | Phase::DeclareBlockers | Phase::CombatDamage
            )
    }
}

/// `ActivateAbility` of a pure combat bonus in a step where no combat of this turn is next.
pub(super) fn assess_combat_effect_outside_combat(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    if !quiet_priority(ctx) {
        return None;
    }
    let ability = ctx.effective_activated_ability()?;
    if !ability.cost.as_ref().is_some_and(only_mana_and_tap)
        || activation_is_rewarded(ctx.state, ctx.ai_player)
    {
        return None;
    }
    let bonus = ability_bonus(ctx, *source_id, &ability)?;
    (!window_is_open(ctx.state, ctx.ai_player, bonus)).then_some(GateDecision::Reject)
}

/// `ActivateAbility` that grants its own source an evasion or keyword it was already granted
/// this turn by the same ability, in effect or still on the stack (CR 611.2a).
pub(super) fn assess_repeated_grant(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { source_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let ability = ctx.effective_activated_ability()?;
    if ability.sub_ability.is_some()
        || !ability.cost.as_ref().is_some_and(only_mana_and_tap)
        || activation_is_rewarded(ctx.state, ctx.ai_player)
    {
        return None;
    }
    let Effect::GenericEffect {
        static_abilities, ..
    } = ability.effect.as_ref()
    else {
        return None;
    };
    // Power stacks; a keyword or a blocking restriction does not (CR 702.9c and the like).
    let idempotent = |modification: &ContinuousModification| match modification {
        ContinuousModification::AddKeyword { keyword } => keyword_bonus(keyword).is_some(),
        ContinuousModification::AddStaticMode { mode } => is_evasion_static(mode).is_some(),
        _ => false,
    };
    if static_abilities.is_empty()
        || !static_abilities.iter().all(|granted| {
            matches!(granted.affected, None | Some(TargetFilter::SelfRef))
                && !granted.modifications.is_empty()
                && granted.modifications.iter().all(idempotent)
        })
    {
        return None;
    }
    let in_effect = static_abilities.iter().all(|granted| {
        ctx.state.transient_continuous_effects.iter().any(|active| {
            active.source_id == *source_id
                && granted
                    .modifications
                    .iter()
                    .all(|modification| active.modifications.contains(modification))
        })
    });
    let on_the_stack = ctx.state.stack.iter().any(|entry| {
        entry.source_id == *source_id
            && entry
                .ability()
                .is_some_and(|pending| pending.effect == *ability.effect)
    });
    (in_effect || on_the_stack).then_some(GateDecision::Reject)
}

/// Effects whose point is to happen before the draw (CR 504.1): they change what the robot
/// draws. The land search a removal spell gives the other player (Path to Exile) does not.
fn shapes_the_draw(effect: &Effect) -> bool {
    match effect {
        Effect::SearchLibrary { target_player, .. } => {
            matches!(target_player, None | Some(TargetFilter::Controller))
        }
        Effect::Shuffle { target } => matches!(target, TargetFilter::Controller),
        Effect::Scry { .. }
        | Effect::Surveil { .. }
        | Effect::Mill { .. }
        | Effect::Dig { .. }
        | Effect::PutAtLibraryPosition { .. } => true,
        _ => false,
    }
}

/// A spell paid for in the robot's own upkeep or draw step that would be the same spell in the
/// main phase that follows. Abilities are not judged here: some are cheaper before the draw
/// (Loreseeker's Stone), some arrange it, and the search already holds the ones it can defer.
pub(super) fn assess_mana_spent_before_the_main_phase(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let state = ctx.state;
    if state.active_player != ctx.ai_player
        || !matches!(state.phase, Phase::Upkeep | Phase::Draw)
        || !quiet_priority(ctx)
    {
        return None;
    }
    let GameAction::CastSpell { object_id, .. } = &ctx.candidate.action else {
        return None;
    };
    let object = state.objects.get(object_id)?;
    if !object.casting_restrictions.is_empty() || object.mana_cost.mana_value() == 0 {
        return None;
    }
    let effects = ctx.effects();
    (!effects.is_empty() && !effects.iter().any(|effect| shapes_the_draw(effect)))
        .then_some(GateDecision::Reject)
}
