//! Cartas que o motor marcava como "não joga por inteiro" (varredura dos decks
//! do MagicFinder, 10/12/2026). Texto impresso conferido no card-data do motor.

use super::test_helpers::parse;
use crate::types::ability::{DoubleTarget, Effect, ManaProduction, TargetFilter};

/// CR 106.1 + CR 109.1: Meteor Crater — "Choose a color of a permanent you
/// control. Add one mana of that color." is the Mox Amber production.
#[test]
fn meteor_crater_adds_a_color_among_your_permanents() {
    let parsed = parse(
        "{T}: Choose a color of a permanent you control. Add one mana of that color.",
        "Meteor Crater",
        &[],
        &["Land"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 1, "{parsed:#?}");
    let ability = &parsed.abilities[0];
    let Effect::Mana { produced, .. } = &*ability.effect else {
        panic!("expected a mana effect, got {:?}", ability.effect);
    };
    let ManaProduction::AnyOneColorAmongPermanents { filter, .. } = produced else {
        panic!("expected AnyOneColorAmongPermanents, got {produced:?}");
    };
    assert!(!matches!(filter, TargetFilter::Any), "{filter:?}");
    assert!(ability.sub_ability.is_none(), "{ability:#?}");
}

/// CR 122.1 + CR 701.10e: Aetheric Amplifier's second mode doubles the
/// counters the controller has.
#[test]
fn aetheric_amplifier_doubles_counters_you_have() {
    let parsed = parse(
        "{T}: Add one mana of any color.\n{4}, {T}: Choose one. Activate only as a sorcery.\n• Double the number of each kind of counter on target permanent.\n• Double the number of each kind of counter you have.",
        "Aetheric Amplifier",
        &[],
        &["Artifact"],
        &[],
    );
    let modal = parsed
        .abilities
        .iter()
        .find(|a| a.modal.is_some())
        .expect("modal ability");
    let second = &modal.mode_abilities[1];
    assert_eq!(
        *second.effect,
        Effect::Double {
            target_kind: DoubleTarget::Counters { counter_type: None },
            target: TargetFilter::Controller,
        },
        "{second:#?}"
    );
}

/// CR 120.4a + CR 614.1a: Ram Through's trample-gated excess redirect is the
/// `excess` recipient on the damage effect — represented, so no swallow
/// warning for its "if" or its "instead".
#[test]
fn ram_through_excess_redirect_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Target creature you control deals damage equal to its power to target creature you don't control. If the creature you control has trample, excess damage is dealt to that creature's controller instead.",
        "Ram Through",
        &[],
        &["Instant"],
        &[],
    );
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}

/// CR 614.1a: Invoke Calamity's graveyard redirect rides the free-cast window.
#[test]
fn invoke_calamity_graveyard_redirect_is_not_a_swallowed_clause() {
    let parsed = parse(
        "You may cast up to two instant and/or sorcery spells with total mana value 6 or less from your graveyard and/or hand without paying their mana costs. If those spells would be put into your graveyard, exile them instead. Exile Invoke Calamity.",
        "Invoke Calamity",
        &[],
        &["Instant"],
        &[],
    );
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}

/// CR 701.43a: Combat Celebrant's "hasn't been exerted this turn" is the exert
/// gate on its attack trigger, not a swallowed duration.
#[test]
fn combat_celebrant_exert_gate_is_not_a_swallowed_duration() {
    let parsed = parse(
        "If this creature hasn't been exerted this turn, you may exert it as it attacks. When you do, untap all other creatures you control and after this phase, there is an additional combat phase. (An exerted creature won't untap during your next untap step.)",
        "Combat Celebrant",
        &[],
        &["Creature"],
        &["Human", "Warrior"],
    );
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}
