//! Two casts that do nothing (MagicFinder "jogada ruim do robô", 26/11/2026).
//!
//! - e2cd4180: in its own combat damage step, with nothing of the opponent's on
//!   the stack, the robot cracked two Treasures for Heroic Intervention
//!   ("Permanents you control gain hexproof and indestructible until end of
//!   turn."). CR 702.11b + CR 702.12b + CR 611.2a: hexproof and indestructible
//!   until end of turn answer removal or lethal damage that is coming; with no
//!   opponent spell or ability on the stack and no combat damage still to be
//!   dealt, the protection lapses at cleanup having stopped nothing, and the card
//!   that would answer the next removal is gone.
//! - dcaaede3: with an opponent who controlled one land and no other permanent,
//!   the robot cast Seam Rip ("When this enchantment enters, exile target nonland
//!   permanent an opponent controls with mana value 2 or less until this
//!   enchantment leaves the battlefield."). CR 603.3d: a triggered ability with
//!   no legal target is removed from the stack; an enchantment whose only ability
//!   is that trigger does nothing at all.
//!
//! Both gates reject only what they can PROVE and fail open otherwise.

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{
    extract_target_filter_from_effect, ContinuousModification, Duration, Effect, QuantityExpr,
    ResolvedAbility, TargetFilter, TargetRef,
};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{StackEntry, StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::statics::StaticMode;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `CastSpell` of a pure protection instant with nothing to protect against.
pub(super) fn assess_idle_protection(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. }) {
        return None;
    }
    let facts = ctx.cast_facts()?;
    let types = &facts.object.card_types.core_types;
    if !types.contains(&CoreType::Instant) || types.contains(&CoreType::Creature) {
        return None;
    }
    let effects = ctx.effects();
    // 24/12/2026 ("jogada ruim do robô" 5e5c2c06): Tamiyo's Safekeeping also gains 2 life,
    // which is no reason to spend it at a healthy life total.
    let life_is_incidental =
        ctx.state.players[ctx.ai_player.0 as usize].life > INCIDENTAL_LIFE_FLOOR;
    // 30/12/2026 (flag 1532706f): Flare of Fortitude also says "your life total can't
    // change", which answers an opponent's spell or ability, or combat.
    let locks_life = effects.iter().any(|effect| is_life_lock(effect));
    if locks_life
        && (combat_involves_the_robot(ctx)
            || ctx
                .state
                .stack
                .iter()
                .any(|entry| is_opponent(ctx.state, ctx.ai_player, entry.controller)))
    {
        return None;
    }
    if !effects.iter().any(|effect| is_protection_only(effect))
        || !effects.iter().all(|effect| {
            is_protection_only(effect)
                || is_life_lock(effect)
                || (life_is_incidental && matches!(effect, Effect::GainLife { .. }))
                || is_one_counter_amass(effect)
        })
    {
        return None;
    }
    // An opponent's spell or ability on the stack is what the protection answers
    // — unless it provably cannot touch a permanent (27/11, fd448b10: a
    // Meteorite's "2 damage to any target" aimed at the robot itself; the
    // protection only reaches permanents, CR 702.11b + CR 702.12b).
    if opposing_threat_on_stack(ctx) || combat_damage_still_ahead(ctx) {
        return None;
    }
    if cast_trigger_is_worth_a_card(ctx, facts.object.id) {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1126b reject idle protection {:?}: nothing to protect against",
            facts.object.name
        );
    }
    Some(GateDecision::Reject)
}

/// 25/12/2026 ("jogada ruim do robô" 506b1fc3): Lazotep Plating ("Amass Zombies 1. You and
/// permanents you control gain hexproof until end of turn.") in the robot's own end step. The
/// 0/0 Army with one counter (CR 701.47a) comes along whenever the protection is needed.
fn is_one_counter_amass(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Amass {
            count: QuantityExpr::Fixed { value: 1 },
            ..
        }
    )
}

/// An opponent's spell or ability on the stack that may touch a permanent.
fn opposing_threat_on_stack(ctx: &PolicyContext<'_>) -> bool {
    ctx.state.stack.iter().any(|entry| {
        is_opponent(ctx.state, ctx.ai_player, entry.controller)
            && !entry_only_damages_players(entry)
            && !entry_only_makes_resources(entry)
    })
}

