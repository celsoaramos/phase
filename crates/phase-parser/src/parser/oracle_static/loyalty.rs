// CR 606.3 — planeswalker loyalty activation statics.
// CR 602.5e + CR 702.6a — tagged-ability-class activation timing statics.

use super::cost_mod::parse_taggable_ability_tag;
#[allow(unused_imports)]
use super::prelude::*;
#[allow(unused_imports)]
use super::support::*;
use crate::types::ability::TypedFilter;
use nom::bytes::complete::take_till;
use nom::combinator::map_opt;

pub(crate) fn parse_self_loyalty_activation_permission(input: &str) -> OracleResult<'_, ()> {
    value(
        (),
        (
            tag("you may activate "),
            opt(alt((
                tag("her "),
                tag("his "),
                tag("its "),
                tag("their "),
                tag("~'s "),
            ))),
            tag("loyalty abilities any time you could cast an instant"),
        ),
    )
    .parse(input)
}

pub(crate) fn parse_loyalty_activation_timing_permission(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    let condition = nom_on_lower(tp.original, tp.lower, |i| {
        let (i, condition_text) =
            preceded(tag("as long as "), terminated(take_until(", "), tag(", "))).parse(i)?;
        let (i, _) = parse_self_loyalty_activation_permission(i)?;
        let (i, _) = opt(tag(".")).parse(i)?;
        let (i, _) = all_consuming(value((), tag(""))).parse(i)?;
        Ok((i, condition_text.to_string()))
    })
    .map(|(condition_text, _)| {
        parse_static_condition(&condition_text).unwrap_or_else(|| {
            unparsed_gate_condition(&condition_text, ConditionGatePolarity::Positive)
        })
    })?;

    Some(
        StaticDefinition::new(StaticMode::ActivateAsInstant {
            cost_category: CostCategory::PaysLoyalty,
            keyword: None,
        })
        .affected(TargetFilter::SelfRef)
        .condition(condition)
        .description(text.to_string()),
    )
}

fn parse_loyalty_timing_permission_of_subject_body(input: &str) -> OracleResult<'_, String> {
    let (i, _) = tag("activate ").parse(input)?;
    let (i, _) = opt(tag("the ")).parse(i)?;
    let (i, _) = tag("loyalty abilities of ").parse(i)?;
    let (i, subject) = alt((
        terminated(
            take_until(" on any player"),
            alt((
                tag(" on any player's turn "),
                tag(" on any player\u{2019}s turn "),
            )),
        ),
        terminated(take_until(" any time you could cast an instant"), tag(" ")),
    ))
    .parse(i)?;
    let (i, _) = tag("any time you could cast an instant").parse(i)?;
    let (i, _) = opt(tag(".")).parse(i)?;
    let (i, _) = all_consuming(value((), tag(""))).parse(i)?;
    Ok((i, subject.to_string()))
}

fn build_loyalty_timing_permission_static(subject: &str, text: &str) -> Option<StaticDefinition> {
    // CR 201.5 + CR 201.5c: a self-reference subject scopes the static to its
    // source (the `dispatch.rs` "~" pattern); anything else folds through the
    // typed subject phrase. Reject an empty or unrecognized subject outright.
    let trimmed = subject.trim();
    if trimmed.is_empty() {
        return None;
    }
    let affected = if trimmed == "~" {
        TargetFilter::SelfRef
    } else {
        let (affected, rest) = parse_type_phrase_folding(trimmed);
        if !rest.trim().is_empty() {
            return None;
        }
        affected
    };

    Some(
        StaticDefinition::new(StaticMode::ActivateAsInstant {
            cost_category: CostCategory::PaysLoyalty,
            keyword: None,
        })
        .affected(affected)
        .description(text.to_string()),
    )
}

fn parse_tagged_ability_activation_timing_permission_body(
    input: &str,
) -> OracleResult<'_, AbilityTag> {
    let (i, _) = tag("activate ").parse(input)?;
    let (i, tag_value) = parse_taggable_ability_tag(i)?;
    let (i, _) = tag(" abilities any time you could cast an instant").parse(i)?;
    let (i, _) = opt(tag(".")).parse(i)?;
    let (i, _) = all_consuming(value((), tag(""))).parse(i)?;
    Ok((i, tag_value))
}

