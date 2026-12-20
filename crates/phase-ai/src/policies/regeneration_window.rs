//! Regeneration shields only when something can destroy the permanent.
//!
//! Report (MagicFinder, 2026-12-14, Commander, turn 3): in the opponent's
//! upkeep, with an empty stack and no creature anywhere, the AI sacrificed
//! Welding Jar ("Sacrifice Welding Jar: Regenerate target artifact"). The
//! shield had nothing to stop, and the Jar the player expected to protect the
//! AI's commander later was gone.
//!
//! CR 701.19a: regenerating creates a replacement effect for the NEXT time the
//! permanent would be destroyed this turn. A destroy spell or ability uses the
//! stack (CR 601.2, CR 602.2, CR 603.3), so the AI gets priority to activate the
//! shield in response with the threat in view (CR 117.3c). The one destruction
//! that does not wait on the stack is lethal damage checked as a state-based
//! action (CR 704.5g), and in practice that is combat damage (CR 510.2), dealt
//! after blockers are declared without anyone getting priority in between.
//!
//! # The class, never a card
//!
//! * `ActivateAbility` of a permanent the AI controls, not a mana ability,
//!   with no modes, no condition, whose whole chain is `Regenerate`.
//! * Quiet window: the AI holds priority and the stack is empty.
//! * No legal target of the shield is an attacking or blocking creature (the
//!   combat-damage window, where activating early is the only way).
//!
//! Then the activation is rejected: the same activation stays available with
//! the threat on the stack, and spending a sacrifice or mana for a shield with
//! nothing to stop is a dominated line. `Reject`, not a penalty: under search
//! a soft penalty is weighted at 0.1 and loses to evaluation noise.
//!
//! # Threat aimed elsewhere (report 2026-12-20)
//!
//! With Stroke of Midnight on the stack targeting the AI's commander (a
//! creature, not an artifact), the AI sacrificed Welding Jar to regenerate
//! Springleaf Drum. The stack was not empty, but nothing on it could destroy
//! any legal target of the shield. Same rejection when every object on the
//! stack is only: beneficial effects, or destroy/damage aimed at announced
//! targets none of which the shield can reach. Anything else on the stack
//! (a sweeper, a contextual effect) keeps the policy neutral — fail open.

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::mana_abilities;
use engine::types::ability::{AbilityDefinition, Effect, ResolvedAbility, TargetFilter, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;

use super::context::PolicyContext;
use super::effect_classify::{effect_polarity, EffectPolarity};
use super::registry::{DecisionKind, PolicyId, PolicyReason, PolicyVerdict, TacticalPolicy};
use crate::features::DeckFeatures;

pub struct RegenerationWindowPolicy;

impl TacticalPolicy for RegenerationWindowPolicy {
    fn id(&self) -> PolicyId {
        PolicyId::RegenerationWindow
    }

    fn decision_kinds(&self) -> &'static [DecisionKind] {
        &[DecisionKind::ActivateAbility]
    }

    fn activation(
        &self,
        _features: &DeckFeatures,
        _state: &GameState,
        _player: PlayerId,
    ) -> Option<f32> {
        // activation-constant: window/shape check, deck-independent.
        Some(1.0)
    }

    fn verdict(&self, ctx: &PolicyContext<'_>) -> PolicyVerdict {
        let neutral = |kind: &'static str| PolicyVerdict::neutral(PolicyReason::new(kind));

        let GameAction::ActivateAbility {
            source_id,
            ability_index,
            ..
        } = &ctx.candidate.action
        else {
            return neutral("regeneration_window_na");
        };
        let state = ctx.state;
        let Some(source) = state.objects.get(source_id) else {
            return neutral("regeneration_window_na");
        };
        let Some(ability) = source.abilities.get(*ability_index) else {
            return neutral("regeneration_window_na");
        };
        if source.controller != ctx.ai_player {
            return neutral("regeneration_window_na");
        }
        let mut targets = Vec::new();
        if !regenerate_only(ability, &mut targets) {
            return neutral("regeneration_window_na");
        }

        if !matches!(state.waiting_for, WaitingFor::Priority { player } if player == ctx.ai_player)
        {
            return neutral("regeneration_window_not_quiet");
        }
        if !state.stack.is_empty() {
            if stack_spares_shield_targets(state, *source_id, &targets) {
                return PolicyVerdict::reject(
                    PolicyReason::new("regeneration_window_threat_elsewhere")
                        .with_fact("stack", state.stack.len() as i64),
                );
            }
            return neutral("regeneration_window_not_quiet");
        }

        // CR 510.2 + CR 704.5g: combat damage destroys without a priority window
        // in between, so a shield on a creature in combat has to come first.
        if targets
            .iter()
            .any(|filter| shield_can_reach_combatant(state, *source_id, filter))
        {
            return neutral("regeneration_window_combat");
        }

        PolicyVerdict::reject(
            PolicyReason::new("regeneration_window_no_threat")
                .with_fact("phase", state.phase as i64),
        )
    }
}

