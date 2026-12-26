//! Power-reducing Aura spent on a harmless creature (MagicFinder "jogada ruim do robô"
//! 2b328b94, handled 26/12/2026). In its own upkeep the robot cast Aether Meltdown
//! ("Enchanted creature gets -4/-0.") with a 1/1 as the opponent's only creature: a card
//! spent to save one damage a turn, gone when the first real threat arrives.
//!
//! Rejects only on proof, and keeps the action otherwise (fail open):
//! - every static of the Aura applies to its host and does nothing but lower its power
//!   ("can't block", "loses all abilities" and the like are worth casting on a 1/1);
//! - the reduction is at least [`MIN_REDUCTION`], and every creature an opponent controls
//!   that the Aura may enchant has at most [`HARMLESS_POWER`] power;
//! - the only thing its triggers do is give energy: an Aura that also draws, damages or
//!   destroys is cast for that;
//! - nothing the robot controls rewards the cast or the Aura entering.

use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{ContinuousModification, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::keywords::Keyword;
use engine::types::statics::StaticMode;

use super::GateDecision;
use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::filter_is_attached_host;

/// Power a creature may have and still not be worth an Aura that only lowers power.
const HARMLESS_POWER: i32 = 1;
/// Below this the Aura is as small as the creature, and the gate has nothing to say.
const MIN_REDUCTION: i32 = 2;

/// How much power the Aura takes from its host, when that is all it does.
fn pure_power_reduction(aura: &GameObject) -> Option<i32> {
    let mut reduction = 0;
    for stat in aura.static_definitions.iter_unchecked() {
        if !matches!(stat.mode, StaticMode::Continuous)
            || !stat.affected.as_ref().is_some_and(filter_is_attached_host)
        {
            return None;
        }
        for modification in &stat.modifications {
            match modification {
                ContinuousModification::AddPower { value } if *value <= 0 => reduction -= value,
                ContinuousModification::AddToughness { value: 0 } => {}
                _ => return None,
            }
        }
    }
    let only_energy = aura.trigger_definitions.iter_unchecked().all(|entry| {
        entry.definition.execute.as_deref().is_some_and(|execute| {
            execute.sub_ability.is_none() && matches!(&*execute.effect, Effect::GainEnergy { .. })
        })
    });
    (only_energy && reduction >= MIN_REDUCTION).then_some(reduction)
}

/// `CastSpell` of an Aura that only lowers power, with only harmless opposing creatures.
pub(super) fn assess_power_aura_on_harmless_creatures(
    ctx: &PolicyContext<'_>,
) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    let aura = ctx.cast_facts()?.object;
    if !aura.card_types.subtypes.iter().any(|s| s == "Aura") {
        return None;
    }
    let reduction = pure_power_reduction(aura)?;
    let filter = aura.keywords.iter().find_map(|keyword| match keyword {
        Keyword::Enchant(filter) => Some(filter),
        _ => None,
    })?;
    let worth_it = find_legal_targets(ctx.state, filter, ctx.ai_player, aura.id)
        .into_iter()
        .filter_map(|target| match target {
            TargetRef::Object(id) => ctx.state.objects.get(&id),
            TargetRef::Player(_) => None,
        })
        .filter(|object| is_opponent(ctx.state, ctx.ai_player, object.controller))
        .any(|object| object.power.unwrap_or(0) > HARMLESS_POWER);
    if worth_it
        || super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player)
        || super::mf_flags_1225d::rewards_an_entering_aura(ctx, aura)
    {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1226 reject {:?}: -{reduction}/-0 with only harmless creatures to enchant",
            aura.name
        );
    }
    Some(GateDecision::Reject)
}