fn build_tagged_ability_activation_timing_permission_static(
    tag_value: AbilityTag,
    text: &str,
) -> StaticDefinition {
    StaticDefinition::new(StaticMode::ActivateAsInstant {
        cost_category: CostCategory::ManaOnly,
        keyword: Some(tag_value),
    })
    .affected(TargetFilter::Typed(TypedFilter::permanent()))
    .description(text.to_string())
}

/// CR 606.3 + CR 304.5 + CR 602.5e + CR 702.6a: Single grammar authority for
/// loyalty-subject and tagged-ability instant-timing permissions, shared by
/// permanent statics, the clause shell, and duration-scoped effect clauses
/// (Jace's Machinations class). Accepts both `[you may ]activate ...` surfaces
/// because the chunk loop may peel a leading `"You may "` on trailing-duration
/// clauses while `clause_shell` preserves it on leading-duration clauses.
pub(crate) fn parse_activate_as_instant_permission_body(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    if let Some((subject, _)) = nom_on_lower(tp.original, tp.lower, |i| {
        preceded(
            opt(tag("you may ")),
            parse_loyalty_timing_permission_of_subject_body,
        )
        .parse(i)
    }) {
        return build_loyalty_timing_permission_static(&subject, text);
    }
    let (tag_value, _) = nom_on_lower(tp.original, tp.lower, |i| {
        preceded(
            opt(tag("you may ")),
            parse_tagged_ability_activation_timing_permission_body,
        )
        .parse(i)
    })?;
    Some(build_tagged_ability_activation_timing_permission_static(
        tag_value, text,
    ))
}

/// CR 606.3 + CR 304.5: "You may activate [the] loyalty abilities of
/// \<subject\> [on any player's turn] any time you could cast an instant." —
/// the loyalty-activation TIMING permission with an "of \<subject\>" axis
/// (Teferi, Master of Time: subject `~` after card-name normalization;
/// Teferi's Talent's emblem: subject "planeswalkers you control").
///
/// Lowers to the existing `StaticMode::ActivateAsInstant { PaysLoyalty, None }`
/// the Wandering Emperor's conditional possessive form already uses, so the
/// runtime gate is untouched. CR 304.5 subsumes the "on any player's turn"
/// infix (instant timing needs only priority), so the infix is accepted but
/// optional, in both apostrophe spellings (the source text is not
/// apostrophe-normalized). An unrecognized subject (including empty) is
/// rejected rather than emitting a match-anything filter, mirroring the limit
/// static below.
///
/// Start-anchored on "you may activate", so the duration-scoped instant form
/// ("Until end of turn, you may activate ...", Jace's Machinations) never
/// matches here — that line owns a duration the static surface cannot carry
/// and routes through `oracle_effect` via [`parse_activate_as_instant_permission_body`].
pub(crate) fn parse_loyalty_timing_permission_of_subject(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    let subject = nom_on_lower(tp.original, tp.lower, |i| {
        preceded(
            tag("you may "),
            parse_loyalty_timing_permission_of_subject_body,
        )
        .parse(i)
    })
    .map(|(subject, _)| subject)?;

    build_loyalty_timing_permission_static(&subject, text)
}

/// CR 602.5e + CR 702.6a: "You may activate equip abilities any time you could
/// cast an instant." (Leonin Shikari) and its class — any "You may activate
/// [tagged] abilities any time you could cast an instant" permission keyed to
/// one of the taggable ability classes ([`parse_taggable_ability_tag`]:
/// equip, power-up, exhaust, outlast, boast), composed rather than hard-coded
/// to equip alone so an equivalent card for another tagged class needs no new
/// parser branch. Unlike the loyalty form above, this permission isn't scoped
/// to the source's own abilities — it applies to every ability of the tagged
/// class its controller could activate, on any permanent (CR 702.6a doesn't
/// require the permission-granter to control the Equipment; the *player*
/// scope — the static's controller must be the activator — is already
/// enforced at the runtime check site, so `affected` only needs the
/// permanent/tag axis, not a redundant controller filter). `cost_category`
/// stays `ManaOnly` as a placeholder value: the runtime ignores it whenever
/// `keyword` is set, since CR 702.6a doesn't require Equip's cost to be mana
/// (a reconfigure- or sacrifice-cost equip-like ability still carries the tag).
pub(crate) fn parse_tagged_ability_activation_timing_permission(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    let tag_value = nom_on_lower(tp.original, tp.lower, |i| {
        preceded(
            tag("you may "),
            parse_tagged_ability_activation_timing_permission_body,
        )
        .parse(i)
    })
    .map(|(parsed, _)| parsed)?;

    Some(build_tagged_ability_activation_timing_permission_static(
        tag_value, text,
    ))
}