/// The whole ability is regeneration: no modes, no condition, every effect in
/// the chain is `Regenerate`. Collects the shield's target filters.
fn regenerate_only(ability: &AbilityDefinition, targets: &mut Vec<TargetFilter>) -> bool {
    ability.mode_abilities.is_empty()
        && ability.condition.is_none()
        && !mana_abilities::is_mana_ability(ability)
        && chain_regenerates_only(ability, targets)
}

fn chain_regenerates_only(ability: &AbilityDefinition, targets: &mut Vec<TargetFilter>) -> bool {
    let Effect::Regenerate { target, .. } = &*ability.effect else {
        return false;
    };
    targets.push(target.clone());
    ability.else_ability.is_none()
        && ability
            .sub_ability
            .as_deref()
            .is_none_or(|sub| chain_regenerates_only(sub, targets))
}

fn shield_can_reach_combatant(
    state: &GameState,
    source_id: ObjectId,
    filter: &TargetFilter,
) -> bool {
    let Some(combat) = state.combat.as_ref() else {
        return false;
    };
    let in_combat = |id: ObjectId| {
        combat.attackers.iter().any(|a| a.object_id == id)
            || combat.blocker_to_attacker.contains_key(&id)
    };
    if matches!(filter, TargetFilter::SelfRef) {
        return in_combat(source_id);
    }
    let filter_ctx = FilterContext::from_source(state, source_id);
    state
        .battlefield
        .iter()
        .copied()
        .any(|id| in_combat(id) && matches_target_filter(state, id, filter, &filter_ctx))
}

/// CR 701.19a: true when no object on the stack can destroy anything the
/// shield could protect. Each entry must be built only from beneficial effects
/// and destroy/damage instructions bound to announced object targets, and none
/// of those targets may be a legal target of the shield. Any other shape — a
/// sweeper, an untargeted or contextual instruction — answers `false`.
fn stack_spares_shield_targets(
    state: &GameState,
    source_id: ObjectId,
    shield_filters: &[TargetFilter],
) -> bool {
    let filter_ctx = FilterContext::from_source(state, source_id);
    let shield_reaches = |id: ObjectId| {
        shield_filters.iter().any(|filter| match filter {
            TargetFilter::SelfRef => id == source_id,
            filter => matches_target_filter(state, id, filter, &filter_ctx),
        })
    };
    state.stack.iter().all(|entry| {
        let ability = match &entry.kind {
            StackEntryKind::Spell { ability: None, .. } => return true,
            StackEntryKind::Spell {
                ability: Some(ability),
                ..
            }
            | StackEntryKind::ActivatedAbility { ability, .. }
            | StackEntryKind::TriggeredAbility { ability, .. } => ability,
            _ => return false,
        };
        let mut nodes = Vec::new();
        collect_chain(ability, &mut nodes);
        let object_targets: Vec<ObjectId> = nodes
            .iter()
            .flat_map(|node| node.targets.iter())
            .filter_map(|t| match t {
                TargetRef::Object(id) => Some(*id),
                TargetRef::Player(_) => None,
            })
            .collect();
        nodes.iter().all(|node| match &node.effect {
            Effect::Destroy { target, .. } | Effect::DealDamage { target, .. } => {
                matches!(target, TargetFilter::Typed(_) | TargetFilter::ParentTarget)
                    && !object_targets.is_empty()
            }
            effect => effect_polarity(effect) == EffectPolarity::Beneficial,
        }) && !object_targets.iter().any(|id| shield_reaches(*id))
    })
}

fn collect_chain<'a>(ability: &'a ResolvedAbility, out: &mut Vec<&'a ResolvedAbility>) {
    out.push(ability);
    if let Some(sub) = ability.sub_ability.as_deref() {
        collect_chain(sub, out);
    }
    if let Some(other) = ability.else_ability.as_deref() {
        collect_chain(other, out);
    }
}
