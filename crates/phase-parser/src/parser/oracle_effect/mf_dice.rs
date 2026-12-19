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
use crate::parser::oracle_nom::primitives as nom_primitives;
use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, DieResultBranch, Effect, EffectOutcomeSignal,
    RepeatContinuation, RuntimeHandler, TargetFilter,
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
    oracle_text: &str,
    extracted_keywords: &mut Vec<crate::types::keywords::Keyword>,
) {
    let bullets = indicated_ability_bullets(oracle_text);
    let mut table_grants = Vec::new();
    for ability in abilities {
        table_grants.extend(absorb_indicated_ability_rows(ability, &bullets));
        fix_root(ability);
    }
    for trigger in triggers {
        if let Some(execute) = trigger.execute.as_deref_mut() {
            table_grants.extend(absorb_indicated_ability_rows(execute, &bullets));
            fix_root(execute);
        }
    }
    // CR 702.1: a bullet of an absorbed "indicated ability" table is part of
    // the roll's text, not a keyword line of the card — the line splitter read
    // "• 5 — flying" as a keyword line, so drop one such keyword per absorbed
    // bullet (a keyword the card also prints on its own line keeps its entry).
    for granted in table_grants {
        if let Some(pos) = extracted_keywords.iter().position(|k| *k == granted) {
            extracted_keywords.remove(pos);
        }
    }
}

/// The bullet table "• N — <ability>" printed under a roll whose text says "it
/// gains the indicated ability" (Celebr-8000), as `(face, ability text)`.
fn indicated_ability_bullets(oracle_text: &str) -> Vec<(u8, String)> {
    oracle_text
        .lines()
        .filter_map(|line| {
            let (ability, (_, face, _)) = (
                tag::<_, _, OracleError<'_>>("• "),
                nom_primitives::parse_number,
                tag(" — "),
            )
                .parse(line.trim())
                .ok()?;
            let ability = ability.trim().trim_end_matches('.').trim();
            (!ability.is_empty()).then(|| (u8::try_from(face).ok(), ability.to_string()))
        })
        .filter_map(|(face, ability)| Some((face?, ability)))
        .collect()
}

/// CR 706.3a + CR 706.4: "For each other result, it gains the indicated ability
/// until end of turn." over the bullet table "• N — <ability>" (Celebr-8000):
/// every die is read on its own, so each bullet is a one-face row of the roll's
/// results table granting that ability to the source until end of turn. The
/// sentence is removed from the chain only when every bullet parses whole.
/// Returns the keywords the absorbed rows grant (empty when nothing was absorbed).
fn absorb_indicated_ability_rows(
    def: &mut AbilityDefinition,
    bullets: &[(u8, String)],
) -> Vec<crate::types::keywords::Keyword> {
    if bullets.is_empty() || !matches!(&*def.effect, Effect::RollDie { .. }) {
        return Vec::new();
    }
    let Some(rows) = bullets
        .iter()
        .map(|(face, ability)| {
            let body = format!("~ gains {ability} until end of turn");
            let parsed = super::lower_ability_ir(&super::parse_ability_ir_standalone(
                &body,
                AbilityKind::Spell,
            ));
            (!chain_has_gap(&parsed)).then(|| DieResultBranch {
                min: *face,
                max: *face,
                effect: Box::new(parsed),
            })
        })
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    // Unlink the "indicated ability" sentence from the roll's chain.
    let mut cursor: &mut AbilityDefinition = def;
    loop {
        let is_indicated = cursor.sub_ability.as_deref().is_some_and(|sub| {
            sub.effect
                .unimplemented_description()
                .is_some_and(is_indicated_ability_sentence)
        });
        if is_indicated {
            let mut removed = cursor.sub_ability.take().expect("checked above");
            cursor.sub_ability = removed.sub_ability.take();
            // CR 608.2c: the removed sentence's "it" is the source, so the
            // next sentence's "it" ("it also gains double strike") still
            // names the source the sentence before it named.
            if cursor.effect.target_filter() == Some(&TargetFilter::SelfRef) {
                if let Some(next) = cursor.sub_ability.as_deref_mut() {
                    reanchor_parent_target_grant_to_source(next);
                }
            }
            break;
        }
        match cursor.sub_ability.as_deref_mut() {
            Some(next) => cursor = next,
            None => return Vec::new(),
        }
    }
    let granted = rows
        .iter()
        .filter_map(|row| match &*row.effect.effect {
            Effect::GenericEffect {
                static_abilities, ..
            } => Some(static_abilities),
            _ => None,
        })
        .flatten()
        .flat_map(|st| st.modifications.iter())
        .filter_map(|m| match m {
            crate::types::ability::ContinuousModification::AddKeyword { keyword } => {
                Some(keyword.clone())
            }
            _ => None,
        })
        .collect();
    if let Effect::RollDie { results, .. } = &mut *def.effect {
        results.extend(rows);
    }
    granted
}

/// A pronoun grant ("it gains …") whose antecedent sentence was unlinked:
/// point its `ParentTarget` subject back at the source.
fn reanchor_parent_target_grant_to_source(def: &mut AbilityDefinition) {
    if let Effect::GenericEffect {
        static_abilities,
        target,
        ..
    } = &mut *def.effect
    {
        if *target == Some(TargetFilter::ParentTarget) {
            *target = Some(TargetFilter::SelfRef);
            for st in static_abilities.iter_mut() {
                if st.affected == Some(TargetFilter::ParentTarget) {
                    st.affected = Some(TargetFilter::SelfRef);
                }
            }
        }
    }
}

fn is_indicated_ability_sentence(desc: &str) -> bool {
    let lower = desc.to_ascii_lowercase();
    let matched = (
        tag::<_, _, OracleError<'_>>("for each other result, it gains the indicated ability"),
        opt(tag(" until end of turn")),
        opt(tag(".")),
        eof,
    )
        .parse(lower.trim())
        .is_ok();
    matched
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