/// 25/12/2026 ("jogada ruim do robô" 322d6975): in the opponent's second main phase the
/// robot sacrificed Earth Kingdom Protectors ("Sacrifice this creature: Another target Ally
/// you control gains indestructible until end of turn.") in response to a trigger that
/// searched for a land. `ActivateAbility` that sacrifices a permanent for pure protection
/// with nothing to protect against; the same activation stays available when a threat
/// comes. Fails open when anything of the robot's own rewards a departure (CR 603.6c).
pub(super) fn assess_idle_protection_sacrifice(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::ActivateAbility { .. } = &ctx.candidate.action else {
        return None;
    };
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. }) {
        return None;
    }
    let ability = ctx.effective_activated_ability()?;
    if ability.sub_ability.is_some()
        || ability.else_ability.is_some()
        || ability.modal.is_some()
        || !ability
            .cost
            .as_ref()
            .is_some_and(super::mf_flags_1222b::sacrifices)
        || !is_protection_only(ability.effect.as_ref())
        || opposing_threat_on_stack(ctx)
        || combat_damage_still_ahead(ctx)
        || super::mf_flags_1224d::rewards_a_departure(ctx.state, ctx.ai_player)
    {
        return None;
    }
    Some(GateDecision::Reject)
}

/// CR 603.2: does a trigger of the AI's own fire on this very spell for more than one
/// +1/+1 counter? Beast Whisperer (creature spells, flag 5e5c2c06) does not fire on
/// Tamiyo's Safekeeping, and Managorger Hydra's single counter (flag ed23cf40) is not
/// worth the card that answers the next removal. Prowess lasts until end of turn, and
/// this gate only runs with no combat damage ahead. Every other trigger fails open.
fn cast_trigger_is_worth_a_card(ctx: &PolicyContext<'_>, spell: ObjectId) -> bool {
    let state = ctx.state;
    super::mf_flags_1124::controls_cast_trigger(state, ctx.ai_player)
        && battlefield_active_triggers(state).any(|(source, active)| {
            let trigger = &active.definition;
            source.controller == ctx.ai_player
                && matches!(
                    trigger.mode,
                    TriggerMode::SpellCast
                        | TriggerMode::SpellCopy
                        | TriggerMode::SpellCastOrCopy
                        | TriggerMode::SpellAbilityCast
                        | TriggerMode::SpellAbilityCopy
                )
                && trigger.valid_card.as_ref().is_none_or(|filter| {
                    let context = FilterContext::from_source(state, source.id);
                    matches_target_filter(state, spell, filter, &context)
                })
                && !trigger.execute.as_deref().is_some_and(|ability| {
                    ability.sub_ability.is_none()
                        && matches!(
                            &*ability.effect,
                            Effect::PutCounter {
                                counter_type: CounterType::Plus1Plus1,
                                count: QuantityExpr::Fixed { value: 1 },
                                ..
                            }
                        )
                        || takes_one_of_many_counters(source, &ability.effect)
                })
        })
}

/// 31/12/2026 ("jogada ruim do robô" 6b9817c6): Arixmethes loses one of its five slumber
/// counters on each spell. Only the last counter changes what the permanent is.
fn takes_one_of_many_counters(source: &GameObject, effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::RemoveCounter {
            counter_type: Some(kind),
            count: QuantityExpr::Fixed { value: 1 },
            target: TargetFilter::SelfRef,
            ..
        } if source.counters.get(kind).is_some_and(|left| *left > 1)
    )
}

/// Above this life total the life a protection spell also gains is no reason to cast it.
const INCIDENTAL_LIFE_FLOOR: i32 = 10;

