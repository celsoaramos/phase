//! MagicFinder: "X can't be greater than <quantity>" after a resolution-time
//! "you may pay {X}".
//!
//! "At the beginning of your end step, you may pay {X}. If you do, draw X
//! cards. X can't be greater than the amount of life you gained this turn."
//! (Shanna, Purifying Blade; Mortarion, Daemon Primarch). The limit sentence
//! is a separate clause, so the main pipeline leaves it as a gap and the
//! payment prompt would offer any X.
//!
//! CR 107.3f: the X in that payment is chosen as the ability resolves. Paying
//! `{X}` with X = n is paying `{1}` n times (CR 118.1), so the payment is
//! rewritten to the per-unit form the payment authority already offers:
//! `PayCost { {1}, scale: Some(UpTo { max: <quantity> }) }`. CR 107.1c +
//! CR 608.2d: `UpTo` is "the player chooses any integer in 0..=max at
//! resolution"; the paid amount is bound back to the chain's X, so the
//! "draw X cards" rider reads the chosen value.
use crate::parser::oracle_nom::error::OracleError;
use crate::parser::oracle_nom::quantity::parse_quantity_ref;
use crate::types::ability::{
    AbilityCost, AbilityDefinition, Effect, QuantityExpr, QuantityRef, TriggerDefinition,
};
use crate::types::mana::{ManaCost, ManaCostShard};
use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{all_consuming, opt};
use nom::Parser;

/// Runs over the finished parse (abilities and trigger bodies).
pub(crate) fn fold_paid_x_caps(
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
    if let Some(units) = unannounced_x_units(&def.effect) {
        if let Some(cap) = take_cap_sentence(def) {
            if let Effect::PayCost { cost, scale, .. } = &mut *def.effect {
                *cost = AbilityCost::Mana {
                    cost: ManaCost::generic(units),
                };
                *scale = Some(QuantityExpr::up_to(QuantityExpr::Ref { qty: cap }));
            }
        }
    }
    if let Some(sub) = def.sub_ability.as_deref_mut() {
        fold_chain(sub);
    }
    if let Some(els) = def.else_ability.as_deref_mut() {
        fold_chain(els);
    }
}

/// CR 107.3f: a resolution-time payment of only `{X}` shards (`{X}`,
/// `{X}{X}`) — the number of `{1}` units one X stands for.
fn unannounced_x_units(effect: &Effect) -> Option<u32> {
    let Effect::PayCost {
        cost: AbilityCost::Mana {
            cost: ManaCost::Cost { shards, generic: 0 },
        },
        scale: None,
        ..
    } = effect
    else {
        return None;
    };
    if shards.is_empty() || !shards.iter().all(|s| matches!(s, ManaCostShard::X)) {
        return None;
    }
    u32::try_from(shards.len()).ok()
}

/// Unlinks the first later clause of this chain that is the limit sentence,
/// stopping at the next payment (its X is a different one).
fn take_cap_sentence(head: &mut AbilityDefinition) -> Option<QuantityRef> {
    let mut cur = head;
    loop {
        let next = cur.sub_ability.as_deref()?;
        if let Some(cap) = cap_sentence(next) {
            let mut removed = cur.sub_ability.take()?;
            cur.sub_ability = removed.sub_ability.take();
            return Some(cap);
        }
        if matches!(&*next.effect, Effect::PayCost { .. }) {
            return None;
        }
        cur = cur.sub_ability.as_deref_mut()?;
    }
}

/// "X can't be greater than <quantity>" left as an unconditional gap.
fn cap_sentence(def: &AbilityDefinition) -> Option<QuantityRef> {
    let Effect::Unimplemented { description, .. } = &*def.effect else {
        return None;
    };
    if def.condition.is_some() || def.else_ability.is_some() {
        return None;
    }
    let lower = description.as_deref()?.to_lowercase();
    let parsed: Result<_, nom::Err<OracleError<'_>>> = all_consuming((
        alt((tag("x can't"), tag("x cannot"), tag("x can’t"))),
        tag(" be greater than "),
        parse_quantity_ref,
        opt(tag(".")),
    ))
    .parse(lower.as_str());
    parsed.ok().map(|(_, (_, _, cap, _))| cap)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::oracle::parse_oracle_text;
    use crate::types::ability::{PlayerScope, TurnWindow};

    fn end_step_payment(oracle: &str) -> Effect {
        let parsed = parse_oracle_text(oracle, "Probe", &[], &["Creature".to_string()], &[]);
        let trigger = parsed.triggers.first().expect("one trigger");
        let execute = trigger.execute.as_deref().expect("trigger body");
        let mut node = Some(execute);
        while let Some(def) = node {
            assert!(
                !matches!(&*def.effect, Effect::Unimplemented { .. }),
                "no gap may remain: {:?}",
                def.effect
            );
            node = def.sub_ability.as_deref();
        }
        (*execute.effect).clone()
    }

    #[test]
    fn x_cap_after_pay_x_becomes_bounded_per_unit_payment() {
        for (oracle, cap) in [
            (
                "At the beginning of your end step, you may pay {X}. If you do, draw X cards. X can't be greater than the amount of life you gained this turn.",
                QuantityRef::LifeGainedThisTurn {
                    player: PlayerScope::Controller,
                },
            ),
            (
                "At the beginning of your end step, you may pay {X}. If you do, create X 2/2 black Astartes Warrior creature tokens with menace. X can't be greater than the amount of life you lost this turn.",
                QuantityRef::LifeLost {
                    player: PlayerScope::Controller,
                    window: TurnWindow::ThisTurn,
                },
            ),
        ] {
            let Effect::PayCost { cost, scale, .. } = end_step_payment(oracle) else {
                panic!("expected a payment");
            };
            assert_eq!(
                cost,
                AbilityCost::Mana {
                    cost: ManaCost::generic(1)
                }
            );
            assert_eq!(
                scale,
                Some(QuantityExpr::up_to(QuantityExpr::Ref { qty: cap }))
            );
        }
    }

    #[test]
    fn pay_x_without_cap_sentence_keeps_unannounced_x() {
        let Effect::PayCost { cost, scale, .. } = end_step_payment(
            "At the beginning of your end step, you may pay {X}. If you do, draw X cards.",
        ) else {
            panic!("expected a payment");
        };
        assert_eq!(scale, None);
        assert!(matches!(
            cost,
            AbilityCost::Mana {
                cost: ManaCost::Cost { ref shards, generic: 0 }
            } if shards == &vec![ManaCostShard::X]
        ));
    }
}