/// CR 606.3 + CR 611.2a: the printed window of a loyalty-activation cap —
/// which continuous effect the cap is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LoyaltyActivationCapWindow {
    /// "each turn" — a printed static ability's continuous effect (Oath of
    /// Teferi), in effect while its source is on the battlefield.
    EachTurn,
    /// "this turn" — the continuous effect a resolving instruction creates for
    /// the rest of the turn (Kaito, Dancing Shadow; Urza Assembles the Titans).
    ThisTurn,
}

/// CR 606.3: "You may activate [the] loyalty abilities of \<subject\> \<count\>
/// each turn rather than only once" — the loyalty-activation SET-cap static
/// (Oath of Teferi: subject "planeswalkers you control"; Urza, Planeswalker:
/// subject `~` after card-name normalization).
///
/// Composes the boast count axis (`twice`/`thrice`/N, mirroring the
/// `dispatch.rs` boast branch rather than extracting it) with the Eidolon
/// subject axis ("loyalty abilities of \<subject\>"). Emits the existing
/// `StaticMode::ModifyActivationLimit` with the `"loyalty"` keyword
/// convention the cost gate already matches (`casting.rs`), consumed by the
/// loyalty legality check against `is_loyalty_ability_cost` — never by
/// `AbilityTag`, which loyalty abilities deliberately lack.
///
/// Scope wording selects mechanism: only the "each turn" continuous scope is
/// accepted. A "this turn" one-shot scope fails the tail and returns `None`,
/// so a permanent-printed "twice this turn" line can never silently acquire
/// permanent semantics; the resolution-created form is
/// [`parse_loyalty_activation_cap`] with [`LoyaltyActivationCapWindow::ThisTurn`].
/// An unrecognized subject (including empty) is likewise rejected rather than
/// emitting a match-anything filter.
pub(crate) fn parse_loyalty_activation_limit_static(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    parse_loyalty_activation_cap(tp, text, LoyaltyActivationCapWindow::EachTurn)
}

/// CR 611.2a: the printed window phrase of a loyalty-activation cap.
fn parse_cap_window(window: LoyaltyActivationCapWindow, input: &str) -> OracleResult<'_, &str> {
    match window {
        LoyaltyActivationCapWindow::EachTurn => tag("each turn").parse(input),
        LoyaltyActivationCapWindow::ThisTurn => tag("this turn").parse(input),
    }
}

/// CR 606.3: the loyalty-activation cap "activate [the] loyalty abilities of
/// \<subject\> \<count\> \<window\> rather than [only] once", for either printed
/// window. The static form keeps its printed "you may"; the "this turn" form
/// is an instruction whose "you may" the effect chain has already peeled (the
/// may is the later activation, not a choice made at resolution), so it is
/// accepted with or without it.
pub(crate) fn parse_loyalty_activation_cap(
    tp: &TextPair<'_>,
    text: &str,
    window: LoyaltyActivationCapWindow,
) -> Option<StaticDefinition> {
    let (subject, new_limit) = nom_on_lower(tp.original, tp.lower, |i| {
        let (i, _) = match window {
            LoyaltyActivationCapWindow::EachTurn => tag("you may activate ").parse(i)?,
            LoyaltyActivationCapWindow::ThisTurn => {
                preceded(opt(tag("you may ")), tag("activate ")).parse(i)?
            }
        };
        let (i, _) = opt(tag("the ")).parse(i)?;
        let (i, _) = tag("loyalty abilities of ").parse(i)?;
        let (i, (subject, new_limit)) = alt((
            map(
                terminated(take_until(" twice "), tag(" twice ")),
                |subject: &str| (subject.to_string(), 2u8),
            ),
            map(
                terminated(take_until(" thrice "), tag(" thrice ")),
                |subject: &str| (subject.to_string(), 3u8),
            ),
            map(
                (
                    take_till(|c: char| c.is_ascii_digit()),
                    map_opt(nom_primitives::parse_number, |n| {
                        u8::try_from(n).ok().filter(|&limit| limit != 0)
                    }),
                    tag(" times "),
                ),
                |(subject, new_limit, _)| (subject.to_string(), new_limit),
            ),
        ))
        .parse(i)?;
        let (i, _) = parse_cap_window(window, i)?;
        let (i, _) = tag(" rather than ").parse(i)?;
        let (i, _) = opt(tag("only ")).parse(i)?;
        let (i, _) = tag("once").parse(i)?;
        let (i, _) = opt(tag(".")).parse(i)?;
        let (i, _) = all_consuming(value((), tag(""))).parse(i)?;
        Ok((i, (subject, new_limit)))
    })
    .map(|((subject, new_limit), _)| (subject, new_limit))?;

    // CR 201.5 + CR 201.5c: a self-reference subject scopes the static to its source
    // (the `dispatch.rs` "~" pattern); anything else folds through the typed
    // subject phrase. Reject an empty or unrecognized subject outright.
    let trimmed = subject.trim();
    if trimmed.is_empty() {
        return None;
    }
    let affected = if trimmed == "~" {
        TargetFilter::SelfRef
    } else {
        let (affected, rest) = parse_type_phrase_folding(trimmed);
        if !rest.trim().is_empty() {
            return None;
        }
        affected
    };

    Some(
        StaticDefinition::new(StaticMode::ModifyActivationLimit {
            keyword: "loyalty".to_string(),
            new_limit,
        })
        .affected(affected)
        .description(text.to_string()),
    )
}

