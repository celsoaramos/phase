//! Removal spent on a textless creature another target dominates (MagicFinder
//! "jogada ruim do robô" 6d73a1eb and 738d5744: March of Otherworldly Light and
//! Path to Exile on a token while the player had creatures with abilities).
//! `mf_flags_1222b` covers removal that hands back a land aimed at a 1-power token;
//! this covers every destroy/exile, by dominance instead of size.
//!
//! Proof: both are opposing creatures and legal targets of the same selection; the
//! chosen one has no ability of any kind, and the other has at least its power, its
//! toughness and its keywords plus an ability of its own. Removing the other always
//! leaves the opponent with less. Fails open on a declared combat (which body attacks
//! matters more than which is better), a target that would survive or come back
//! (indestructible, undying, persist), one with a leaves-the-battlefield trigger, and
//! any creature with counters or attachments on the chosen side.

use engine::ai_support::current_target_selection_targets;
use engine::game::game_object::GameObject;
use engine::game::players;
use engine::types::ability::{Effect, TargetRef};
use engine::types::card_type::CoreType;
use engine::types::keywords::KeywordKind;
use engine::types::zones::Zone;

use super::mf_flags_1116::reads_leaving;
use crate::policies::context::PolicyContext;
use crate::policies::stack_awareness::can_be_destroyed;

/// The one battlefield removal of the ability: `Some(true)` for a destroy,
/// `Some(false)` for an exile.
fn removal_destroys(effects: &[&Effect]) -> Option<bool> {
    let mut removals = effects.iter().filter_map(|effect| match effect {
        Effect::Destroy { .. } => Some(true),
        Effect::ChangeZone {
            origin: None | Some(Zone::Battlefield),
            destination: Zone::Exile,
            ..
        } => Some(false),
        _ => None,
    });
    let first = removals.next()?;
    removals.next().is_none().then_some(first)
}

fn opposing_creature<'a>(ctx: &PolicyContext<'a>, target: &TargetRef) -> Option<&'a GameObject> {
    let TargetRef::Object(id) = target else {
        return None;
    };
    ctx.state.objects.get(id).filter(|object| {
        object.zone == Zone::Battlefield
            && object.card_types.core_types.contains(&CoreType::Creature)
            && players::is_opponent(ctx.state, ctx.ai_player, object.controller)
    })
}

fn has_text(object: &GameObject) -> bool {
    !object.abilities.is_empty()
        || object.trigger_definitions.iter_unchecked().next().is_some()
        || object.static_definitions.iter_unchecked().next().is_some()
}

/// The creature stays gone and gives nothing for leaving.
fn leaves_for_good(object: &GameObject, destroys: bool) -> bool {
    (!destroys || can_be_destroyed(object))
        && !object.has_keyword_kind(KeywordKind::Undying)
        && !object.has_keyword_kind(KeywordKind::Persist)
        && !object.trigger_definitions.iter_unchecked().any(|entry| {
            reads_leaving(&entry.definition.mode)
                && entry.definition.destination != Some(Zone::Battlefield)
        })
}

fn dominates(better: &GameObject, worse: &GameObject) -> bool {
    has_text(better)
        && worse.keywords.iter().all(|k| better.keywords.contains(k))
        && matches!(
            (better.power, better.toughness, worse.power, worse.toughness),
            (Some(bp), Some(bt), Some(wp), Some(wt)) if bp >= wp && bt >= wt
        )
}

/// The chosen creature is dominated by another legal target of the same removal.
pub(super) fn reject_target(ctx: &PolicyContext<'_>, target: &TargetRef) -> bool {
    let Some(worse) = opposing_creature(ctx, target) else {
        return false;
    };
    if has_text(worse)
        || worse.card_types.core_types.as_slice() != [CoreType::Creature]
        || !worse.counters.is_empty()
        || !worse.attachments.is_empty()
        || ctx.state.combat.is_some()
    {
        return false;
    }
    let Some(destroys) = removal_destroys(&ctx.effects()) else {
        return false;
    };
    current_target_selection_targets(ctx.state).is_some_and(|legal| {
        legal.iter().any(|other| {
            other != target
                && opposing_creature(ctx, other).is_some_and(|better| {
                    better.controller == worse.controller
                        && leaves_for_good(better, destroys)
                        && dominates(better, worse)
                })
        })
    })
}
