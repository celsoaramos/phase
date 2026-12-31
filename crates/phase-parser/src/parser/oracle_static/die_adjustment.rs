// CR 706.2 — statics that let their controller change a die roll they just made.

#[allow(unused_imports)]
use super::prelude::*;
#[allow(unused_imports)]
use super::support::*;
use crate::types::statics::DieRollAdjustment;
use nom::sequence::delimited;

/// "six-sided" and the other die kinds, as printed.
fn die_kind(input: &str) -> OracleResult<'_, u8> {
    alt((
        value(4, tag("four-sided")),
        value(6, tag("six-sided")),
        value(8, tag("eight-sided")),
        value(10, tag("ten-sided")),
        value(12, tag("twelve-sided")),
        value(20, tag("twenty-sided")),
    ))
    .parse(input)
}

fn this_creature(input: &str) -> OracleResult<'_, ()> {
    value((), alt((tag("~"), tag("this creature")))).parse(input)
}

fn once_each_turn_tail(input: &str) -> OracleResult<'_, CastFrequency> {
    map(opt(tag(" do this only once each turn.")), |once| {
        if once.is_some() {
            CastFrequency::OncePerTurn
        } else {
            CastFrequency::Unlimited
        }
    })
    .parse(input)
}

/// CR 118.12: the cost of a "you may <cost>" that ends at `end`.
fn may_pay<'a>(end: &'static str) -> impl FnMut(&'a str) -> OracleResult<'a, AbilityCost> {
    move |input| {
        let (rest, text) = terminated(take_until(end), tag(end)).parse(input)?;
        let cost = crate::parser::oracle_cost::parse_oracle_cost(text);
        if matches!(cost, AbilityCost::Unimplemented { .. }) {
            return Err(crate::parser::oracle_nom::error::oracle_err(input));
        }
        Ok((rest, cost))
    }
}

/// The printed forms, each whole:
/// - "After you roll a die, you may <cost>. If you do, increase or decrease the result by
///   1. [Do this only once each turn.]" (Night Shift of the Living Dead, Xenosquirrels)
/// - "Once each turn, you may pay {1} to reroll one or more dice you rolled." (Monitor
///   Monitor)
/// - "If you roll a 3 on a six-sided die, you may reroll that die." (Clam-I-Am)
/// - "If you would roll one or more six-sided dice, instead roll them and you may exchange
///   one result with this creature's base power or base toughness." (Vedalken
///   Squirrel-Whacker)
fn parse_die_adjustment(input: &str) -> OracleResult<'_, StaticMode> {
    all_consuming(alt((
        map(
            (
                preceded(
                    tag("after you roll a die, you may "),
                    may_pay(". if you do, increase or decrease the result by 1."),
                ),
                once_each_turn_tail,
            ),
            |(cost, frequency)| StaticMode::AdjustDieRolls {
                adjustment: DieRollAdjustment::ShiftByOne,
                sides: None,
                result: None,
                cost: Some(cost),
                frequency,
            },
        ),
        map(
            delimited(
                tag("once each turn, you may "),
                may_pay(" to reroll one or more dice you rolled"),
                opt(tag(".")),
            ),
            |cost| StaticMode::AdjustDieRolls {
                adjustment: DieRollAdjustment::Reroll,
                sides: None,
                result: None,
                cost: Some(cost),
                frequency: CastFrequency::OncePerTurn,
            },
        ),
        map(
            (
                preceded(tag("if you roll a "), nom_primitives::parse_number),
                delimited(
                    tag(" on a "),
                    die_kind,
                    tag(" die, you may reroll that die"),
                ),
                opt(tag(".")),
            ),
            |(result, sides, _)| StaticMode::AdjustDieRolls {
                adjustment: DieRollAdjustment::Reroll,
                sides: Some(sides),
                result: u8::try_from(result).ok(),
                cost: None,
                frequency: CastFrequency::Unlimited,
            },
        ),
        map(
            (
                delimited(
                    tag("if you would roll one or more "),
                    die_kind,
                    tag(" dice, instead roll them and you may exchange one result with "),
                ),
                this_creature,
                tag("'s base power or base toughness"),
                opt(tag(".")),
            ),
            |(sides, ..)| StaticMode::AdjustDieRolls {
                adjustment: DieRollAdjustment::ExchangeWithBasePowerOrToughness,
                sides: Some(sides),
                result: None,
                cost: None,
                frequency: CastFrequency::Unlimited,
            },
        ),
    )))
    .parse(input)
}

pub(crate) fn is_die_adjustment_static(lower: &str) -> bool {
    parse_die_adjustment(lower.trim()).is_ok()
}

pub(crate) fn try_parse_die_adjustment_static(text: &str, lower: &str) -> Option<StaticDefinition> {
    let (_, mode) = parse_die_adjustment(lower.trim()).ok()?;
    Some(StaticDefinition::new(mode).description(text.to_string()))
}