/// CR 606.4 + CR 606.5: "<subject>' loyalty abilities you activate cost an
/// additional [+N] to activate" (Carth the Lion) and the object-scoped
/// "loyalty abilities of <subject> cost an additional [+N] to activate" — every
/// loyalty ability of the subject costs the symbol's signed loyalty more, which
/// CR 606.5 combines with the printed loyalty cost into one cost.
///
/// "you activate" adds no separate activator axis: only a permanent's
/// controller activates its loyalty abilities (CR 606.3), so the possessive
/// subject is scoped to permanents you control. The symbol is read by the shared
/// [`nom_primitives::parse_loyalty_symbol_delta`], which declines `[0]` and
/// `[±X]`, so an unrepresentable symbol stays visibly unparsed.
#[inline(never)]
pub(crate) fn parse_loyalty_cost_modifier_static(
    tp: &TextPair<'_>,
    text: &str,
) -> Option<StaticDefinition> {
    enum Subject {
        /// "<subject>' loyalty abilities you activate".
        Possessive(String),
        /// "loyalty abilities of <subject>".
        Of(String),
    }
    let (subject, delta) = nom_on_lower(tp.original, tp.lower, |i| {
        let (i, subject) = alt((
            map(
                terminated(
                    take_until("' loyalty abilities you activate"),
                    tag("' loyalty abilities you activate"),
                ),
                |subject: &str| Subject::Possessive(subject.to_string()),
            ),
            map(
                preceded(
                    tag("loyalty abilities of "),
                    take_until(" cost an additional "),
                ),
                |subject: &str| Subject::Of(subject.to_string()),
            ),
        ))
        .parse(i)?;
        let (i, _) = tag(" cost an additional ").parse(i)?;
        let (i, delta) = nom_primitives::parse_loyalty_symbol_delta(i)?;
        let (i, _) = tag(" to activate").parse(i)?;
        let (i, _) = opt(tag(".")).parse(i)?;
        let (i, _) = all_consuming(value((), tag(""))).parse(i)?;
        Ok((i, (subject, delta)))
    })
    .map(|(parsed, _)| parsed)?;

    let affected = match subject {
        Subject::Possessive(subject) => {
            let (TargetFilter::Typed(typed), rest) = parse_type_phrase_folding(subject.trim())
            else {
                return None;
            };
            if !rest.trim().is_empty() || typed.controller.is_some() {
                return None;
            }
            TargetFilter::Typed(typed.controller(ControllerRef::You))
        }
        Subject::Of(subject) if subject.trim() == "~" => TargetFilter::SelfRef,
        Subject::Of(subject) => {
            let (affected, rest) = parse_type_phrase_folding(subject.trim());
            if subject.trim().is_empty() || !rest.trim().is_empty() {
                return None;
            }
            affected
        }
    };

    Some(
        StaticDefinition::new(StaticMode::ModifyLoyaltyCost { delta })
            .affected(affected)
            .description(text.to_string()),
    )
}
