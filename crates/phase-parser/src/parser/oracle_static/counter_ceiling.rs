//! CR 704.5r: "~ can't have more than seven dream counters on it" (Rasputin
//! Dreamweaver) — a permanent's own ceiling for one kind of counter.

use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::character::complete::char;
use nom::combinator::{all_consuming, opt};
use nom::sequence::terminated;
use nom::Parser;

use crate::parser::oracle_nom::condition::parse_explicit_self_source_subject;
use crate::parser::oracle_nom::error::OracleResult;
use crate::parser::oracle_nom::primitives::{parse_counter_type_typed, parse_number};
use crate::types::ability::{StaticDefinition, TargetFilter};
use crate::types::statics::StaticMode;

fn parse_counter_ceiling(input: &str) -> OracleResult<'_, StaticMode> {
    let (rest, _) = parse_explicit_self_source_subject(input)?;
    let (rest, _) = alt((tag("can't"), tag("cannot"))).parse(rest)?;
    let (rest, _) = tag(" have more than ").parse(rest)?;
    let (rest, maximum) = terminated(parse_number, char(' ')).parse(rest)?;
    let (rest, counter_type) = terminated(parse_counter_type_typed, char(' ')).parse(rest)?;
    let (rest, _) = all_consuming((
        alt((tag("counters"), tag("counter"))),
        tag(" on "),
        alt((tag("it"), tag("~"))),
        opt(char('.')),
    ))
    .parse(rest)?;
    Ok((
        rest,
        StaticMode::CounterCeiling {
            counter_type,
            maximum,
        },
    ))
}

pub(crate) fn is_counter_ceiling_static(lower: &str) -> bool {
    parse_counter_ceiling(lower.trim()).is_ok()
}

pub(crate) fn try_parse_counter_ceiling_static(
    text: &str,
    lower: &str,
) -> Option<StaticDefinition> {
    let (_, mode) = parse_counter_ceiling(lower.trim()).ok()?;
    Some(
        StaticDefinition::new(mode)
            .affected(TargetFilter::SelfRef)
            .description(text.to_string()),
    )
}