/// 24/12/2026 ("jogada ruim do robô" ed23cf40): Heroic Intervention answered Beledros
/// Witherbloom's "create a 1/1 Pest". An ability whose every step makes tokens, gains
/// life, looks at cards or searches one into a hand touches no permanent the protection
/// covers.
fn entry_only_makes_resources(entry: &StackEntry) -> bool {
    let (StackEntryKind::ActivatedAbility { ability, .. }
    | StackEntryKind::TriggeredAbility { ability, .. }) = &entry.kind
    else {
        return false;
    };
    let mut node = Some(ability.as_ref());
    while let Some(step) = node {
        if step.else_ability.is_some()
            || !matches!(
                step.effect,
                Effect::Token { .. }
                    | Effect::GainLife { .. }
                    | Effect::Draw { .. }
                    | Effect::Scry { .. }
                    | Effect::Surveil { .. }
                    | Effect::Investigate
                    | Effect::SearchLibrary { .. }
                    | Effect::Shuffle { .. }
            ) && !delivers_the_searched_card(step)
        {
            return false;
        }
        node = step.sub_ability.as_deref();
    }
    true
}

/// CR 701.23a: the step after a search that puts the card found into a hand.
fn delivers_the_searched_card(step: &ResolvedAbility) -> bool {
    step.targets.is_empty()
        && matches!(
            step.effect,
            Effect::ChangeZone {
                destination: Zone::Hand,
                target: TargetFilter::Any,
                ..
            }
        )
}

/// CR 115.1 + CR 120.3: a stack entry whose every step is targeted damage aimed
/// only at players hurts no permanent. Fails closed (= "may be a threat") on any
/// other effect, untargeted step, redirect or excess rider.
fn entry_only_damages_players(entry: &StackEntry) -> bool {
    let ability = match &entry.kind {
        StackEntryKind::ActivatedAbility { ability, .. }
        | StackEntryKind::TriggeredAbility { ability, .. } => ability.as_ref(),
        StackEntryKind::Spell {
            ability: Some(ability),
            ..
        } => ability.as_ref(),
        _ => return false,
    };
    let mut node = Some(ability);
    while let Some(step) = node {
        let Effect::DealDamage {
            damage_source: None,
            excess: None,
            ..
        } = &step.effect
        else {
            return false;
        };
        if step.targets.is_empty()
            || step
                .targets
                .iter()
                .any(|target| !matches!(target, TargetRef::Player(_)))
        {
            return false;
        }
        node = step.sub_ability.as_deref();
    }
    true
}

/// CR 510.1: combat damage is still to be dealt while a combat exists and the
/// combat damage step has not finished. Before attackers are declared (CR 507.1) no
/// creature is in combat yet, and the same cast is available once one is. Inside the combat damage step only a
/// first-strike creature (CR 510.4) leaves a second damage step to protect from.
fn combat_damage_still_ahead(ctx: &PolicyContext<'_>) -> bool {
    let Some(combat) = ctx.state.combat.as_ref() else {
        return false;
    };
    if !combat_involves_the_robot(ctx) {
        return false;
    }
    // CR 509.1a + CR 510.1: only a creature attacks or blocks, so only a creature takes combat
    // damage that indestructible answers. 31/12/2026 ("jogada ruim do robô" 6b9817c6): Heroic
    // Intervention against a lone attacker with nothing but lands in play. A land or Vehicle
    // that becomes a creature first leaves the same cast available.
    if !ctx.state.battlefield.iter().any(|id| {
        ctx.state.objects.get(id).is_some_and(|object| {
            object.controller == ctx.ai_player
                && object.card_types.core_types.contains(&CoreType::Creature)
        })
    }) {
        return false;
    }
    match ctx.state.phase {
        Phase::DeclareAttackers => true,
        // CR 509.1 + CR 510.1: with the blocks declared, only a creature in combat takes combat
        // damage. 27/12/2026 ("jogada ruim do robô" 28c65a3d): Flawless Maneuver with the robot's
        // only creature out of combat and one unblocked attacker.
        Phase::DeclareBlockers => {
            combat.blockers_declared_by.is_empty()
                || combat
                    .attackers
                    .iter()
                    .map(|attacker| attacker.object_id)
                    .chain(combat.blocker_assignments.values().flatten().copied())
                    .any(|id| {
                        ctx.state
                            .objects
                            .get(&id)
                            .is_none_or(|object| object.controller == ctx.ai_player)
                    })
        }
        Phase::CombatDamage => combat
            .attackers
            .iter()
            .map(|attacker| attacker.object_id)
            .chain(combat.blocker_assignments.values().flatten().copied())
            .any(|id| {
                ctx.state.objects.get(&id).is_some_and(|o| {
                    o.has_keyword(&Keyword::FirstStrike) || o.has_keyword(&Keyword::DoubleStrike)
                })
            }),
        _ => false,
    }
}

