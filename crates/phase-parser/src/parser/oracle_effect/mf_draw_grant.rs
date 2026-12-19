//! MagicFinder: a play grant that follows a one-shot draw replacement.
//!
//! "The next time they would draw a card this turn, instead they exile the top
//! card of their library. They may play it this turn." (Urabrask, Heretic
//! Praetor). The grant's "it" is the card the SUBSTITUTE exiles, which only
//! exists once the replaced draw happens. Left as the creating ability's next
//! instruction it would run at once, over a tracked set the substitute has not
//! published yet. CR 614.6 + CR 608.2c: the grant belongs to the substitute, so
//! it is moved to the end of the replacement body's chain.
use crate::types::ability::{
    AbilityDefinition, CastingPermission, Effect, TargetFilter, TriggerDefinition,
};

/// Runs over the finished parse (abilities and trigger bodies).
pub(crate) fn fold_draw_replacement_play_grants(
    abilities: &mut [AbilityDefinition],
    triggers: &mut [TriggerDefinition],
) {
    for def in abilities.iter_mut() {
        fold_chain(def);
    }
    for trigger in triggers.iter_mut() {
        if let Some(execute) = trigger.execute.as_deref_mut() {
            fold_chain(execute);
        }
    }
}

fn fold_chain(def: &mut AbilityDefinition) {
    let substitute_exiles = matches!(
        &*def.effect,
        Effect::CreateDrawReplacement { replacement_effect, .. }
            if chain_ends_in_exile(replacement_effect)
    );
    if substitute_exiles && def.sub_ability.as_deref().is_some_and(is_exile_play_grant) {
        let mut grant = def.sub_ability.take().expect("checked above");
        def.sub_ability = grant.sub_ability.take();
        if let Effect::CreateDrawReplacement {
            replacement_effect, ..
        } = &mut *def.effect
        {
            let mut tail = &mut **replacement_effect;
            while tail.sub_ability.is_some() {
                tail = tail.sub_ability.as_deref_mut().expect("checked above");
            }
            tail.sub_ability = Some(grant);
        }
    }
    if let Some(sub) = def.sub_ability.as_deref_mut() {
        fold_chain(sub);
    }
    if let Some(els) = def.else_ability.as_deref_mut() {
        fold_chain(els);
    }
}

/// CR 406.3: the substitute's last instruction exiles cards from a library.
fn chain_ends_in_exile(def: &AbilityDefinition) -> bool {
    match def.sub_ability.as_deref() {
        Some(next) => chain_ends_in_exile(next),
        None => matches!(&*def.effect, Effect::ExileTop { .. }),
    }
}

/// CR 611.2a: a play-from-exile grant over "the card(s) exiled this way".
fn is_exile_play_grant(def: &AbilityDefinition) -> bool {
    matches!(
        &*def.effect,
        Effect::GrantCastingPermission {
            permission: CastingPermission::PlayFromExile { .. },
            target: TargetFilter::TrackedSet { .. },
            ..
        }
    )
}
