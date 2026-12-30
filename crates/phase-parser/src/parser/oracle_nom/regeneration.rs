//! Shared grammar for the "… regenerates this way" back-reference that ties a
//! rider to the regeneration shield printed before it in the same effect chain.

use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{opt, value};
use nom::sequence::terminated;
use nom::Parser;

use crate::parser::oracle_nom::error::OracleResult;

/// CR 701.19a: "<connector> it|that creature regenerates this way" — the
/// connector and the regenerated permanent's anaphor. Lowercase input.
fn parse_regenerates_this_way_gate(input: &str) -> OracleResult<'_, ()> {
    value(
        (),
        (
            alt((tag("when "), tag("whenever "), tag("if "))),
            alt((tag("it"), tag("that creature"), tag("that permanent"))),
            tag(" regenerates this way"),
        ),
    )
    .parse(input)
}

/// CR 701.19a + CR 614.1a: the LEADING form "(When|Whenever|If) it regenerates
/// this way, <body>" (Matopi Golem, Skeleton Scavengers, Soldevi Sentry).
/// Returns the body after the comma. Lowercase input.
pub fn parse_leading_regenerates_this_way_gate(input: &str) -> OracleResult<'_, ()> {
    value((), terminated(parse_regenerates_this_way_gate, tag(", "))).parse(input)
}

/// CR 701.19a + CR 614.1a: whether a clause fragment carries the "regenerates
/// this way" gate, leading ("When it regenerates this way, …") or trailing
/// ("You gain control of that creature if it regenerates this way." — Debt of
/// Loyalty). The anaphor can only bind to a regeneration printed earlier in the
/// same effect chain, so the gate marks the clause as that shield's rider.
/// Scanned at word boundaries over lowercase input.
pub fn scan_regenerates_this_way_gate(input: &str) -> bool {
    crate::parser::oracle_nom::primitives::scan_at_word_boundaries(input, |candidate| {
        terminated(
            parse_regenerates_this_way_gate,
            opt(alt((tag(","), tag(".")))),
        )
        .parse(candidate)
    })
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_leading_and_trailing_regenerates_this_way_gate() {
        let (body, ()) = parse_leading_regenerates_this_way_gate(
            "when it regenerates this way, put a -1/-1 counter on it",
        )
        .unwrap();
        assert_eq!(body, "put a -1/-1 counter on it");
        assert!(scan_regenerates_this_way_gate(
            "you gain control of that creature if it regenerates this way."
        ));
        assert!(scan_regenerates_this_way_gate(
            "when it regenerates this way, that player may draw a card"
        ));
        assert!(!scan_regenerates_this_way_gate(
            "regenerate target creature. it can't be regenerated this way"
        ));
        assert!(
            parse_leading_regenerates_this_way_gate("when it regenerates, draw a card").is_err()
        );
    }
}
