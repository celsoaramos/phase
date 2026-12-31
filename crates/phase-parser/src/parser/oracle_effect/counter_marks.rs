//! CR 603.7b + CR 607.2: "at the beginning of each of your upkeeps for the rest of the
//! game, remove all mire counters from a land that a mire counter was put onto with ~
//! but that a mire counter has not been removed from with ~" (Cyclopean Tomb).

use nom::branch::alt;
use nom::bytes::complete::tag;
use nom::combinator::{all_consuming, opt, value};
use nom::sequence::{delimited, preceded};
use nom::Parser;

use crate::parser::oracle_nom::error::OracleResult;
use crate::parser::oracle_nom::primitives::parse_counter_type_typed;
use crate::types::ability::{
    AbilityCondition, AbilityDefinition, AbilityKind, Comparator, DelayedTriggerCondition, Effect,
    EffectScope, FilterProp, ObjectHistoryClaim, QuantityExpr, QuantityRef, SubAbilityLink,
    TargetFilter, TriggerConstraint, TriggerDefinition, TypeFilter, TypedFilter,
    WheneverEventExpiry,
};
use crate::types::counter::CounterType;
use crate::types::identifiers::TrackedSetId;
use crate::types::phase::Phase;
use crate::types::triggers::TriggerMode;

fn parse_marked_permanent(input: &str) -> OracleResult<'_, (CounterType, TypeFilter)> {
    let (input, counter_type) = delimited(
        tag("remove all "),
        parse_counter_type_typed,
        tag(" counters from a "),
    )
    .parse(input)?;
    let (input, permanent) = alt((
        value(TypeFilter::Land, tag("land")),
        value(TypeFilter::Creature, tag("creature")),
        value(TypeFilter::Permanent, tag("permanent")),
    ))
    .parse(input)?;
    let (input, put) = delimited(
        tag(" that a "),
        parse_counter_type_typed,
        tag(" counter was put onto with "),
    )
    .parse(input)?;
    let (input, _) = parse_source(input)?;
    let (input, kept) = delimited(
        tag(" but that a "),
        parse_counter_type_typed,
        tag(" counter has not been removed from with "),
    )
    .parse(input)?;
    let (input, _) = (parse_source, opt(tag("."))).parse(input)?;
    if put != counter_type || kept != counter_type {
        return Err(crate::parser::oracle_nom::error::oracle_err(input));
    }
    Ok((input, (counter_type, permanent)))
}

fn parse_source(input: &str) -> OracleResult<'_, &str> {
    alt((tag("~"), tag("this artifact"), tag("this permanent"))).parse(input)
}

/// The whole delayed trigger, or `None`.
pub(super) fn try_parse(text: &str, kind: AbilityKind) -> Option<AbilityDefinition> {
    let lower = text.trim().to_lowercase();
    let (_, (counter_type, permanent)) = all_consuming(preceded(
        tag("at the beginning of each of your upkeeps for the rest of the game, "),
        parse_marked_permanent,
    ))
    .parse(lower.as_str())
    .ok()?;
    let marked =
        TargetFilter::Typed(
            TypedFilter::new(permanent).properties(vec![FilterProp::History {
                claim: ObjectHistoryClaim::MarkedBySource {
                    counter_type: counter_type.clone(),
                },
            }]),
        );
    // CR 609.3: with every such permanent already cleared there is nothing to choose.
    let any_marked = AbilityCondition::QuantityCheck {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: marked.clone(),
            },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    };
    let mut choose = AbilityDefinition::new(
        kind,
        Effect::ChooseObjectsIntoTrackedSet {
            chooser: TargetFilter::Controller,
            filter: marked,
            min: 1,
            max: Some(1),
            cardinality: None,
            eligibility: None,
            constraint: None,
        },
    );
    let mut remove = AbilityDefinition::new(
        kind,
        Effect::RemoveCounter {
            counter_type: Some(counter_type),
            count: QuantityExpr::Fixed { value: -1 },
            target: TargetFilter::TrackedSet {
                id: TrackedSetId(0),
            },
            scope: EffectScope::All,
        },
    );
    remove.sub_link = SubAbilityLink::SequentialSibling;
    remove.condition = Some(any_marked.clone());
    choose.condition = Some(any_marked);
    choose.sub_ability = Some(Box::new(remove));
    let trigger = TriggerDefinition::new(TriggerMode::Phase)
        .phase(Phase::Upkeep)
        .constraint(TriggerConstraint::OnlyDuringYourTurn);
    Some(AbilityDefinition::new(
        kind,
        Effect::CreateDelayedTrigger {
            condition: DelayedTriggerCondition::WheneverEvent {
                trigger: Box::new(trigger),
                expiry: WheneverEventExpiry::ThisGame,
            },
            effect: Box::new(choose),
            uses_tracked_set: false,
        },
    ))
}
