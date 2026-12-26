//! Beneficial Aura with nobody of the robot's to wear it (MagicFinder "jogada ruim do
//! robô" 5120b91b, 25/12/2026). With no creature of its own, the robot cast Angelic
//! Destiny ("Enchanted creature gets +4/+4, has flying and first strike, and is an Angel
//! in addition to its other types.") in its second main phase; the only creatures were
//! the opponent's Zombie tokens, so one of them became an 8/8.
//!
//! CR 303.4a: an Aura spell targets the object it will enchant. `anti_self_harm` charges
//! this as a soft penalty, but under search a soft penalty does not hold the cast: the
//! search scored giving the Aura away above passing. The mirror of `mf_flags_1125b` (a
//! harmful Aura on the robot's own side). Rejects only on proof, and keeps the action
//! otherwise (fail open):
//! - every static of the Aura applies to its host and only improves it (a positive P/T
//!   bonus, an evergreen keyword, a creature type). Restrictions ("can't attack you"),
//!   control changes and base P/T overrides are not proof;
//! - the Aura has no activated ability or replacement, and its only trigger, if any,
//!   returns the Aura itself to hand;
//! - the engine's legal hosts are all controlled by opponents;
//! - nothing the robot controls rewards the cast or an entering permanent.

use engine::game::filter::{matches_target_filter, FilterContext};
use engine::game::functioning_abilities::battlefield_active_triggers;
use engine::game::game_object::GameObject;
use engine::game::players::is_opponent;
use engine::game::targeting::find_legal_targets;
use engine::types::ability::{ContinuousModification, Effect, TargetFilter, TargetRef};
use engine::types::actions::GameAction;
use engine::types::keywords::Keyword;
use engine::types::statics::StaticMode;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

use super::GateDecision;
use crate::policies::context::PolicyContext;
use crate::policies::effect_classify::filter_is_attached_host;

/// Whether the modification can only help the creature it is applied to. A closed list:
/// anything else is not proof.
fn only_improves_the_host(modification: &ContinuousModification) -> bool {
    match modification {
        ContinuousModification::AddPower { value }
        | ContinuousModification::AddToughness { value } => *value >= 0,
        ContinuousModification::AddSubtype { .. } => true,
        ContinuousModification::AddKeyword { keyword } => matches!(
            keyword,
            Keyword::Flying
                | Keyword::FirstStrike
                | Keyword::DoubleStrike
                | Keyword::Deathtouch
                | Keyword::Haste
                | Keyword::Hexproof
                | Keyword::Indestructible
                | Keyword::Lifelink
                | Keyword::Menace
                | Keyword::Reach
                | Keyword::Trample
                | Keyword::Vigilance
        ),
        _ => false,
    }
}

fn is_a_pure_gift(aura: &GameObject) -> bool {
    let mut statics = aura.static_definitions.iter_unchecked().peekable();
    statics.peek().is_some()
        && statics.all(|stat| {
            matches!(stat.mode, StaticMode::Continuous)
                && stat.affected.as_ref().is_some_and(filter_is_attached_host)
                && !stat.modifications.is_empty()
                && stat.modifications.iter().all(only_improves_the_host)
        })
        && aura.abilities.is_empty()
        && aura
            .replacement_definitions
            .iter_unchecked()
            .next()
            .is_none()
        && aura.trigger_definitions.iter_unchecked().all(|entry| {
            entry.definition.execute.as_deref().is_some_and(|execute| {
                execute.sub_ability.is_none()
                    && matches!(
                        &*execute.effect,
                        Effect::Bounce {
                            target: TargetFilter::SelfRef,
                            ..
                        }
                    )
            })
        })
}

/// Constellation and the like: the Aura entering pays the robot something. Seraph
/// Sanctuary, on the recorded board, only pays for an Angel.
pub(super) fn rewards_an_entering_aura(ctx: &PolicyContext<'_>, aura: &GameObject) -> bool {
    battlefield_active_triggers(ctx.state).any(|(source, active)| {
        source.controller == ctx.ai_player
            && active.definition.mode == TriggerMode::ChangesZone
            && active.definition.destination == Some(Zone::Battlefield)
            && active.definition.valid_card.as_ref().is_none_or(|filter| {
                matches_target_filter(
                    ctx.state,
                    aura.id,
                    filter,
                    &FilterContext::from_source(ctx.state, source.id),
                )
            })
    })
}

/// `CastSpell` of an Aura that only improves its host, with only opponents' permanents
/// to enchant.
pub(super) fn assess_aura_gift_to_an_opponent(ctx: &PolicyContext<'_>) -> Option<GateDecision> {
    let GameAction::CastSpell { .. } = &ctx.candidate.action else {
        return None;
    };
    let aura = ctx.cast_facts()?.object;
    if !aura.card_types.subtypes.iter().any(|s| s == "Aura") || !is_a_pure_gift(aura) {
        return None;
    }
    let filter = aura.keywords.iter().find_map(|keyword| match keyword {
        Keyword::Enchant(filter) => Some(filter),
        _ => None,
    })?;
    let hosts = find_legal_targets(ctx.state, filter, ctx.ai_player, aura.id);
    let only_opponents = !hosts.is_empty()
        && hosts.iter().all(|host| match host {
            TargetRef::Object(id) => ctx
                .state
                .objects
                .get(id)
                .is_some_and(|object| is_opponent(ctx.state, ctx.ai_player, object.controller)),
            TargetRef::Player(_) => false,
        });
    if !only_opponents || super::mf_flags_1124::controls_cast_trigger(ctx.state, ctx.ai_player) {
        return None;
    }
    if rewards_an_entering_aura(ctx, aura) {
        return None;
    }
    if std::env::var_os("MF_GATE_TRACE").is_some() {
        eprintln!(
            "mf_flags_1225d reject {:?}: only opponents' creatures to enchant",
            aura.name
        );
    }
    Some(GateDecision::Reject)
}
