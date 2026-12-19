//! MagicFinder: die-roll result-table rows the main pipeline leaves as gaps.
//!
//! Runs over the finished parse (abilities and trigger bodies). Two shapes:
//!
//! * CR 706.3a + CR 111.1: a row "Create two of those tokens" refers to the
//!   token an EARLIER row of the same table creates (Swarming Goblins, Delina).
//!   The row is rewritten as a clone of that row's token effect with the row's
//!   count, through the shared `rewrite_those_tokens_from_antecedent` authority.
//! * CR 706.3a + CR 608.2c: "You may roll again" in a row (Delina, Wild Mage)
//!   is the optional "repeat this process" directive. The directive node is
//!   the existing `RuntimeHandled { RepeatProcess }`; the chain root loops on
//!   `RepeatDirectiveReached`, so the roll (and its table) runs again only when
//!   that row was reached and the controller accepted.
use crate::parser::oracle_nom::error::OracleError;
use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, DieResultBranch, Effect,
    EffectOutcomeSignal, RepeatContinuation, RuntimeHandler,
};
use nom::branch::alt;
use nom::bytes::complete::{tag, take_until};
use nom::combinator::{eof, opt, value};
use nom::Parser;

use super::lower::rewrite_those_tokens_from_antecedent;

/// Returns true when a "roll again" directive was installed in this chain, so
/// the caller marks the chain root as a loop.
fn fix_chain(def: &mut AbilityDefinition) -> bool {
    absorb_parity_rows(def);
    let mut repeat = false;
    if let Effect::RollDie { results, .. } = &mut *def.effect {
        for i in 0..results.len() {
            // CR 111.1: the antecedent is the nearest earlier row whose own
            // effect creates a token.
            let antecedent = (0..i).rev().find_map(|j| {
                let effect = &*results[j].effect.effect;
                matches!(effect, Effect::Token { .. } | Effect::CopyTokenOf { .. })
                    .then(|| effect.clone())
            });
            let row = &mut results[i].effect;
            if let Some(antecedent) = antecedent {
                rewrite_those_tokens_from_antecedent(&mut row.effect, &antecedent);
            }
            repeat |= install_roll_again(row);
        }
    }
    if let Some(sub) = def.sub_ability.as_deref_mut() {
        repeat |= fix_chain(sub);
    }
    repeat
}

/// CR 608.2c: replace a "roll again" gap in this row's chain with the repeat
/// directive, keeping its "you may" (`optional`).
fn install_roll_again(def: &mut AbilityDefinition) -> bool {
    let mut found = false;
    let mut node = Some(def);
    while let Some(cur) = node {
        let is_roll_again = cur
            .effect
            .unimplemented_description()
            .map(|d| {
                d.trim()
                    .trim_end_matches('.')
                    .eq_ignore_ascii_case("roll again")
            })
            .unwrap_or(false);
        if is_roll_again {
            *cur.effect = Effect::RuntimeHandled {
                handler: RuntimeHandler::RepeatProcess,
            };
            // Shown on the "you may" prompt (`OptionalEffectChoice.description`).
            cur.description = Some("Roll again".to_string());
            found = true;
        }
        node = cur.sub_ability.as_deref_mut();
    }
    found
}

fn fix_root(def: &mut AbilityDefinition) {
    if fix_chain(def) && def.repeat_until.is_none() {
        def.repeat_until = Some(RepeatContinuation::WhileCondition {
            condition: Box::new(AbilityCondition::EffectOutcome {
                signal: EffectOutcomeSignal::RepeatDirectiveReached,
            }),
            max_iterations: None,
        });
    }
}

pub(crate) fn fix_die_tables(
    abilities: &mut [AbilityDefinition],
    triggers: &mut [crate::types::ability::TriggerDefinition],
) {
    for ability in abilities {
        fix_root(ability);
    }
    for trigger in triggers {
        if let Some(execute) = trigger.execute.as_deref_mut() {
            fix_root(execute);
        }
    }
}

/// CR 706.2 + CR 706.4: "roll X six-sided dice. For each odd result, <A>. For
/// each even result, <B>." (Clown Car) — every die is read on its own, so the
/// sentences are a per-face results table: odd faces run A, even faces run B.
/// Only taken when the roll has no table yet and each sentence parses whole.
fn absorb_parity_rows(def: &mut AbilityDefinition) {
    let sides = match &*def.effect {
        Effect::RollDie { results, sides, .. } if results.is_empty() => *sides,
        _ => return,
    };
    let mut rows: Vec<(u8, AbilityDefinition)> = Vec::new();
    while let Some(mut sub) = def.sub_ability.take() {
        let row = sub.effect.unimplemented_description().and_then(|desc| {
            let lower = desc.to_ascii_lowercase();
            let (parity, body) =
                leading_parity_row(desc, &lower).or_else(|| trailing_parity_row(desc, &lower))?;
            let parsed = super::lower_ability_ir(&super::parse_ability_ir_standalone(
                body,
                AbilityKind::Spell,
            ));
            (!chain_has_gap(&parsed)).then_some((parity, parsed))
        });
        match row {
            Some(row) => {
                def.sub_ability = sub.sub_ability.take();
                rows.push(row);
            }
            None => {
                def.sub_ability = Some(sub);
                break;
            }
        }
    }
    if rows.is_empty() {
        return;
    }
    if let Effect::RollDie { results, .. } = &mut *def.effect {
        for face in 1..=sides {
            for (parity, effect) in &rows {
                if face % 2 == *parity {
                    results.push(DieResultBranch {
                        min: face,
                        max: face,
                        effect: Box::new(effect.clone()),
                    });
                }
            }
        }
    }
}

/// "For each odd result, <body>." — the parity first (Clown Car).
fn leading_parity_row<'a>(desc: &'a str, lower: &str) -> Option<(u8, &'a str)> {
    let (rest, parity) = alt((
        value(1u8, tag::<_, _, OracleError<'_>>("for each odd result, ")),
        value(0u8, tag("for each even result, ")),
    ))
    .parse(lower)
    .ok()?;
    let body = desc
        .get(desc.len() - rest.len()..)?
        .trim()
        .trim_end_matches('.');
    Some((parity, body))
}

/// "<body> for each even result." — the parity last (Luck Bobblehead: "Create
/// a tapped Treasure token for each even result").
fn trailing_parity_row<'a>(desc: &'a str, lower: &str) -> Option<(u8, &'a str)> {
    let (_, (body, _, parity, _, _, _)) = (
        take_until::<_, _, OracleError<'_>>(" for each "),
        tag(" for each "),
        alt((value(1u8, tag("odd")), value(0u8, tag("even")))),
        tag(" result"),
        opt(tag(".")),
        eof,
    )
        .parse(lower)
        .ok()?;
    Some((parity, desc.get(..body.len())?.trim()))
}

fn chain_has_gap(def: &AbilityDefinition) -> bool {
    def.effect.unimplemented_description().is_some()
        || def.sub_ability.as_deref().is_some_and(chain_has_gap)
}