/// 02/01/2027 (report dbd44224): in a pod the robot sacrificed Loran of the Third Path for
/// Flare of Fortitude while one opponent attacked another. CR 509.1a + CR 510.1: only the
/// defending player's creatures block and only creatures in that combat deal or take its
/// damage, so an attack between two other players reaches nothing of the robot's. An attack on
/// its planeswalker names the robot as the defending player (CR 508.5). Before attackers are
/// declared nobody is attacked yet, and the same cast is available once somebody is.
fn combat_involves_the_robot(ctx: &PolicyContext<'_>) -> bool {
    ctx.state.combat.as_ref().is_some_and(|combat| {
        combat.attackers.iter().any(|attacker| {
            !is_opponent(ctx.state, ctx.ai_player, attacker.defending_player)
                || ctx
                    .state
                    .objects
                    .get(&attacker.object_id)
                    .is_none_or(|object| !is_opponent(ctx.state, ctx.ai_player, object.controller))
        })
    })
}

/// "Until end of turn, your life total can't change" (CR 119.7 + CR 119.8).
fn is_life_lock(effect: &Effect) -> bool {
    let Effect::GenericEffect {
        static_abilities,
        duration: Some(Duration::UntilEndOfTurn),
        ..
    } = effect
    else {
        return false;
    };
    !static_abilities.is_empty()
        && static_abilities
            .iter()
            .all(|st| matches!(st.mode, StaticMode::CantGainLife | StaticMode::CantLoseLife))
}

/// Until-end-of-turn grant of hexproof/shroud/indestructible and nothing else.
pub(super) fn is_protection_only(effect: &Effect) -> bool {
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
                && stat.modifications.iter().all(|m| {
                    matches!(
                        m,
                        ContinuousModification::AddKeyword {
                            keyword: Keyword::Hexproof
                                | Keyword::HexproofFrom(_)
                                | Keyword::Shroud
                                | Keyword::Indestructible
                        }
                    )
                })
        })
}

/// `CastSpell` of a noncreature permanent whose only ability is an enters trigger
/// that has no legal target now.
pub(super) fn assess_targetless_enters_permanent(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    let facts = ctx.cast_facts()?;
    let object = facts.object;
    let types = &object.card_types.core_types;
    let is_permanent = types.iter().any(|t| {
        matches!(
            t,
            CoreType::Artifact | CoreType::Enchantment | CoreType::Battle
        )
    });
    if !is_permanent
        || types.iter().any(|t| {
            matches!(
                t,
                CoreType::Creature | CoreType::Planeswalker | CoreType::Land
            )
        })
    {
        return None;
    }
    // Anything besides the enters trigger is value this gate cannot price.
    if !object.abilities.is_empty()
        || !object.keywords.is_empty()
        || object.static_definitions.iter_unchecked().next().is_some()
        || object
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_some()
    {
        return None;
    }
    let mut triggers = object.trigger_definitions.iter_unchecked().peekable();
    triggers.peek()?;
    for entry in triggers {
        let trigger = entry.definition();
        if trigger.mode != TriggerMode::ChangesZone
            || trigger.destination != Some(Zone::Battlefield)
            || !matches!(
                trigger.valid_card,
                Some(engine::types::ability::TargetFilter::SelfRef)
            )
        {
            return None;
        }
        let execute = trigger.execute.as_ref()?;
        if execute.sub_ability.is_some() || execute.optional_targeting {
            return None;
        }
        let filter = extract_target_filter_from_effect(&execute.effect)?;
        if !find_legal_targets(ctx.state, filter, ctx.ai_player, object.id).is_empty() {
            return None;
        }
    }
    if super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player) {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1126b reject targetless enters permanent {:?}: no legal target",
            object.name
        );
    }
    Some(GateDecision::Reject)
}
