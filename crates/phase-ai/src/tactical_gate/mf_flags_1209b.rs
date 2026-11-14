//! Engine permanent spent to save a minor creature (MagicFinder "jogada ruim do
//! robô" d20f82f0, 09/12/2026). In its own declare blockers step the robot
//! (Mono-Green Landfall) activated Sapling Nursery ("{1}{G}, Exile this
//! enchantment: Treefolk and Forests you control gain indestructible until end
//! of turn.") only to keep an animated 2/2 Forest, blocked by a 4/4, alive. The
//! Nursery's landfall trigger ("create a 3/4 green Treefolk creature token with
//! reach") was worth far more than one land creature.
//!
//! CR 602.2 + CR 118.3: the exile is a cost; the permanent and every trigger it
//! would fire later are gone whether or not the protection mattered. CR 510.1 +
//! CR 702.12b: indestructible only matters for creatures that would otherwise
//! be destroyed. With blockers declared (CR 509.1) and nothing of the
//! opponent's on the stack, the creatures at risk are exactly the ones in
//! combat facing lethal combat damage.
//!
//! The gate rejects only what it can PROVE: a self-exile or self-sacrifice
//! activation of a noncreature, nonland permanent that has a triggered ability,
//! whose whole effect is until-end-of-turn protection, when at most one minor
//! creature of the robot (power 2 or less and a token, a land or mana value 2 or
//! less) faces lethal combat damage. Anything else keeps the action.

use engine::game::players::is_opponent;
use engine::types::ability::{AbilityCost, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;

use super::GateDecision;
use crate::policies::context::PolicyContext;

/// `ActivateAbility` that exiles or sacrifices an engine permanent for
/// protection that saves at most one minor creature.
pub(super) fn assess_engine_spent_on_minor_save(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    if !matches!(ctx.decision.waiting_for, WaitingFor::Priority { .. }) {
        return None;
    }
    let GameAction::ActivateAbility {
        source_id,
        ability_index,
        ..
    } = &ctx.candidate.action
    else {
        return None;
    };
    let source = ctx.state.objects.get(source_id)?;
    if source.controller != ctx.ai_player || !ctx.state.battlefield.contains(source_id) {
        return None;
    }
    let types = &source.card_types.core_types;
    if types
        .iter()
        .any(|t| matches!(t, CoreType::Creature | CoreType::Land))
    {
        return None;
    }
    // An engine: something it would keep doing later.
    source.trigger_definitions.iter_unchecked().next()?;
    let ability = source.abilities.get(*ability_index)?;
    if !spends_source(ability.cost.as_ref()?) || ability.sub_ability.is_some() {
        return None;
    }
    if !super::mf_flags_1126b::is_protection_only(&ability.effect) {
        return None;
    }
    // A spell or ability of the opponent's on the stack may be what the
    // protection answers: no proof.
    if ctx
        .state
        .stack
        .iter()
        .any(|entry| is_opponent(ctx.state, ctx.ai_player, entry.controller))
    {
        return None;
    }
    let at_risk = creatures_facing_lethal_combat_damage(ctx)?;
    let minor = match at_risk.as_slice() {
        [] => true,
        [only] => is_minor(ctx, *only),
        _ => false,
    };
    if !minor {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1209b reject {:?}: spends an engine permanent to save {:?}",
            source.name, at_risk
        );
    }
    Some(GateDecision::Reject)
}

/// Does `cost` exile or sacrifice the source itself?
fn spends_source(cost: &AbilityCost) -> bool {
    match cost {
        AbilityCost::Composite { costs } => costs.iter().any(spends_source),
        AbilityCost::Exile {
            filter: Some(TargetFilter::SelfRef),
            ..
        } => true,
        AbilityCost::Sacrifice(sacrifice) => matches!(sacrifice.target, TargetFilter::SelfRef),
        _ => false,
    }
}

/// The robot's creatures in combat that the declared blocks would kill.
/// `None` when that cannot be read yet (no combat, or blocks not declared).
fn creatures_facing_lethal_combat_damage(ctx: &PolicyContext<'_>) -> Option<Vec<ObjectId>> {
    let combat = ctx.state.combat.as_ref()?;
    if !matches!(ctx.state.phase, Phase::DeclareBlockers) {
        return None;
    }
    let mut at_risk = Vec::new();
    for attacker in &combat.attackers {
        let blockers = combat
            .blocker_assignments
            .get(&attacker.object_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let attacker_is_ours = ctx
            .state
            .objects
            .get(&attacker.object_id)
            .is_some_and(|o| o.controller == ctx.ai_player);
        if attacker_is_ours {
            if lethal_from(ctx, attacker.object_id, blockers) {
                at_risk.push(attacker.object_id);
            }
        } else {
            for blocker in blockers {
                let ours = ctx
                    .state
                    .objects
                    .get(blocker)
                    .is_some_and(|o| o.controller == ctx.ai_player);
                if ours && lethal_from(ctx, *blocker, &[attacker.object_id]) {
                    at_risk.push(*blocker);
                }
            }
        }
    }
    Some(at_risk)
}

/// Would the combined power of `sources` destroy `victim` (CR 704.5g/h)?
/// Unknown characteristics count as lethal, so the gate stands down.
fn lethal_from(ctx: &PolicyContext<'_>, victim: ObjectId, sources: &[ObjectId]) -> bool {
    let Some(object) = ctx.state.objects.get(&victim) else {
        return true;
    };
    let Some(toughness) = object.toughness else {
        return true;
    };
    let mut damage = 0_i64;
    for id in sources {
        let Some(source) = ctx.state.objects.get(id) else {
            return true;
        };
        let power = i64::from(source.power.unwrap_or(0).max(0));
        if power > 0 && source.has_keyword(&Keyword::Deathtouch) {
            return true;
        }
        damage += power;
    }
    damage > 0 && damage + i64::from(object.damage_marked) >= i64::from(toughness)
}

/// Power 2 or less and a token, a land, or mana value 2 or less.
fn is_minor(ctx: &PolicyContext<'_>, id: ObjectId) -> bool {
    let Some(object) = ctx.state.objects.get(&id) else {
        return false;
    };
    object.power.unwrap_or(0) <= 2
        && (object.is_token
            || object.card_types.core_types.contains(&CoreType::Land)
            || object.effective_mana_value() <= 2)
}
