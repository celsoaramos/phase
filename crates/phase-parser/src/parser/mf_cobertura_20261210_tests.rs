//! Cartas que o motor marcava como "não joga por inteiro" (varredura dos decks
//! do MagicFinder, 10/12/2026). Texto impresso conferido no card-data do motor.

use super::test_helpers::parse;
use crate::types::ability::TurnWindow;
use crate::types::ability::{
    DoubleTarget, Effect, ManaProduction, QuantityExpr, QuantityRef, TargetFilter,
};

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

/// Second batch (same sweep): the printed clause is represented by a typed
/// field the swallow detector did not read.
fn assert_no_swallowed_clause(parsed: &crate::parser::oracle::ParsedAbilities) {
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}

#[test]
fn vraska_betrayal_s_sting_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Compleated ({B/P} can be paid with {B} or 2 life. If life was paid, this planeswalker enters with two fewer loyalty counters.)\n[0]: You draw a card and lose 1 life. Proliferate.\n[−2]: Target creature becomes a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color\" and loses all other card types and abilities.\n[−9]: If target player has fewer than nine poison counters, they get a number of poison counters equal to the difference.",
        "Vraska, Betrayal's Sting",
        &[],
        &["Planeswalker"],
        &["Vraska"],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn mizzix_s_mastery_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Exile target card that's an instant or sorcery from your graveyard. For each card exiled this way, copy it, and you may cast the copy without paying its mana cost. Exile Mizzix's Mastery.\nOverload {5}{R}{R}{R} (You may cast this spell for its overload cost. If you do, change \"target\" in its text to \"each.\")",
        "Mizzix's Mastery",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn twinflame_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Strive — This spell costs {2}{R} more to cast for each target beyond the first.\nChoose any number of target creatures you control. For each of them, create a token that's a copy of that creature, except it has haste. Exile those tokens at the beginning of the next end step.",
        "Twinflame",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn mockingbird_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Flying\nYou may have this creature enter as a copy of any creature on the battlefield with mana value less than or equal to the amount of mana spent to cast this creature, except it's a Bird in addition to its other types and it has flying.",
        "Mockingbird",
        &[],
        &["Creature"],
        &["Bird","Bard"],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn mana_reflection_is_not_a_swallowed_clause() {
    let parsed = parse(
        "If you tap a permanent for mana, it produces twice as much of that mana instead.",
        "Mana Reflection",
        &[],
        &["Enchantment"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

/// CR 404.1 + CR 202.3: Drown in the Loch bounds each mode's target by the
/// number of cards in the TARGET's controller's graveyard.
#[test]
fn drown_in_the_loch_bounds_targets_by_their_controllers_graveyard() {
    let parsed = parse(
        "Choose one —\n• Counter target spell with mana value less than or equal to the number of cards in its controller's graveyard.\n• Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.",
        "Drown in the Loch",
        &[],
        &["Instant"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
    let debug = format!("{:?}", parsed.abilities);
    assert_eq!(
        debug
            .matches(r#""GraveyardSize","player":{"type":"RecipientController"}"#)
            .count(),
        2,
        "both modes carry the bound: {debug}"
    );
}

/// CR 122.1 + CR 202.3: Dimension X Pizzasaur's reflexive destroy is bounded by
/// the counters among permanents you control.
#[test]
fn dimension_x_pizzasaur_bounds_destroy_by_counters_among_your_permanents() {
    let parsed = parse(
        "When this creature enters, put two +1/+1 counters on target creature. When you do, destroy up to one target creature with mana value less than or equal to the number of counters among permanents you control.\n{2}, {T}, Sacrifice this creature: You gain 3 life and each opponent loses 3 life.",
        "Dimension X Pizzasaur",
        &[],
        &["Creature"],
        &["Dinosaur", "Mutant"],
    );
    assert_no_swallowed_clause(&parsed);
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(
            r#""Cmc","comparator":"LE","value":{"type":"Ref","qty":{"type":"CountersOnObjects""#
        ),
        "{json}"
    );
}

/// CR 506.1 + CR 500.8: Great Train Heist's extra combat only happens during
/// your combat phase.
#[test]
fn great_train_heist_extra_combat_is_gated_on_your_combat_phase() {
    let parsed = parse(
        "Spree (Choose one or more additional costs.)\n+ {2}{R} — Untap all creatures you control. If it's your combat phase, there is an additional combat phase after this phase.\n+ {2} — Creatures you control get +1/+0 and gain first strike until end of turn.\n+ {R} — Choose target opponent. Whenever a creature you control deals combat damage to that player this turn, create a tapped Treasure token.",
        "Great Train Heist",
        &[],
        &["Instant"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert_no_swallowed_clause(&parsed);
    assert!(
        json.contains(r#""CurrentPhaseIs","phases":["BeginCombat""#),
        "{json}"
    );
}

/// CR 608.2c: Howlpack Piper's untap is gated on the PUT card being a Wolf or
/// Werewolf, and untaps the Piper (the injected source), not the put card.
#[test]
fn howlpack_piper_untap_is_gated_on_the_moved_card() {
    let parsed = parse(
        "This spell can't be countered.\n{1}{G}, {T}: You may put a creature card from your hand onto the battlefield. If it's a Wolf or Werewolf, untap this creature. Activate only as a sorcery.\nDaybound",
        "Howlpack Piper",
        &[],
        &["Creature"],
        &["Human", "Werewolf"],
    );
    assert_no_swallowed_clause(&parsed);
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        json.contains(r#""effect":{"type":"SetTapState","target":{"type":"SelfRef"}"#)
            && json.contains(r#""condition":{"type":"ZoneChangedThisWay","filter":{"type":"Or""#),
        "{json}"
    );
}

#[test]
fn boseiju_spend_grant_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Boseiju enters tapped.\n{T}, Pay 2 life: Add {C}. If that mana is spent on an instant or sorcery spell, that spell can't be countered.",
        "Boseiju, Who Shelters All",
        &[],
        &["Legendary", "Land"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn the_chain_veil_is_not_a_swallowed_clause() {
    let parsed = parse(
        "At the beginning of your end step, if you didn't activate a loyalty ability of a planeswalker this turn, you lose 2 life.\n{4}, {T}: For each planeswalker you control, you may activate one of its loyalty abilities once this turn as though none of its loyalty abilities have been activated this turn.",
        "The Chain Veil",
        &[],
        &["Legendary", "Artifact"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn plea_for_power_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Will of the council — Starting with you, each player votes for time or knowledge. If time gets more votes, take an extra turn after this one. If knowledge gets more votes or the vote is tied, draw three cards.",
        "Plea for Power",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn path_of_the_pyromancer_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Discard all the cards in your hand. Add {R} for each card discarded this way, then draw that many cards plus one.\nWill of the Planeswalkers — Starting with you, each player votes for planeswalk or chaos. If planeswalk gets more votes, planeswalk. If chaos gets more votes or the vote is tied, chaos ensues.",
        "Path of the Pyromancer",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

#[test]
fn expropriate_is_not_a_swallowed_clause() {
    let parsed = parse(
        "Council's dilemma — Starting with you, each player votes for time or money. For each time vote, take an extra turn after this one. For each money vote, choose a permanent owned by the voter and gain control of it. Exile Expropriate.",
        "Expropriate",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

/// CR 700.6 + CR 603.10: "if it was historic" gates Curator's Ward's draw on the
/// object that left.
#[test]
fn curators_ward_historic_gate_parses() {
    let parsed = parse(
        "Enchant permanent\nEnchanted permanent has hexproof.\nWhen enchanted permanent leaves the battlefield, if it was historic, draw two cards. (Artifacts, legendaries, and Sagas are historic.)",
        "Curator's Ward",
        &[],
        &["Enchantment"],
        &["Aura"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(r#""condition":{"type":"EventObjectMatchesFilter","filter":{"type":"Typed","type_filters":[],"controller":null,"properties":[{"type":"Historic"}]}}"#)
            && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 707.10: Storm of Forms copies itself once per kind of counter among
/// permanents you control.
#[test]
fn storm_of_forms_copies_per_counter_kind() {
    let parsed = parse(
        "When you cast this spell, copy it for each kind of counter among permanents you control. You may choose new targets for the copies.\nReturn target nonland permanent to its owner's hand.",
        "Storm of Forms",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(json.contains("DistinctCounterKindsAmong"), "{json}");
}

/// CR 707.10 + CR 603.2: Show of Confidence copies itself once per other
/// instant and sorcery spell cast this turn.
#[test]
fn show_of_confidence_copies_per_other_spell_this_turn() {
    let parsed = parse(
        "When you cast this spell, copy it for each other instant and sorcery spell you've cast this turn. You may choose new targets for the copies.\nPut a +1/+1 counter on target creature. It gains vigilance until end of turn.",
        "Show of Confidence",
        &[],
        &["Instant"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(json.contains("SpellsCastBeforeTriggeringSpell"), "{json}");
}

/// CR 701.66a: "draw a card and blight 1" is two instructions (Sinister Gnarlbark).
#[test]
fn sinister_gnarlbark_draws_and_blights() {
    let parsed = parse(
        "At the beginning of your end step, draw a card and blight 1. (Put a -1/-1 counter on a creature you control.)",
        "Sinister Gnarlbark",
        &[],
        &["Creature"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(r#""effect":{"type":"Draw""#)
            && json.contains(r#""effect":{"type":"BlightEffect","count":1}"#)
            && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 608.2c: Sorin, Lord of Innistrad's −6 returns the cards its destroy put
/// into graveyards (the chain's tracked set).
#[test]
fn sorin_ultimate_returns_the_tracked_set() {
    let parsed = parse(
        "[+1]: Create a 1/1 black Vampire creature token with lifelink.\n[−2]: You get an emblem with \"Creatures you control get +1/+0.\"\n[−6]: Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.",
        "Sorin, Lord of Innistrad",
        &[],
        &["Legendary", "Planeswalker"],
        &["Sorin"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        json.contains(r#""effect":{"type":"ChangeZoneAll","origin":"Graveyard","destination":"Battlefield","target":{"type":"TrackedSet","id":0},"enters_under":"You"}"#)
            && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 614.1a: Ojer Axonil's "deals damage equal to ~'s power instead" is the
/// `SetToSourcePower` replacement, not a swallowed quantity.
#[test]
fn ojer_axonil_power_replacement_is_not_swallowed() {
    let parsed = parse(
        "Trample\nIf a red source you control would deal an amount of noncombat damage less than Ojer Axonil's power to an opponent, that source deals damage equal to Ojer Axonil's power instead.\nWhen Ojer Axonil dies, return it to the battlefield tapped and transformed under its owner's control.",
        "Ojer Axonil, Deepest Might",
        &[crate::types::keywords::Keyword::Trample],
        &["Creature"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

/// CR 101.4: Breach the Multiverse's "for each player, choose" is the
/// per-player `ChooseFromZone`.
#[test]
fn breach_the_multiverse_per_player_choice_is_not_swallowed() {
    let parsed = parse(
        "Each player mills ten cards. For each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control. Then each creature you control becomes a Phyrexian in addition to its other types.",
        "Breach the Multiverse",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_no_swallowed_clause(&parsed);
}

/// CR 111.4: "create a Gingerbrute token" reads the catalog row named
/// "Gingerbrute Token".
#[test]
fn ginger_creates_a_gingerbrute() {
    let parsed = parse(
        "When Ginger enters, you become the monarch.\n{2}, {T}, Sacrifice Ginger: You gain 6 life.\nAt the beginning of each upkeep, if you're the monarch, create a Gingerbrute token. (It's a {1} 1/1 Food Golem artifact creature with haste, \"{1}: This token can't be blocked this turn except by creatures with haste,\" and \"{2}, {T}, Sacrifice this token: You gain 3 life.\")",
        "Ginger, Queen of Sweets",
        &[],
        &["Creature"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(r#""type":"Token","name":"Gingerbrute""#) && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 101.2: Domri's "Creature spells you cast this turn can't be countered".
#[test]
fn domri_creature_spells_cant_be_countered_this_turn() {
    let parsed = parse(
        "Creatures you control get +1/+0.\n[+1]: Add {R} or {G}. Creature spells you cast this turn can't be countered.\n[−2]: Target creature you control fights target creature you don't control.",
        "Domri, Anarch of Bolas",
        &[],
        &["Legendary", "Planeswalker"],
        &["Domri"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    // CR 101.2 + CR 601.2: the spells on the stack that are creature spells
    // you cast this turn.
    assert!(
        json.contains(r#""mode":"CantBeCountered""#)
            && json.contains(r#""type":"StackSpell""#)
            && json.contains(r#"{"type":"CastThisTurn","caster":"You"}"#)
            && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 601.2f: Elspeth Conquers Death chapter II raises the opponents'
/// noncreature spells until your next turn.
#[test]
fn elspeth_conquers_death_chapter_two_is_a_cost_raise() {
    let parsed = parse(
        "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Exile target permanent an opponent controls with mana value 3 or greater.\nII — Noncreature spells your opponents cast cost {2} more to cast until your next turn.\nIII — Return target creature or planeswalker card from your graveyard to the battlefield. Put a +1/+1 counter or a loyalty counter on it.",
        "Elspeth Conquers Death",
        &[],
        &["Enchantment"],
        &["Saga"],
    );
    let json = serde_json::to_string(&parsed.triggers[1]).unwrap();
    assert!(
        json.contains(r#""ModifyCost":{"mode":"Raise""#)
            && json.contains("UntilNextTurnOf")
            && !json.contains("Unimplemented"),
        "{json}"
    );
}

/// CR 119.3: Jhoira's controller loses life equal to the taken permanent's
/// mana value.
#[test]
fn jhoira_loses_life_equal_to_the_mana_value() {
    let parsed = parse(
        "Whenever Jhoira enters or attacks, target opponent reveals cards from the top of their library until they reveal a historic permanent card. You put that card onto the battlefield under your control and lose life equal to that permanent's mana value. That player puts the rest of the revealed cards on the bottom of their library in a random order. (Artifacts, legendaries, and Sagas are historic.)",
        "Jhoira, Weatherlight Corsair",
        &[],
        &["Creature"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(
            r#""type":"LoseLife","amount":{"type":"Ref","qty":{"type":"ObjectManaValue""#
        ),
        "{json}"
    );
    assert_no_swallowed_clause(&parsed);
}

/// The printed card, end to end: nothing left unimplemented.
fn assert_fully_parsed(oracle: &str, name: &str, types: &[&str], subtypes: &[&str]) {
    let parsed = parse(oracle, name, &[], types, subtypes);
    let dbg = format!("{parsed:?}");
    assert!(!dbg.contains("Unimplemented"), "{name}: {parsed:#?}");
    assert!(
        parsed.parse_warnings.is_empty(),
        "{name}: {:?}",
        parsed.parse_warnings
    );
}

/// CR 704.5j + CR 611.2a: Hall of Echoes — the legend-rule exemption rides as a
/// granted `LegendRuleDoesntApply` on the permanents you control.
#[test]
fn hall_of_echoes_legend_rule_line_is_a_granted_exemption() {
    use crate::types::ability::ContinuousModification;
    use crate::types::statics::StaticMode;
    let text = "{T}: Add {C}.\n{5}: This land becomes a copy of target creature you control until end of turn. The \"legend rule\" doesn't apply to permanents you control this turn.";
    assert_fully_parsed(text, "Hall of Echoes", &["Land"], &[]);
    let parsed = parse(text, "Hall of Echoes", &[], &["Land"], &[]);
    let copy = &parsed.abilities[1];
    let sub = copy.sub_ability.as_ref().expect("legend line");
    let Effect::GenericEffect {
        static_abilities, ..
    } = &*sub.effect
    else {
        panic!("{sub:#?}");
    };
    assert!(static_abilities[0]
        .modifications
        .contains(&ContinuousModification::AddStaticMode {
            mode: StaticMode::LegendRuleDoesntApply
        }));
}

/// CR 608.2d: Necromantic Selection chooses ONE card among the destroyed.
#[test]
fn necromantic_selection_chooses_one_destroyed_card() {
    use crate::types::ability::ZoneChoiceCandidateSource;
    let text = "Destroy all creatures, then return a creature card put into a graveyard this way to the battlefield under your control. It's a black Zombie in addition to its other colors and types. Exile Necromantic Selection.";
    assert_fully_parsed(text, "Necromantic Selection", &["Sorcery"], &[]);
    let dbg = format!(
        "{:?}",
        parse(text, "Necromantic Selection", &[], &["Sorcery"], &[])
    );
    assert!(dbg.contains("ChooseFromZone"), "{dbg}");
    assert!(
        dbg.contains(&format!("{:?}", ZoneChoiceCandidateSource::Tracked)),
        "{dbg}"
    );
}

/// CR 505.1: Forge Anew's instant-speed equip is limited to your turn.
#[test]
fn forge_anew_instant_equip_is_your_turn_only() {
    use crate::types::ability::StaticCondition;
    let text = "When this enchantment enters, return target Equipment card from your graveyard to the battlefield.\nDuring your turn, you may activate equip abilities any time you could cast an instant.\nYou may pay {0} rather than pay the equip cost of the first equip ability you activate during each of your turns.";
    assert_fully_parsed(text, "Forge Anew", &["Enchantment"], &[]);
    let parsed = parse(text, "Forge Anew", &[], &["Enchantment"], &[]);
    let timing = parsed
        .statics
        .iter()
        .find(|d| {
            matches!(
                d.mode,
                crate::types::statics::StaticMode::ActivateAsInstant { .. }
            )
        })
        .expect("timing permission");
    assert_eq!(timing.condition, Some(StaticCondition::DuringYourTurn));
}

/// CR 122.1 + CR 614.1a: Winding Constrictor's second line is about the
/// counters a PLAYER gets.
#[test]
fn winding_constrictor_player_line_is_player_scoped() {
    use crate::types::ability::CounterReplacementSubject;
    let text = "If one or more counters would be put on an artifact or creature you control, that many plus one of each of those kinds of counters are put on that permanent instead.\nIf you would get one or more counters, you get that many plus one of each of those kinds of counters instead.";
    assert_fully_parsed(text, "Winding Constrictor", &["Creature"], &["Snake"]);
    let parsed = parse(text, "Winding Constrictor", &[], &["Creature"], &["Snake"]);
    assert_eq!(parsed.replacements.len(), 2, "{parsed:#?}");
    assert_eq!(
        parsed.replacements[1].counter_replacement_subject,
        CounterReplacementSubject::PlayerRecipient
    );
    assert_eq!(
        parsed.replacements[0].counter_replacement_subject,
        CounterReplacementSubject::Recipient
    );
}

/// CR 603.7 + CR 614.1c: Teferi's Time Twist's "+1/+1 counter if it enters as
/// a creature" rides on the delayed return.
#[test]
fn teferis_time_twist_counter_rides_on_the_delayed_return() {
    let text = "Exile target permanent you control. Return that card to the battlefield under its owner's control at the beginning of the next end step. If it enters as a creature, it enters with an additional +1/+1 counter on it.";
    assert_fully_parsed(text, "Teferi's Time Twist", &["Instant"], &[]);
    let parsed = parse(text, "Teferi's Time Twist", &[], &["Instant"], &[]);
    let delayed = parsed.abilities[0]
        .sub_ability
        .as_ref()
        .expect("delayed return");
    assert!(delayed.sub_ability.is_none(), "{delayed:#?}");
    let Effect::CreateDelayedTrigger { effect, .. } = &*delayed.effect else {
        panic!("expected the delayed return, got {:?}", delayed.effect);
    };
    let Effect::ChangeZone {
        conditional_enter_with_counters,
        ..
    } = &*effect.effect
    else {
        panic!("expected the return, got {:?}", effect.effect);
    };
    assert_eq!(conditional_enter_with_counters.len(), 1, "{effect:#?}");
}

/// Season of Gathering's {P}{P} mode reads "of the chosen type" as the chosen
/// CARD type.
#[test]
fn season_of_gathering_destroys_the_chosen_card_type() {
    use crate::types::ability::FilterProp;
    let text = "Choose up to five {P} worth of modes. You may choose the same mode more than once.\n{P} — Put a +1/+1 counter on a creature you control. It gains vigilance and trample until end of turn.\n{P}{P} — Choose artifact or enchantment. Destroy all permanents of the chosen type.\n{P}{P}{P} — Draw cards equal to the greatest power among creatures you control.";
    let parsed = parse(text, "Season of Gathering", &[], &["Sorcery"], &[]);
    let dbg = format!("{parsed:?}");
    assert!(
        dbg.contains(&format!("{:?}", FilterProp::IsChosenCardType)),
        "{dbg}"
    );
    assert!(
        !dbg.contains(&format!("{:?}", FilterProp::IsChosenCreatureType)),
        "{dbg}"
    );
}

/// Proft's Eidetic Memory's combat trigger is fully parsed ("more than one
/// card this turn").
#[test]
fn proft_eidetic_memory_combat_trigger_parses() {
    let text = "When Proft's Eidetic Memory enters, draw a card.\nYou have no maximum hand size.\nAt the beginning of combat on your turn, if you've drawn more than one card this turn, put X +1/+1 counters on target creature you control, where X is the number of cards you've drawn this turn minus one.";
    assert_fully_parsed(text, "Proft's Eidetic Memory", &["Enchantment"], &[]);
}

/// CR 202.3: Kozilek's Unsealing — "a creature spell with mana value 4, 5, or
/// 6" keeps the whole number list (the trigger used to stop at the first comma
/// and read only "mana value 4").
#[test]
fn kozilek_unsealing_reads_the_mana_value_list() {
    use crate::types::ability::{Comparator, FilterProp, QuantityExpr};
    let parsed = parse(
        "Whenever you cast a creature spell with mana value 4, 5, or 6, create two 0/1 colorless Eldrazi Spawn creature tokens with \"Sacrifice this token: Add {C}.\"",
        "Kozilek's Unsealing",
        &[],
        &["Enchantment"],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert!(
        matches!(
            &*trigger.execute.as_ref().unwrap().effect,
            Effect::Token { .. }
        ),
        "{trigger:#?}"
    );
    let json = serde_json::to_string(&trigger.valid_card).unwrap();
    for value in [4, 5, 6] {
        let cmc = FilterProp::Cmc {
            comparator: Comparator::EQ,
            value: QuantityExpr::Fixed { value },
        };
        assert!(
            json.contains(&serde_json::to_string(&cmc).unwrap()),
            "mana value {value} missing: {json}"
        );
    }
}

/// CR 106.6 + CR 702.114a: Corrupted Crossroads — "Spend this mana only to
/// cast a spell with devoid."
#[test]
fn corrupted_crossroads_mana_is_only_for_devoid_spells() {
    use crate::types::ability::ManaSpendRestriction;
    use crate::types::keywords::KeywordKind;
    let parsed = parse(
        "{T}, Pay 1 life: Add one mana of any color. Spend this mana only to cast a spell with devoid.",
        "Corrupted Crossroads",
        &[],
        &["Land"],
        &[],
    );
    let ability = &parsed.abilities[0];
    let Effect::Mana { restrictions, .. } = &*ability.effect else {
        panic!("expected mana, got {:?}", ability.effect);
    };
    assert_eq!(
        restrictions,
        &vec![ManaSpendRestriction::SpellWithKeywordKind(
            KeywordKind::Devoid
        )]
    );
    assert!(ability.sub_ability.is_none(), "{ability:#?}");
}

/// CR 608.2i + CR 111.1: Gyome, Master Chef — "the number of nontoken
/// creatures you had enter the battlefield under your control this turn" is the
/// entry-ledger tally, and its "this turn" is not a duration on the Food.
#[test]
fn gyome_counts_nontoken_creatures_that_entered() {
    use crate::types::ability::{FilterProp, PlayerScope, QuantityExpr, QuantityRef};
    let parsed = parse(
        "At the beginning of your end step, create a number of Food tokens equal to the number of nontoken creatures you had enter the battlefield under your control this turn.",
        "Gyome, Master Chef",
        &[],
        &["Creature"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    assert!(execute.duration.is_none(), "{execute:#?}");
    let Effect::Token { count, .. } = &*execute.effect else {
        panic!("expected Food tokens, got {:?}", execute.effect);
    };
    let QuantityExpr::Ref {
        qty:
            QuantityRef::BattlefieldEntriesThisTurn {
                player,
                filter,
                window: TurnWindow::ThisTurn,
            },
    } = count
    else {
        panic!("expected the entry tally, got {count:?}");
    };
    assert_eq!(player, &PlayerScope::Controller);
    let TargetFilter::Typed(typed) = filter else {
        panic!("{filter:?}");
    };
    assert!(
        typed.properties.contains(&FilterProp::NonToken),
        "{typed:?}"
    );
}

/// CR 700.2: Typhoid Mary, Fractured — "choose one at random. If you discarded
/// a card this turn, you choose one instead."
#[test]
fn typhoid_mary_discard_turns_the_random_mode_into_a_choice() {
    use crate::types::ability::{ModalSelectionConstraint, TargetSelectionMode};
    let parsed = parse(
        "Whenever Typhoid Mary attacks, choose one at random. If you discarded a card this turn, you choose one instead.\n• Mary — Create a Treasure token.\n• Typhoid Mary — Draw a card.\n• Bloody Mary — Each opponent loses 2 life and you gain 2 life.",
        "Typhoid Mary, Fractured",
        &[],
        &["Creature"],
        &[],
    );
    let modal = parsed.triggers[0]
        .execute
        .as_ref()
        .expect("execute")
        .modal
        .as_ref()
        .expect("modal trigger");
    assert_eq!(modal.selection, TargetSelectionMode::Random);
    assert!(
        modal
            .constraints
            .iter()
            .any(|c| matches!(c, ModalSelectionConstraint::ConditionalSelection { .. })),
        "{modal:#?}"
    );
}

/// CR 607.2d: Dauntless Bodyguard — the activated ability's "the chosen
/// creature" names the object the as-enters choice remembers, so the choice
/// becomes a remembered pick and the grant applies to `ChosenCard`.
#[test]
fn chosen_object_reader_links_an_activated_ability_to_the_entry_choice() {
    let parsed = parse(
        "As this creature enters, choose another creature you control.\nSacrifice this creature: The chosen creature gains indestructible until end of turn.",
        "Dauntless Bodyguard",
        &[],
        &["Creature"],
        &["Human", "Knight"],
    );
    assert_eq!(parsed.replacements.len(), 1, "{parsed:#?}");
    let execute = parsed.replacements[0]
        .execute
        .as_deref()
        .expect("the entry choice runs");
    assert!(
        matches!(&*execute.effect, Effect::ChooseObjectsIntoTrackedSet { .. }),
        "{execute:#?}"
    );
    let activated = parsed
        .abilities
        .iter()
        .find(|a| a.cost.is_some())
        .expect("the sacrifice ability");
    let Effect::GenericEffect {
        static_abilities, ..
    } = &*activated.effect
    else {
        panic!("expected a grant, got {:?}", activated.effect);
    };
    assert_eq!(
        static_abilities[0].affected,
        Some(TargetFilter::ChosenCard),
        "{activated:#?}"
    );
}

/// Control: an ability that targets on its own names no chosen object, so it
/// keeps its target and the entry choice links to nothing.
#[test]
fn targeted_ability_does_not_link_to_the_entry_choice() {
    let parsed = parse(
        "As this creature enters, choose another creature you control.\nSacrifice this creature: Target creature gains indestructible until end of turn.",
        "Probe",
        &[],
        &["Creature"],
        &["Human"],
    );
    assert!(parsed.replacements.is_empty(), "{parsed:#?}");
    let activated = parsed
        .abilities
        .iter()
        .find(|a| a.cost.is_some())
        .expect("the sacrifice ability");
    let Effect::GenericEffect { target, .. } = &*activated.effect else {
        panic!("expected a grant, got {:?}", activated.effect);
    };
    assert!(
        matches!(target, Some(TargetFilter::Typed(_))),
        "{activated:#?}"
    );
}

/// CR 115.1 + CR 608.2c: "target player who was dealt combat damage by ~ this
/// turn can't cast noncreature spells" (Hope of Ghirapur) announces the filtered
/// player with a `TargetOnly` head and the prohibition binds "that player".
#[test]
fn relative_clause_player_target_binds_the_cast_prohibition() {
    use crate::types::ability::{GameRestriction, RestrictionPlayerScope};
    let parsed = parse(
        "Flying\nSacrifice this creature: Until your next turn, target player who was dealt combat damage by this creature this turn can't cast noncreature spells.",
        "Hope of Ghirapur",
        &[crate::types::keywords::Keyword::Flying],
        &["Artifact", "Creature"],
        &["Thopter"],
    );
    let activated = parsed
        .abilities
        .iter()
        .find(|a| a.cost.is_some())
        .expect("the sacrifice ability");
    let Effect::TargetOnly { target } = &*activated.effect else {
        panic!("expected a target announcement, got {activated:#?}");
    };
    assert!(
        matches!(target, TargetFilter::PlayerMatching { .. }),
        "{target:#?}"
    );
    let prohibition = activated.sub_ability.as_deref().expect("the prohibition");
    assert!(
        matches!(
            &*prohibition.effect,
            Effect::AddRestriction {
                restriction: GameRestriction::ProhibitActivity {
                    affected_players: RestrictionPlayerScope::ParentTargetedPlayer,
                    ..
                }
            }
        ),
        "{prohibition:#?}"
    );
    assert!(prohibition.duration.is_some(), "{prohibition:#?}");
}

/// Control: a bare "target player" keeps the restriction's own player target.
#[test]
fn bare_player_target_keeps_the_restriction_scope() {
    use crate::types::ability::{GameRestriction, RestrictionPlayerScope};
    let parsed = parse(
        "Sacrifice this creature: Until your next turn, target player can't cast noncreature spells.",
        "Probe",
        &[],
        &["Artifact", "Creature"],
        &["Thopter"],
    );
    let activated = parsed
        .abilities
        .iter()
        .find(|a| a.cost.is_some())
        .expect("the sacrifice ability");
    assert!(
        matches!(
            &*activated.effect,
            Effect::AddRestriction {
                restriction: GameRestriction::ProhibitActivity {
                    affected_players: RestrictionPlayerScope::TargetedPlayer,
                    ..
                }
            }
        ),
        "{activated:#?}"
    );
}

/// CR 508.7 + CR 608.2c: "for each attacking creature, you may reselect which
/// player or permanent that creature is attacking" (Windshaper Planetar) — the
/// loop counts the attacking creatures and each iteration reselects its own
/// member, bound as the parent target.
#[test]
fn per_member_reselection_reads_the_loop_member() {
    use crate::types::ability::{QuantityExpr, QuantityRef};
    let parsed = parse(
        "Flash\nFlying\nWhen this creature enters during the declare attackers step, for each attacking creature, you may reselect which player or permanent that creature is attacking. (It can't attack its controller or their permanents.)",
        "Windshaper Planetar",
        &[
            crate::types::keywords::Keyword::Flash,
            crate::types::keywords::Keyword::Flying,
        ],
        &["Creature"],
        &["Angel"],
    );
    let execute = parsed.triggers[0]
        .execute
        .as_deref()
        .expect("the trigger body");
    assert!(
        matches!(
            &*execute.effect,
            Effect::ReselectAttackTarget {
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{execute:#?}"
    );
    assert!(execute.optional, "{execute:#?}");
    assert!(
        matches!(
            execute.repeat_for,
            Some(QuantityExpr::Ref {
                qty: QuantityRef::ObjectCount { .. }
            })
        ),
        "{execute:#?}"
    );
}

/// CR 508.7 + CR 608.2c: "choose up to two target attacking creatures. For
/// each of them, you may reselect …" (Tuvok) repeats the reselection once per
/// chosen creature, each bound as the parent target.
#[test]
fn per_target_reselection_loops_over_the_chosen_creatures() {
    use crate::types::ability::{QuantityExpr, QuantityRef};
    let parsed = parse(
        "Flash\nWhen Tuvok enters during the declare attackers step, choose up to two target attacking creatures. For each of them, you may reselect which player or permanent that creature is attacking. (A creature can't attack its controller.)",
        "Tuvok, Chief Tactical Officer",
        &[crate::types::keywords::Keyword::Flash],
        &["Creature"],
        &["Vulcan"],
    );
    let execute = parsed.triggers[0]
        .execute
        .as_deref()
        .expect("the trigger body");
    assert!(
        matches!(&*execute.effect, Effect::TargetOnly { .. }),
        "{execute:#?}"
    );
    let reselect = execute.sub_ability.as_deref().expect("the reselection");
    assert!(
        matches!(
            &*reselect.effect,
            Effect::ReselectAttackTarget {
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{reselect:#?}"
    );
    assert!(reselect.optional, "{reselect:#?}");
    assert!(
        matches!(
            &reselect.repeat_for,
            Some(QuantityExpr::Ref {
                qty: QuantityRef::ObjectCount {
                    filter: TargetFilter::ParentTarget
                }
            })
        ),
        "{reselect:#?}"
    );
}

/// CR 608.2c + CR 608.2h: "Count the number of <objects>. <sentence using that
/// number>" folds the counted quantity into the second sentence — Rumbling
/// Ruin's "can't block" reads power against the counter count.
#[test]
fn counted_number_feeds_the_following_sentence() {
    let parsed = parse(
        "When this creature enters, count the number of +1/+1 counters on creatures you control. Creatures your opponents control with power less than or equal to that number can't block this turn.",
        "Rumbling Ruin",
        &[],
        &["Creature"],
        &["Elemental"],
    );
    let execute = parsed.triggers[0]
        .execute
        .as_deref()
        .expect("the trigger runs");
    let text = format!("{execute:?}");
    assert!(!text.contains("Unimplemented"), "{text}");
    let Effect::GenericEffect {
        static_abilities, ..
    } = &*execute.effect
    else {
        panic!("expected a grant, got {:?}", execute.effect);
    };
    assert_eq!(
        static_abilities[0].mode,
        crate::types::statics::StaticMode::CantBlock
    );
    assert!(
        text.contains("PtComparison") && text.contains("CountersOnObjects"),
        "{text}"
    );
}

/// Control: Invincible Hymn's life-total sentence still reads the count, and a
/// second sentence without "that number" is left alone.
#[test]
fn counted_number_keeps_the_life_total_reader_and_needs_the_anaphor() {
    let hymn = parse(
        "Count the number of cards in your library. Your life total becomes that number.",
        "Invincible Hymn",
        &[],
        &["Sorcery"],
        &[],
    );
    let text = format!("{:?}", hymn.abilities);
    assert!(
        !text.contains("Unimplemented") && text.contains("SetLifeTotal"),
        "{text}"
    );
    let probe = parse(
        "Count the number of cards in your library. Draw a card.",
        "Probe",
        &[],
        &["Sorcery"],
        &[],
    );
    let text = format!("{:?}", probe.abilities);
    assert!(text.contains("Unimplemented"), "{text}");
}

/// CR 400.7 + CR 608.2c + CR 303.4f: Auratouched Mage — the "still on the
/// battlefield" gate reads the source, the gated put attaches the found Aura to
/// the source ("it" after a gate that names ~), and "Otherwise" reveals the
/// found card and puts it into the hand. The search has no intrinsic delivery.
#[test]
fn auratouched_mage_gates_the_attached_put_on_the_source_staying() {
    use crate::types::ability::{AbilityCondition, FilterProp, TypedFilter};
    use crate::types::zones::Zone;
    let parsed = parse(
        "When this creature enters, search your library for an Aura card that could enchant it. If this creature is still on the battlefield, put that Aura card onto the battlefield attached to it. Otherwise, reveal the Aura card and put it into your hand. Then shuffle.",
        "Auratouched Mage",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let text = format!("{:?}", parsed.triggers);
    assert!(!text.contains("Unimplemented"), "{text}");
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    assert!(matches!(&*execute.effect, Effect::SearchLibrary { .. }));
    let put = execute.sub_ability.as_deref().expect("gated put");
    assert!(
        matches!(
            &*put.effect,
            Effect::ChangeZone {
                destination: Zone::Battlefield,
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{put:?}"
    );
    assert_eq!(
        put.condition,
        Some(AbilityCondition::SourceMatchesFilter {
            filter: TargetFilter::Typed(TypedFilter {
                properties: vec![FilterProp::InZone {
                    zone: Zone::Battlefield
                }],
                ..Default::default()
            }),
        })
    );
    let attach = put.sub_ability.as_deref().expect("attach");
    assert!(
        matches!(
            &*attach.effect,
            Effect::Attach {
                target: TargetFilter::SelfRef,
                ..
            }
        ),
        "{attach:?}"
    );
    let otherwise = put.else_ability.as_deref().expect("otherwise");
    assert!(
        matches!(
            &*otherwise.effect,
            Effect::Reveal {
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{otherwise:?}"
    );
    let to_hand = otherwise.sub_ability.as_deref().expect("to hand");
    assert!(
        matches!(
            &*to_hand.effect,
            Effect::ChangeZone {
                destination: Zone::Hand,
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{to_hand:?}"
    );
}

/// Control: the bare source-zone gate ("if ~ is on the battlefield") may name
/// a new object an earlier instruction moved, so it stays unread outside an
/// activated ability's head; and "reveal the top card" is not a back-reference.
#[test]
fn source_still_gate_requires_still_and_reveal_needs_a_type_word() {
    let bare = parse(
        "When this creature enters, draw a card. If this creature is on the battlefield, put a +1/+1 counter on it.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    let text = format!("{:?}", bare.triggers);
    assert!(!text.contains("SourceMatchesFilter"), "{text}");
    let still = parse(
        "When this creature enters, draw a card. If this creature is still on the battlefield, put a +1/+1 counter on it.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    let text = format!("{:?}", still.triggers);
    assert!(text.contains("SourceMatchesFilter"), "{text}");
    let top = parse(
        "Look at the top card of your library. Reveal the top card.",
        "Probe",
        &[],
        &["Sorcery"],
        &[],
    );
    let text = format!("{:?}", top.abilities);
    assert!(!text.contains("Reveal { target: ParentTarget"), "{text}");
}

/// CR 707.10d + CR 608.2c + CR 115.1: Feather, Radiant Arbiter — choose any
/// number of other creatures the spell could target, pay {2} for each, then
/// one copy per chosen creature, each targeting its own creature.
#[test]
fn feather_chooses_pays_per_creature_and_copies_onto_each() {
    use crate::types::ability::{CopyRetargetPermission, FilterProp, QuantityExpr, QuantityRef};
    use crate::types::identifiers::TrackedSetId;
    let parsed = parse(
        "Whenever you cast a noncreature spell that targets only Feather, you may choose any number of other creatures that spell could target and pay {2} for each of those creatures. If you do, for each of those creatures, copy that spell. The copy targets that creature.",
        "Feather, Radiant Arbiter",
        &[],
        &["Creature"],
        &["Angel"],
    );
    let text = format!("{:?}", parsed.triggers);
    assert!(!text.contains("Unimplemented"), "{text}");
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let Effect::ChooseObjectsIntoTrackedSet {
        filter: TargetFilter::Typed(typed),
        min: 0,
        max: None,
        ..
    } = &*execute.effect
    else {
        panic!("{execute:?}");
    };
    assert!(typed.properties.contains(&FilterProp::Another));
    assert!(typed
        .properties
        .contains(&FilterProp::CouldBeTargetedByTriggeringSpell));
    let pay = execute.sub_ability.as_deref().expect("pay");
    assert!(
        matches!(
            &*pay.effect,
            Effect::PayCost {
                scale: Some(QuantityExpr::Ref {
                    qty: QuantityRef::TrackedSetSize
                }),
                ..
            }
        ),
        "{pay:?}"
    );
    let copy = pay.sub_ability.as_deref().expect("copy");
    assert!(
        matches!(
            &*copy.effect,
            Effect::CopySpell {
                target: TargetFilter::TriggeringSource,
                retarget: CopyRetargetPermission::RetargetEachCopyToIterationMember,
                ..
            }
        ),
        "{copy:?}"
    );
    assert_eq!(
        copy.repeat_for,
        Some(QuantityExpr::Ref {
            qty: QuantityRef::ObjectCount {
                filter: TargetFilter::TrackedSet {
                    id: TrackedSetId(0)
                },
            },
        })
    );
}

/// Control: "for each of those <noun>" whose noun does not restate the
/// choice's population keeps its prior parse, and "the copy targets that
/// creature" outside a per-member loop does not become a per-member retarget.
#[test]
fn chosen_set_member_loop_needs_a_restating_noun() {
    let parsed = parse(
        "Whenever you cast a noncreature spell that targets only ~, you may choose any number of other creatures that spell could target and pay {2} for each of those creatures. If you do, for each of those artifacts, copy that spell.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    let text = format!("{:?}", parsed.triggers);
    assert!(
        !text.contains("TrackedSet { id: TrackedSetId(0) } } }"),
        "{text}"
    );
    let ivy = parse(
        "Whenever a player casts a spell that targets only a single creature other than ~, you may copy that spell. The copy targets that creature.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    let text = format!("{:?}", ivy.triggers);
    assert!(
        !text.contains("RetargetEachCopyToIterationMember"),
        "{text}"
    );
}

/// CR 116.2h + CR 702.143a: Ranar — "the first card you foretell each turn
/// costs {0} to foretell" frees the {2} foretell action while the controller
/// has foretold nothing this turn.
#[test]
fn ranar_first_foretell_each_turn_is_free() {
    use crate::types::ability::{
        Comparator, PlayerScope, QuantityExpr, QuantityRef, StaticCondition,
    };
    use crate::types::event_kinds::PlayerActionKind;
    use crate::types::mana::SpecialAction;
    use crate::types::statics::{CostModifyMode, StaticMode};
    let parsed = parse(
        "The first card you foretell each turn costs {0} to foretell.",
        "Ranar the Ever-Watchful",
        &[],
        &["Creature"],
        &[],
    );
    let def = &parsed.statics[0];
    assert_eq!(
        def.mode,
        StaticMode::ReduceActionCost {
            action: SpecialAction::Foretell,
            mode: CostModifyMode::Reduce,
            amount: 2,
        }
    );
    assert_eq!(
        def.condition,
        Some(StaticCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::PlayerActionsThisTurn {
                    player: PlayerScope::Controller,
                    action: PlayerActionKind::Foretell,
                },
            },
            comparator: Comparator::EQ,
            rhs: QuantityExpr::Fixed { value: 0 },
        })
    );
}

/// Control: "{0} to <action>" is read only for foretell, and the plain plot
/// reduction keeps no per-turn condition.
#[test]
fn zero_cost_action_form_is_foretell_only() {
    let plot = parse(
        "Plotting cards from your hand costs {1} less.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    assert!(plot.statics[0].condition.is_none(), "{:?}", plot.statics);
    let probe = parse(
        "Plotting cards from your hand costs {0} to foretell.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    assert!(
        !format!("{:?}", probe.statics).contains("ReduceActionCost"),
        "{:?}",
        probe.statics
    );
}

/// CR 120.1 + CR 608.2i: Impact Resonance — X is the largest total one source
/// dealt to one permanent or player this turn.
#[test]
fn impact_resonance_reads_the_greatest_damage_by_a_source_to_one_recipient() {
    use crate::types::ability::{
        AggregateFunction, DamageChannel, DamageGroupKey, DamageKindFilter, QuantityRef,
        TargetFilter,
    };
    let parsed = parse(
        "Impact Resonance deals X damage divided as you choose among any number of target creatures, where X is the greatest amount of damage dealt by a source to a permanent or player this turn.",
        "Impact Resonance",
        &[],
        &["Instant"],
        &[],
    );
    let dbg = format!("{:?}", parsed.abilities);
    assert!(!dbg.contains("Unimplemented"), "{dbg}");
    let expected = serde_json::to_string(&QuantityRef::DamageDealtThisTurn {
        source: Box::new(TargetFilter::Any),
        target: Box::new(TargetFilter::Any),
        aggregate: AggregateFunction::Max,
        group_by: Some(DamageGroupKey::SourceAndTarget),
        damage_kind: DamageKindFilter::Any,
        channel: DamageChannel::Total,
    })
    .unwrap();
    assert!(dbg.contains(&expected), "{dbg}");
}

/// Control: the recipient must be named; "by a source this turn" alone is not
/// this grouping.
#[test]
fn greatest_damage_by_a_source_needs_a_recipient() {
    use crate::parser::oracle_nom::quantity::parse_quantity_ref;
    assert!(
        parse_quantity_ref("the greatest amount of damage dealt by a source this turn")
            .map(|(rest, _)| !rest.is_empty())
            .unwrap_or(true)
    );
    let (rest, _) =
        parse_quantity_ref("the greatest amount of damage dealt by a source to a player this turn")
            .unwrap();
    assert!(rest.is_empty());
}

/// CR 601.2 + CR 602.2 + CR 603.4: Laboratory Drudge — "if you've cast a spell
/// from a graveyard or activated an ability of a card in a graveyard this turn"
/// is the `Or` of the cast history and the graveyard activation journal.
#[test]
fn laboratory_drudge_reads_cast_or_activated_from_a_graveyard() {
    use crate::types::ability::{PlayerScope, QuantityRef};
    use crate::types::zones::Zone;
    let parsed = parse(
        "At the beginning of each end step, draw a card if you've cast a spell from a graveyard or activated an ability of a card in a graveyard this turn.",
        "Laboratory Drudge",
        &[],
        &["Creature"],
        &["Zombie"],
    );
    let dbg = format!("{:?}", parsed.triggers);
    assert!(!dbg.contains("Unimplemented"), "{dbg}");
    let expected = serde_json::to_string(&QuantityRef::AbilitiesActivatedThisTurn {
        player: PlayerScope::Controller,
        source_zone: Some(Zone::Graveyard),
    })
    .unwrap();
    assert!(dbg.contains(r#""condition":{"type":"Or""#), "{dbg}");
    assert!(dbg.contains(&expected), "{dbg}");
    assert!(dbg.contains(r#""type":"SpellsCast""#), "{dbg}");
}

/// The lone activation act reads alone; a lone cast act stays with the plain
/// cast-history reading (no `Or`).
#[test]
fn turn_history_act_alone_and_cast_alone() {
    use crate::parser::oracle_nom::condition::parse_inner_condition;
    let (rest, alone) =
        parse_inner_condition("you've activated an ability of a card in a graveyard this turn")
            .unwrap();
    assert!(rest.is_empty());
    assert!(
        format!("{alone:?}").contains("AbilitiesActivatedThisTurn"),
        "{alone:?}"
    );
    let (_, cast) =
        parse_inner_condition("you've cast a spell from a graveyard this turn").unwrap();
    let dbg = format!("{cast:?}");
    assert!(dbg.contains("SpellsCast") && !dbg.contains("Or {"), "{dbg}");
}

/// CR 108.3 + CR 109.5: Pendant of Prosperity — "~'s owner draws a card, then
/// that player may put a land card from their hand onto the battlefield" is a
/// source-owner player scope: the draw and the "that player" continuation both
/// run for the owner, and the land comes from the scoped player's hand.
#[test]
fn pendant_of_prosperity_owner_scope_carries_into_that_player() {
    let parsed = parse(
        "{2}, {T}: Draw a card, then you may put a land card from your hand onto the battlefield. This artifact's owner draws a card, then that player may put a land card from their hand onto the battlefield.",
        "Pendant of Prosperity",
        &[],
        &["Artifact"],
        &[],
    );
    let dbg = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!dbg.contains("Unimplemented"), "{dbg}");
    assert_eq!(
        dbg.matches(r#""player_scope":{"type":"SourceOwner"}"#)
            .count(),
        2,
        "{dbg}"
    );
    assert!(
        dbg.contains(r#""actor":{"Player":{"player":{"type":"ScopedPlayer"}}}"#),
        "{dbg}"
    );
}

/// The same carry for an "each opponent" scope: "then that player discards"
/// is the iterated opponent, not the controller of a parent target.
#[test]
fn each_opponent_then_that_player_is_the_scoped_player() {
    let parsed = parse(
        "{T}: Each opponent draws a card, then that player discards a card.",
        "Test Relic",
        &[],
        &["Artifact"],
        &[],
    );
    let dbg = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        dbg.contains(r#""type":"Discard","count":{"type":"Fixed","value":1},"target":{"type":"ScopedPlayer"}"#),
        "{dbg}"
    );
}

/// Control: other source-owner forms keep their routes — "~'s owner shuffles it
/// into their library" is not a card-flow player scope.
#[test]
fn source_owner_shuffle_is_not_a_player_scope() {
    let parsed = parse(
        "{U}: Test Sphinx's owner shuffles it into their library.",
        "Test Sphinx",
        &[],
        &["Creature"],
        &["Sphinx"],
    );
    let dbg = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!dbg.contains("Unimplemented"), "{dbg}");
    assert!(!dbg.contains("SourceOwner"), "{dbg}");
}

/// Boreas Charger: "choose an opponent who controls more lands than you"
/// restricts the choice, and the search's "equal to the difference" reads the
/// chosen player's lands against the controller's, gated on that comparison.
#[test]
fn boreas_charger_difference_reads_the_chosen_opponent_comparison() {
    let parsed = parse(
        "Flying\nWhen this creature leaves the battlefield, choose an opponent who controls more lands than you. Search your library for a number of Plains cards equal to the difference, reveal those cards, put one of them onto the battlefield tapped and the rest into your hand, then shuffle.",
        "Boreas Charger",
        &[],
        &["Creature"],
        &["Pegasus"],
    );
    let dbg = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!dbg.contains("Unimplemented"), "{dbg}");
    assert!(!dbg.contains(r#""name":"difference""#), "{dbg}");
    let chosen_lands = r#"{"type":"Ref","qty":{"type":"ObjectCount","filter":{"type":"Typed","type_filters":["Land"],"controller":{"ChosenPlayer":{"index":0}},"properties":[]}}}"#;
    let your_lands = r#"{"type":"Ref","qty":{"type":"ObjectCount","filter":{"type":"Typed","type_filters":["Land"],"controller":"You","properties":[]}}}"#;
    assert!(
        dbg.contains(r#""restriction":{"type":"ControlsCount","relation":{"type":"All"},"filter":{"type":"Typed","type_filters":["Land"],"controller":null,"properties":[]},"comparator":"GT""#),
        "{dbg}"
    );
    assert!(
        dbg.contains(&format!(
            r#""count":{{"type":"Difference","left":{chosen_lands},"right":{your_lands}}}"#
        )),
        "{dbg}"
    );
    assert!(
        dbg.contains(&format!(
            r#""condition":{{"type":"QuantityCheck","lhs":{chosen_lands},"comparator":"GT","rhs":{your_lands}}}"#
        )),
        "{dbg}"
    );
}

/// Control: a search for "a number of … equal to the difference" with no
/// comparison anywhere to read is an honest gap, not a one-card search.
#[test]
fn unbound_difference_search_is_unimplemented() {
    let parsed = parse(
        "When this creature enters, search your library for a number of Plains cards equal to the difference, reveal those cards, put them into your hand, then shuffle.",
        "Test Pegasus",
        &[],
        &["Creature"],
        &["Pegasus"],
    );
    let dbg = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        dbg.contains(r#""name":"search","description":"cards equal to the difference""#),
        "{dbg}"
    );
    assert!(!dbg.contains(r#""type":"SearchLibrary""#), "{dbg}");
}

/// "If a card with the chosen name is revealed this way" (Isperia, Denied!) is
/// an existential gate over the revealed set; the search heads the gated
/// sentence, so its "then shuffle" is not gated a second time after the search.
#[test]
fn chosen_name_revealed_this_way_gates_the_search_once() {
    let parsed = parse(
        "Flying\nWhenever Isperia deals combat damage to a player, choose a card name. That player reveals their hand. If a card with the chosen name is revealed this way, search your library for a creature card with flying, reveal it, put it into your hand, then shuffle.",
        "Isperia the Inscrutable",
        &[],
        &["Creature"],
        &["Sphinx"],
    );
    let dbg = serde_json::to_string(&parsed.triggers).unwrap();
    let gate = r#""condition":{"type":"QuantityCheck","lhs":{"type":"Ref","qty":{"type":"FilteredTrackedSetSize","filter":{"type":"And","filters":[{"type":"Typed","type_filters":["Card"],"controller":null,"properties":[]},{"type":"HasChosenName"}]}}},"comparator":"GE","rhs":{"type":"Fixed","value":1}}"#;
    assert_eq!(dbg.matches(gate).count(), 1, "{dbg}");
    assert!(dbg.contains(r#""type":"Shuffle""#), "{dbg}");
}

/// Denied!: the counter is gated on the named card being in the revealed hand.
#[test]
fn denied_counters_only_when_the_named_card_is_revealed() {
    let parsed = parse(
        "Choose a card name, then target spell's controller reveals their hand. If a card with the chosen name is revealed this way, counter that spell.",
        "Denied!",
        &[],
        &["Instant"],
        &[],
    );
    let dbg = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        dbg.contains(r#""type":"Counter","target":{"type":"ParentTarget"}},"cost":null,"sub_ability":null,"duration":null,"description":null,"target_prompt":null,"condition":{"type":"QuantityCheck","lhs":{"type":"Ref","qty":{"type":"FilteredTrackedSetSize""#),
        "{dbg}"
    );
}

/// Control: a bare "if a card is revealed this way" names no property, so the
/// existential gate does not claim it (it would always hold after a reveal).
#[test]
fn bare_card_revealed_this_way_is_not_the_existential_gate() {
    let parsed = parse(
        "Target player reveals their hand. If a card is revealed this way, you draw a card.",
        "Test Peek",
        &[],
        &["Sorcery"],
        &[],
    );
    let dbg = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!dbg.contains("FilteredTrackedSetSize"), "{dbg}");
}

/// "You tap an untapped creature an opponent controls" names the tapper
/// (`valid_source` = something you control); "<permanent> an opponent controls
/// becomes tapped" names none.
#[test]
fn you_tap_names_the_tapper_and_becomes_tapped_does_not() {
    let you_tap = parse(
        "Whenever you tap an untapped creature an opponent controls, you gain 1 life.",
        "Test Warden",
        &[],
        &["Creature"],
        &["Human"],
    );
    let becomes = parse(
        "Whenever a Forest an opponent controls becomes tapped, you gain 1 life.",
        "Test Leech",
        &[],
        &["Enchantment"],
        &[],
    );
    use crate::types::ability::{ControllerRef, TypedFilter};
    use crate::types::triggers::TriggerMode;
    let you_tap_trigger = &you_tap.triggers[0];
    let becomes_trigger = &becomes.triggers[0];
    assert_eq!(you_tap_trigger.mode, TriggerMode::Taps);
    assert_eq!(becomes_trigger.mode, TriggerMode::Taps);
    assert_eq!(
        you_tap_trigger.valid_source,
        Some(TargetFilter::Typed(
            TypedFilter::default().controller(ControllerRef::You)
        ))
    );
    assert_eq!(becomes_trigger.valid_source, None);
}

/// "If it isn't being declared as an attacker" is the negated attack-declaration
/// tap condition, and the effect after it parses.
#[test]
fn not_being_declared_as_an_attacker_gates_the_tap_trigger() {
    use crate::types::ability::TriggerCondition;
    for text in [
        "Whenever a creature an opponent controls becomes tapped, if it isn't being declared as an attacker, you may draw a card.",
        "Whenever a creature an opponent controls becomes tapped, if it is not being declared as an attacker, put a +1/+1 counter on Test Geist.",
    ] {
        let parsed = parse(text, "Test Geist", &[], &["Creature"], &["Spirit"]);
        let trigger = &parsed.triggers[0];
        assert_eq!(
            trigger.condition,
            Some(TriggerCondition::Not {
                condition: Box::new(TriggerCondition::ObjectTappedByAttackDeclaration)
            }),
            "{text}"
        );
        let json = serde_json::to_string(&trigger.execute).unwrap();
        assert!(!json.contains("Unimplemented"), "{json}");
    }
}

/// "If they were attacked this turn by an Assassin you controlled" counts this
/// turn's declarations of a matching attacker that attacked the event player.
#[test]
fn attacked_this_turn_by_a_described_creature_gates_the_trigger() {
    let parsed = parse(
        "Whenever a player loses the game, if they were attacked this turn by an Assassin you controlled, you win the game.",
        "Test Lord",
        &[],
        &["Creature"],
        &["Human", "Assassin"],
    );
    let trigger = &parsed.triggers[0];
    let condition = serde_json::to_string(&trigger.condition).unwrap();
    for needle in [
        "\"QuantityComparison\"",
        "\"AttackedThisTurn\"",
        "\"scope\":\"All\"",
        "Assassin",
        "\"controller\":\"You\"",
        "\"defender\":\"TriggeringPlayer\"",
    ] {
        assert!(condition.contains(needle), "{needle} in {condition}");
    }
    let execute = serde_json::to_string(&trigger.execute).unwrap();
    assert!(!execute.contains("Unimplemented"), "{execute}");
}

#[test]
fn look_at_target_face_down_creature_is_a_private_reveal() {
    let parsed = parse(
        "{2}{W}: Look at target face-down creature.",
        "Aven Soulgazer",
        &[],
        &["Creature"],
        &["Bird", "Cleric"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(json.contains(r#""type":"Reveal""#), "{json}");
    assert!(json.contains(r#""disclosure":"Look""#), "{json}");
    assert!(json.contains("FaceDown"), "{json}");
    assert!(!json.contains("Unimplemented"), "{json}");

    // "Reveal target face-down permanent" stays a public reveal.
    let parsed = parse(
        "When this creature enters, reveal target face-down permanent.",
        "Revealer",
        &[],
        &["Creature"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(json.contains(r#""type":"Reveal""#), "{json}");
    assert!(!json.contains("disclosure"), "{json}");
}

#[test]
fn first_or_second_resolution_condition_is_at_most_two() {
    let parsed = parse(
        "Alliance — Whenever another creature you control enters, create a Treasure token if this is the first or second time this ability has resolved this turn. Otherwise, you may pay {X}. When you do, this creature deals X damage to any target.",
        "Rose Room Treasurer",
        &[],
        &["Creature"],
        &["Human", "Citizen"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains(r#""type":"AbilityUseCountThisTurn","comparator":"LE","n":2"#),
        "{json}"
    );
    assert!(!json.contains("Unimplemented"), "{json}");
    // CR 603.12: the "When you do" reflexive follows only the otherwise
    // branch, the one that offers the {X} payment.
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    assert!(execute.sub_ability.is_none(), "{execute:#?}");
    let otherwise = execute.else_ability.as_deref().expect("otherwise branch");
    let reflexive = otherwise.sub_ability.as_deref().expect("reflexive");
    assert!(
        matches!(*reflexive.effect, Effect::DealDamage { .. }),
        "{otherwise:#?}"
    );
}

#[test]
fn event_trigger_after_an_untargeted_choice_watches_the_chosen_set() {
    let parsed = parse(
        "At the beginning of combat on your turn, you may discard a card. If you do, choose a creature. Whenever that creature deals combat damage to a player this turn, you draw two cards.",
        "Azra Oddsmaker",
        &[],
        &["Creature"],
        &["Azra", "Warrior"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    // CR 603.7c: "that creature" names the chosen creature's set, and the
    // delayed trigger reads the set its creating resolution published.
    assert!(
        json.contains(r#""valid_source":{"type":"TrackedSet","id":0}"#),
        "{json}"
    );
    assert!(json.contains(r#""uses_tracked_set":true"#), "{json}");
}

/// CR 603.4 + CR 702.154c: Aradesh, the Founder — "if it enlisted a creature
/// this combat" is an intervening-if on the triggering attacker, and "the
/// creature that attacked" names that attacker.
#[test]
fn aradesh_the_founder_gates_on_the_attacker_having_enlisted() {
    let parsed = parse(
        "Enlist (As this creature attacks, you may tap a nonattacking creature you control without summoning sickness. When you do, add its power to this creature's until end of turn.)\nWhenever a creature you control attacks, if it enlisted a creature this combat, the creature that attacked gains double strike until end of turn. If that creature's power is 4 or greater, draw a card.",
        "Aradesh, the Founder",
        &[crate::types::keywords::Keyword::Enlist],
        &["Creature"],
        &["Human", "Soldier"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(
            r#""condition":{"type":"EventObjectMatchesFilter","filter":{"type":"Typed","type_filters":["Creature"],"controller":null,"properties":[{"type":"EnlistedThisCombat"}]}}"#
        ),
        "{json}"
    );
    assert!(json.contains(r#""keyword":"DoubleStrike""#), "{json}");
    assert!(
        json.contains(r#""target":{"type":"TriggeringSource"}"#),
        "{json}"
    );
}

/// CR 603.4 + CR 208.1: Sigil Captain — "if that creature is 1/1" is an exact
/// power-and-toughness intervening-if on the entering creature.
#[test]
fn sigil_captain_gates_on_the_entering_creature_being_one_one() {
    let parsed = parse(
        "Whenever a creature you control enters, if that creature is 1/1, put two +1/+1 counters on it.",
        "Sigil Captain",
        &[],
        &["Creature"],
        &["Rhino", "Soldier"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    for stat in ["Power", "Toughness"] {
        let prop = format!(
            r#"{{"type":"PtComparison","stat":"{stat}","scope":"Current","comparator":"EQ","value":{{"type":"Fixed","value":1}}}}"#
        );
        assert!(json.contains(&prop), "{stat}: {json}");
    }
    assert!(
        json.contains(r#""type":"ZoneChangeObjectMatchesFilter""#),
        "{json}"
    );
}

/// CR 603.4 + CR 700.4: Taeko, the Patient Avalanche — "if it didn't die" on a
/// leaves-the-battlefield trigger is the negated battlefield-to-graveyard move.
#[test]
fn taeko_gates_on_the_departure_not_being_a_death() {
    let parsed = parse(
        "Taeko enters tapped.\nWhenever another creature you control leaves the battlefield, if it didn't die, scry 1 and put a +1/+1 counter on Taeko.\nWhenever Taeko attacks, you may pay {U/B}. When you do, target attacking creature can't be blocked this turn.",
        "Taeko, the Patient Avalanche",
        // Card data lists the Scry keyword action.
        &["Scry".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Turtle", "Ninja"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(
            r#""condition":{"type":"Not","condition":{"type":"ZoneChangeObjectMatchesFilter","origin":"Battlefield","destination":"Graveyard""#
        ),
        "{json}"
    );
}

/// CR 701.24a: Psychogenic Probe — "a spell or ability causes a player to
/// shuffle their library" is that player's shuffle event; "that player" is the
/// shuffling player.
#[test]
fn psychogenic_probe_triggers_on_a_player_shuffle() {
    let parsed = parse(
        "Whenever a spell or ability causes a player to shuffle their library, this artifact deals 2 damage to that player.",
        "Psychogenic Probe",
        &[],
        &["Artifact"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains(r#""mode":"Shuffled""#), "{json}");
    assert!(
        json.contains(r#""target":{"type":"TriggeringPlayer"}"#),
        "{json}"
    );
}

/// CR 508.3c + CR 603.2: "Whenever you attack with creatures with total power N
/// or greater" is the attack declaration whose attackers sum to N power: an
/// event-time comparison over the attacking creatures you control. Desert
/// Were-Worm's "for the first time each turn" is its once-per-turn limit.
#[test]
fn attack_with_total_power_reads_the_summed_power_of_the_attackers() {
    for (text, name, keywords, types, subtypes, threshold) in [
        (
            "This creature gets +2/+0 for each Mountain you control.\nWhenever you attack with creatures with total power 12 or greater for the first time each turn, untap all attacking creatures. After this phase, there is an additional combat phase.",
            "Desert Were-Worm",
            vec![],
            "Creature",
            vec!["Dragon", "Wurm"],
            12,
        ),
        (
            "Whenever you cast a colorless creature spell, manifest the top card of your library. (Put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)\nWhenever you attack with creatures with total power 6 or greater, you may turn a face-down creature you control face up.",
            "Ugin's Mastery",
            vec!["Manifest".parse::<crate::types::keywords::Keyword>().unwrap()],
            "Enchantment",
            vec![],
            6,
        ),
    ] {
        let parsed = parse(text, name, &keywords, &[types], &subtypes);
        let json = serde_json::to_string(&parsed.triggers).unwrap();
        assert!(!json.contains("Unimplemented"), "{name}: {json}");
        assert!(!json.contains(r#""Unknown""#), "{name}: {json}");
        assert!(json.contains(r#""mode":"YouAttack""#), "{name}: {json}");
        assert!(
            json.contains(r#""type":"PropertyAggregate","function":"Sum","property":"Power""#),
            "{name}: {json}"
        );
        assert!(json.contains(r#"{"type":"Attacking"}"#), "{name}: {json}");
        let rhs = format!(r#""comparator":"GE","rhs":{{"type":"Fixed","value":{threshold}}}"#);
        assert!(json.contains(&rhs), "{name}: {json}");
    }
}

/// CR 400.1 + CR 603.2c: Dennick, Pious Apparition — "one or more creature cards
/// are put into graveyards from anywhere" is the batched move of creature cards
/// to any player's graveyard, limited to once each turn.
#[test]
fn dennick_triggers_on_creature_cards_put_into_any_graveyard() {
    let parsed = parse(
        "Flying\nWhenever one or more creature cards are put into graveyards from anywhere, investigate. This ability triggers only once each turn. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nIf Dennick would be put into a graveyard from anywhere, exile it instead.",
        "Dennick, Pious Apparition",
        &[
            crate::types::keywords::Keyword::Flying,
            "Investigate".parse::<crate::types::keywords::Keyword>().unwrap(),
        ],
        &["Creature"],
        &["Spirit", "Soldier"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(!json.contains(r#""Unknown""#), "{json}");
    assert!(json.contains(r#""mode":"ChangesZoneAll""#), "{json}");
    assert!(json.contains(r#""destination":"Graveyard""#), "{json}");
    assert!(json.contains("OncePerTurn"), "{json}");
    assert!(!json.contains(r#""type":"Owned""#), "{json}");
}

/// CR 122.1: Coiling Stalker — "target creature you control that doesn't have a
/// +1/+1 counter on it" is the EQ-0 counter bound on the target.
#[test]
fn coiling_stalker_targets_a_creature_without_a_plus_one_counter() {
    let parsed = parse(
        "Ninjutsu {1}{G} ({1}{G}, Return an unblocked attacker you control to hand: Put this card onto the battlefield from your hand tapped and attacking.)\nWhenever this creature deals combat damage to a player, put a +1/+1 counter on target creature you control that doesn't have a +1/+1 counter on it.",
        "Coiling Stalker",
        &["Ninjutsu".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Snake", "Ninja"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""comparator":"EQ","count":{"type":"Fixed","value":0}"#),
        "{json}"
    );
    assert!(json.contains("P1P1"), "{json}");
}

/// CR 601.2h + CR 602.2b: Vazi, Keen Negotiator — "if mana from a Treasure was
/// spent to cast it or activate it" on "casts a spell or activates an ability"
/// reads the spell's cast payment on the cast trigger and the activation's
/// payment on the activation trigger.
#[test]
fn vazi_reads_the_payment_of_the_spell_or_activation() {
    let parsed = parse(
        "Haste\n{T}: Target opponent creates X Treasure tokens, where X is the number of Treasure tokens you created this turn.\nWhenever an opponent casts a spell or activates an ability, if mana from a Treasure was spent to cast it or activate it, put a +1/+1 counter on target creature, then draw a card.",
        "Vazi, Keen Negotiator",
        &[
            crate::types::keywords::Keyword::Haste,
            "Treasure".parse::<crate::types::keywords::Keyword>().unwrap(),
        ],
        &["Creature"],
        &["Human", "Advisor"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert_eq!(parsed.triggers.len(), 2, "{json}");
    for trigger in &parsed.triggers {
        let one = serde_json::to_string(trigger).unwrap();
        let (expected, absent) = match trigger.mode {
            crate::types::triggers::TriggerMode::SpellCast => ("TriggeringSpell", "SelfObject"),
            crate::types::triggers::TriggerMode::AbilityActivated => {
                ("TriggeringActivation", "TriggeringSpell")
            }
            ref other => panic!("modo inesperado {other:?}: {one}"),
        };
        assert!(one.contains(expected), "{one}");
        assert!(!one.contains(absent), "{one}");
        assert!(one.contains("FromSource"), "{one}");
    }
}

/// CR 608.2c + CR 603.4: "if that player didn't cast a [creature] spell this
/// turn" on a per-player end-step trigger counts the scoped player's spells
/// (Impatience, Predatory Advantage); CR 305.1: "if you didn't play a land this
/// turn" is the land-play history at zero (Mercadian Atlas).
#[test]
fn didnt_this_turn_reads_that_player_or_your_land_drop() {
    for (text, name, types, subtypes, expected) in [
        (
            "At the beginning of each player's end step, if that player didn't cast a spell this turn, this enchantment deals 2 damage to that player.",
            "Impatience",
            &["Enchantment"][..],
            &[][..],
            &["\"SpellsCast\"", "\"ScopedPlayer\""][..],
        ),
        (
            "At the beginning of each opponent's end step, if that player didn't cast a creature spell this turn, create a 2/2 green Lizard creature token.",
            "Predatory Advantage",
            &["Enchantment"][..],
            &[][..],
            &["\"SpellsCast\"", "\"ScopedPlayer\""][..],
        ),
        (
            "At the beginning of your end step, if you didn't play a land this turn, you may draw a card.",
            "Mercadian Atlas",
            &["Artifact"][..],
            &["Book"][..],
            &["\"LandsPlayedThisTurn\""][..],
        ),
    ] {
        let parsed = parse(text, name, &[], types, subtypes);
        let json = serde_json::to_string(&parsed.triggers).unwrap();
        assert!(!json.contains("Unimplemented"), "{name}: {json}");
        assert_eq!(parsed.triggers.len(), 1, "{name}: {json}");
        let condition = serde_json::to_string(&parsed.triggers[0].condition).unwrap();
        for needle in expected {
            assert!(condition.contains(needle), "{name}: {condition}");
        }
        assert!(
            condition.contains(r#""comparator":"EQ","rhs":{"type":"Fixed","value":0}"#),
            "{name}: {condition}"
        );
    }
}

/// CR 402.1: "if you have a card in hand" is hand size ≥ 1 (Imaginary Pet).
#[test]
fn a_card_in_hand_is_a_hand_size_of_at_least_one() {
    let parsed = parse(
        "At the beginning of your upkeep, if you have a card in hand, return this creature to its owner's hand.",
        "Imaginary Pet",
        &[],
        &["Creature"],
        &["Illusion"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let condition = serde_json::to_string(&parsed.triggers[0].condition).unwrap();
    assert!(condition.contains(r#""type":"HandSize""#), "{condition}");
    assert!(
        condition.contains(r#""comparator":"GE","rhs":{"type":"Fixed","value":1}"#),
        "{condition}"
    );
}

/// CR 110.5 + CR 303.4 + CR 301.5: "enchanted permanent is tapped" / "equipped
/// creature is tapped" read the attached permanent's status, never the Aura's
/// or Equipment's own (Volition Reins, Sword of the Paruns).
#[test]
fn attached_subject_tapped_reads_the_attached_permanent() {
    let reins = parse(
        "Enchant permanent\nWhen this Aura enters, if enchanted permanent is tapped, untap it.\nYou control enchanted permanent.",
        "Volition Reins",
        &["Enchant".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Enchantment"],
        &["Aura"],
    );
    let json = serde_json::to_string(&reins.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let condition = serde_json::to_string(&reins.triggers[0].condition).unwrap();
    assert!(!condition.contains("SourceIsTapped"), "{condition}");
    assert!(condition.contains("EnchantedBy"), "{condition}");
    assert!(condition.contains(r#"{"type":"Tapped"}"#), "{condition}");

    let paruns = parse(
        "As long as equipped creature is tapped, tapped creatures you control get +2/+0.\nAs long as equipped creature is untapped, untapped creatures you control get +0/+2.\n{3}: You may tap or untap equipped creature.\nEquip {3}",
        "Sword of the Paruns",
        &["Equip".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Artifact"],
        &["Equipment"],
    );
    let statics = serde_json::to_string(&paruns.statics).unwrap();
    assert!(!statics.contains("SourceIsTapped"), "{statics}");
    assert!(statics.contains("EquippedBy"), "{statics}");
    assert!(statics.contains(r#"{"type":"Untapped"}"#), "{statics}");
}

/// CR 303.4 + CR 608.2c: "You may draw an additional card if Rayne is
/// enchanted" gates the extra draw on the source having an Aura attached.
#[test]
fn rayne_gates_the_extra_draw_on_being_enchanted() {
    let parsed = parse(
        "Whenever you or a permanent you control becomes the target of a spell or ability an opponent controls, you may draw a card. You may draw an additional card if Rayne is enchanted.",
        "Rayne, Academy Chancellor",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""type":"SourceMatchesFilter""#) && json.contains(r#""kind":"Aura""#),
        "{json}"
    );
}

/// CR 603.4 + CR 109.4: "if that player controls a <type>" on a per-player
/// upkeep trigger counts the scoped player's permanents (Spiritual Sanctuary,
/// Urborg Stalker).
#[test]
fn that_player_controls_a_type_counts_the_scoped_players_permanents() {
    for (text, name, types, subtypes) in [
        (
            "At the beginning of each player's upkeep, if that player controls a Plains, they gain 1 life.",
            "Spiritual Sanctuary",
            &["Enchantment"][..],
            &[][..],
        ),
        (
            "At the beginning of each player's upkeep, if that player controls a nonblack, nonland permanent, this creature deals 1 damage to that player.",
            "Urborg Stalker",
            &["Creature"][..],
            &["Horror"][..],
        ),
    ] {
        let parsed = parse(text, name, &[], types, subtypes);
        let json = serde_json::to_string(&parsed.triggers).unwrap();
        assert!(!json.contains("Unimplemented"), "{name}: {json}");
        let condition = serde_json::to_string(&parsed.triggers[0].condition).unwrap();
        assert!(condition.contains(r#""type":"ObjectCount""#), "{name}: {condition}");
        assert!(condition.contains(r#""controller":"ScopedPlayer""#), "{name}: {condition}");
        assert!(
            condition.contains(r#""comparator":"GE","rhs":{"type":"Fixed","value":1}"#),
            "{name}: {condition}"
        );
    }
}

/// CR 115.1 + CR 603.2e: the plural "you become the target of a spell" is the
/// same becomes-target event as "becomes the target of a spell" (Dormant
/// Gomazoa).
#[test]
fn you_become_the_target_of_a_spell_is_a_becomes_target_trigger() {
    let parsed = parse(
        "Flying\nThis creature enters tapped.\nThis creature doesn't untap during your untap step.\nWhenever you become the target of a spell, you may untap this creature.",
        "Dormant Gomazoa",
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Jellyfish"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        !json.contains("Unimplemented") && !json.contains("Unknown"),
        "{json}"
    );
    assert!(json.contains(r#""mode":"BecomesTarget""#), "{json}");
}

/// CR 603.4: "This ability triggers only twice each turn" caps the granted
/// trigger at two firings per turn (Nadu, Winged Wisdom).
#[test]
fn triggers_only_twice_each_turn_is_a_two_firing_cap() {
    let parsed = parse(
        "Flying\nCreatures you control have \"Whenever this creature becomes the target of a spell or ability, reveal the top card of your library. If it's a land card, put it onto the battlefield. Otherwise, put it into your hand. This ability triggers only twice each turn.\"",
        "Nadu, Winged Wisdom",
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Bird", "Wizard"],
    );
    let json = serde_json::to_string(&parsed).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""MaxTimesPerTurn","max":2"#)
            || json.contains(r#""type":"MaxTimesPerTurn","max":2"#),
        "{json}"
    );
}

/// CR 120.1: "for each 1 damage dealt to you this turn" multiplies by the
/// turn's damage history to the controller (Discordant Spirit).
#[test]
fn for_each_one_damage_dealt_to_you_this_turn_reads_the_damage_history() {
    let parsed = parse(
        "At the beginning of each end step, if it's an opponent's turn, put a +1/+1 counter on this creature for each 1 damage dealt to you this turn.\nAt the beginning of your end step, remove all +1/+1 counters from this creature.",
        "Discordant Spirit",
        &[],
        &["Creature"],
        &["Spirit"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("DamageDealtThisTurn"), "{json}");
}

/// CR 602.1a + CR 205.3j: "an ability of a Sarkhan planeswalker" narrows an
/// activation trigger to planeswalkers with that name subtype (Sarkhan's Whelp).
#[test]
fn activate_an_ability_of_a_subtyped_planeswalker() {
    let parsed = parse(
        "Flying\nWhenever you activate an ability of a Sarkhan planeswalker, this creature deals 1 damage to any target.",
        "Sarkhan's Whelp",
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Dragon"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(json.contains(r#""mode":"AbilityActivated""#), "{json}");
    assert!(
        json.contains("Sarkhan") && json.contains("Planeswalker"),
        "{json}"
    );
}

/// CR 700.4 + CR 120.1 + CR 702.9a: "a creature with flying dealt damage by ~
/// this turn dies" keeps the dying object's characteristic (Trophy Hunter).
#[test]
fn dealt_damage_by_dies_keeps_the_dying_creatures_characteristic() {
    let parsed = parse(
        "{1}{G}: This creature deals 1 damage to target creature with flying.\nWhenever a creature with flying dealt damage by this creature this turn dies, put a +1/+1 counter on this creature.",
        "Trophy Hunter",
        &[],
        &["Creature"],
        &["Human", "Archer"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(json.contains(r#""mode":"ChangesZone""#), "{json}");
    assert!(json.contains("Flying"), "{json}");
    assert!(json.contains("DealtDamageBySourceThisTurn"), "{json}");
}

/// CR 603.10a + CR 400.1: "leaves an opponent's graveyard" scopes the leaving
/// card to an opponent's graveyard (Erebos's Titan).
#[test]
fn leaves_an_opponents_graveyard_is_a_scoped_leave_trigger() {
    let parsed = parse(
        "As long as your opponents control no creatures, this creature has indestructible.\nWhenever a creature card leaves an opponent's graveyard, you may discard a card. If you do, return this card from your graveyard to your hand.",
        "Erebos's Titan",
        &[],
        &["Creature"],
        &["Giant"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(json.contains(r#""controller":"Opponent""#), "{json}");
    assert!(json.contains("Graveyard"), "{json}");
}

/// CR 608.2c + CR 603.4: "you control no permanents other than ~ and have no
/// cards in hand" — the right operand elides the shared "you" (Barren Glory).
#[test]
fn intervening_if_conjunction_with_an_elided_you_subject() {
    let parsed = parse(
        "At the beginning of your upkeep, if you control no permanents other than this enchantment and have no cards in hand, you win the game.",
        "Barren Glory",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("\"And\""), "{json}");
    assert!(json.contains("HandSize"), "{json}");
}

/// CR 700.4 + CR 603.4: "another Human died under your control this turn"
/// counts dead Humans other than the source (White Glove Gourmand).
#[test]
fn another_type_died_under_your_control_this_turn() {
    let parsed = parse(
        "When this creature enters, create two 1/1 white Human Soldier creature tokens.\nAt the beginning of your end step, if another Human died under your control this turn, create a Food token.",
        "White Glove Gourmand",
        &[],
        &["Creature"],
        &["Human", "Noble"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("ZoneChangeCountThisTurn"), "{json}");
    assert!(json.contains("Another") && json.contains("Human"), "{json}");
}

/// CR 107.1b: "for each spell you've cast this turn other than the first" is
/// the spell count minus one, clamped at zero (Outlaw Stitcher).
#[test]
fn for_each_spell_cast_other_than_the_first_offsets_by_one() {
    let parsed = parse(
        "When this creature enters, create a 2/2 blue and black Zombie Rogue creature token, then put two +1/+1 counters on that token for each spell you've cast this turn other than the first.\nPlot {4}{U} (You may pay {4}{U} and exile this card from your hand. Cast it as a sorcery on a later turn without paying its mana cost. Plot only as a sorcery.)",
        "Outlaw Stitcher",
        &["Plot".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Human", "Warlock"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("SpellsCast") && json.contains("ClampMin"),
        "{json}"
    );
}

/// CR 508.1 + CR 603.2c: "attack with at least two creatures that have …" is
/// the GE form of the attacker count (Path of Mettle).
#[test]
fn attack_with_at_least_n_creatures_is_a_ge_count() {
    let parsed = parse(
        "When Path of Mettle enters, it deals 1 damage to each creature that doesn't have first strike, double strike, vigilance, or haste.\nWhenever you attack with at least two creatures that have first strike, double strike, vigilance, and/or haste, transform Path of Mettle.",
        "Path of Mettle",
        &["Transform".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(json.contains(r#""mode":"YouAttack""#), "{json}");
    assert!(
        json.contains("Vigilance") && json.contains("Haste"),
        "{json}"
    );
}

/// CR 115.1a + CR 603.7c: "Until end of turn, whenever target creature deals
/// damage" targets the creature on cast and the delayed trigger watches it
/// (Spiritualize).
#[test]
fn until_eot_whenever_target_creature_watches_the_announced_target() {
    let parsed = parse(
        "Until end of turn, whenever target creature deals damage, you gain that much life.\nDraw a card.",
        "Spiritualize",
        &[],
        &["Instant"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(
        json.contains("TargetOnly") && json.contains("ParentTarget"),
        "{json}"
    );
    assert!(json.contains(r#""mode":"DamageDone""#), "{json}");
}

/// CR 201.2 + CR 601.2: "Opponents can't cast spells with the chosen name"
/// keeps the chosen-name qualifier on the prohibited spells (Academic
/// Probation).
#[test]
fn cant_cast_spells_with_the_chosen_name_keeps_the_qualifier() {
    let parsed = parse(
        "Choose one —\n• Choose a nonland card name. Opponents can't cast spells with the chosen name until your next turn.\n• Choose target nonland permanent. Until your next turn, it can't attack or block, and its activated abilities can't be activated.",
        "Academic Probation",
        &[],
        &["Sorcery"],
        &["Lesson"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("CastSpells") && json.contains("HasChosenName"),
        "{json}"
    );
}

/// CR 105.2 + CR 608.2c: "if there is a colorless creature card in your
/// graveyard" counts graveyard cards by color (Grizzled Angler).
#[test]
fn there_is_a_colored_card_in_your_graveyard_gates_the_transform() {
    let parsed = parse(
        "{T}: Mill two cards. Then if there is a colorless creature card in your graveyard, transform this creature. (To mill two cards, put the top two cards of your library into your graveyard.)",
        "Grizzled Angler",
        &[
            "Transform".parse::<crate::types::keywords::Keyword>().unwrap(),
            "Mill".parse::<crate::types::keywords::Keyword>().unwrap(),
        ],
        &["Creature"],
        &["Human"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("Transform") && json.contains("ZoneCardCount") && json.contains("ColorCount"),
        "{json}"
    );
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}

/// CR 121.1 + CR 608.2c: "draws as many cards as they discarded this way"
/// counts the cards the discard moved (Forget).
#[test]
fn draw_as_many_cards_as_discarded_this_way() {
    let parsed = parse(
        "Target player discards two cards, then draws as many cards as they discarded this way.",
        "Forget",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""type":"Draw""#) && json.contains("TrackedSet"),
        "{json}"
    );
}

/// CR 115.1a + CR 603.7c: "Whenever target creature deals damage this turn"
/// on a forecast activation watches the announced target (Paladin of Prahv).
#[test]
fn whenever_target_creature_this_turn_watches_the_announced_target() {
    let parsed = parse(
        "Whenever this creature deals damage, you gain that much life.\nForecast — {1}{W}, Reveal this card from your hand: Whenever target creature deals damage this turn, you gain that much life. (Activate only during your upkeep and only once each turn.)",
        "Paladin of Prahv",
        &["Forecast".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Human", "Knight"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(
        json.contains("TargetOnly") && json.contains("ParentTarget"),
        "{json}"
    );
}

/// CR 303.4 + CR 602.5: "Activate only during your upkeep and only if Hakim
/// isn't enchanted" gates on the source's Aura attachments (Hakim, Loreweaver).
#[test]
fn activate_only_if_the_source_isnt_enchanted() {
    let parsed = parse(
        "Flying\n{U}{U}: Return target Aura card from your graveyard to the battlefield attached to Hakim. Activate only during your upkeep and only if Hakim isn't enchanted.\n{U}{U}, {T}: Destroy all Auras attached to Hakim.",
        "Hakim, Loreweaver",
        &["Flying".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("HasAttachment") && json.contains(r#""Not""#),
        "{json}"
    );
}

/// CR 400.6 + CR 608.2c: a verbless second target conjunct takes "return" from
/// a graveyard-origin primary (Rise).
#[test]
fn return_graveyard_card_and_battlefield_creature_to_hands() {
    let parsed = parse(
        "Return target creature card from a graveyard and target creature on the battlefield to their owners' hands.",
        "Rise",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("Bounce") && json.contains("Graveyard"),
        "{json}"
    );
}

/// CR 105.4 + CR 120.1: "a source of the chosen color deals damage to you"
/// is a damage trigger filtered by the chosen color (Circle of Affliction).
#[test]
fn source_of_the_chosen_color_deals_damage_to_you() {
    let parsed = parse(
        "As this enchantment enters, choose a color.\nWhenever a source of the chosen color deals damage to you, you may pay {1}. If you do, target player loses 1 life and you gain 1 life.",
        "Circle of Affliction",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unknown"), "{json}");
    assert!(
        json.contains("DamageDone") && json.contains("IsChosenColor"),
        "{json}"
    );
}

/// CR 208.1 + CR 115.2: a toughness clause after the zone clause stays on the
/// graveyard target (Thunderkin Awakener).
#[test]
fn graveyard_target_keeps_a_trailing_toughness_clause() {
    let parsed = parse(
        "Haste\nWhenever this creature attacks, choose target Elemental creature card in your graveyard with toughness less than this creature's toughness. Return that card to the battlefield tapped and attacking. Sacrifice it at the beginning of the next end step.",
        "Thunderkin Awakener",
        &["Haste".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Elemental", "Shaman"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains("PtComparison") && json.contains("Toughness"),
        "{json}"
    );
    let fallback: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("TargetFallback"))
        .collect();
    assert!(fallback.is_empty(), "{fallback:#?}");
}

/// CR 106.4: the mana expiry inside a granted trigger discharges the "until
/// end of turn" expectation (Mark of Sakiko).
#[test]
fn granted_trigger_mana_expiry_is_not_a_swallowed_duration() {
    let parsed = parse(
        "Enchant creature\nEnchanted creature has \"Whenever this creature deals combat damage to a player, add that much {G}. Until end of turn, you don't lose this mana as steps and phases end.\"",
        "Mark of Sakiko",
        &[],
        &["Enchantment"],
        &["Aura"],
    );
    let json = serde_json::to_string(&parsed.statics).unwrap();
    assert!(
        json.contains("GrantTrigger") && json.contains("EndOfTurn"),
        "{json}"
    );
    let swallowed: Vec<_> = parsed
        .parse_warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("SwallowedClause"))
        .collect();
    assert!(swallowed.is_empty(), "{swallowed:#?}");
}

/// CR 608.2c + CR 611.2c: "Untap all creatures you control. Those creatures
/// get +1/+1 until end of turn" pumps the same population (Gideon, Martial
/// Paragon).
#[test]
fn those_creatures_after_a_filter_only_mass_untap_is_a_mass_pump() {
    let parsed = parse(
        "+2: Untap all creatures you control. Those creatures get +1/+1 until end of turn.\n0: Until end of turn, Gideon becomes a 5/5 Human Soldier creature with indestructible that's still a planeswalker. Prevent all damage that would be dealt to him this turn.\n−10: Creatures you control get +2/+2 until end of turn. Tap all creatures your opponents control.",
        "Gideon, Martial Paragon",
        &[],
        &["Planeswalker"],
        &["Gideon"],
    );
    let json = serde_json::to_string(&parsed.abilities[0]).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("PumpAll"), "{json}");
}

/// CR 701.13a: on the card named Exile, the leading verb is the keyword action,
/// not a self-reference.
#[test]
fn card_named_exile_keeps_its_exile_verb() {
    let parsed = parse(
        "Exile target nonwhite attacking creature. You gain life equal to its toughness.",
        "Exile",
        &[],
        &["Instant"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains(r#""destination":"Exile""#), "{json}");
}

/// CR 119.3: "loses 2 life plus 2 life for each Spirit sacrificed this way"
/// offsets the counted amount by the fixed one (Devouring Greed).
#[test]
fn life_amount_plus_a_counted_life_amount() {
    let parsed = parse(
        "As an additional cost to cast this spell, you may sacrifice any number of Spirits.\nTarget player loses 2 life plus 2 life for each Spirit sacrificed this way. You gain that much life.",
        "Devouring Greed",
        &[],
        &["Sorcery"],
        &["Arcane"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("LoseLife") && json.contains("Offset"),
        "{json}"
    );
}

/// CR 608.2c + CR 603.7c: "Whenever it deals combat damage to a player this
/// turn" after a targeted pump watches that target (Fire Giant's Fury).
#[test]
fn whenever_it_this_turn_after_a_target_watches_that_target() {
    let parsed = parse(
        "Target Giant you control gets +2/+2 and gains trample until end of turn. Whenever it deals combat damage to a player this turn, exile that many cards from the top of your library. Until the end of your next turn, you may play those cards.",
        "Fire Giant's Fury",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        !json.contains("Unknown") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(
        json.contains("DamageDone") && json.contains("ParentTarget"),
        "{json}"
    );
}

/// CR 603.4 + CR 601.2: "if you cast it from anywhere other than your hand"
/// requires a cast that did not come from the hand (Alex Wilder, Runaway).
#[test]
fn cast_from_anywhere_other_than_your_hand_is_cast_and_not_from_hand() {
    let parsed = parse(
        "Whenever Alex Wilder or another creature you control enters, if you cast it from anywhere other than your hand, it gets +2/+0 and gains haste until end of turn.\nEscape—{2}{R}, Exile three other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)",
        "Alex Wilder, Runaway",
        &["Escape".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Human", "Hero", "Villain"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""And""#) && json.contains("WasCast") && json.contains(r#""Not""#),
        "{json}"
    );
}

/// CR 614.1c + CR 701.9a: "As this enchantment enters, discard your hand" is an
/// as-enters instruction (Heightened Awareness).
#[test]
fn as_enters_discard_your_hand_is_a_replacement() {
    let parsed = parse(
        "As this enchantment enters, discard your hand.\nAt the beginning of your draw step, draw an additional card.",
        "Heightened Awareness",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&parsed.replacements).unwrap();
    assert!(
        json.contains("Discard") && json.contains("HandSize"),
        "{json}"
    );
    let all = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!all.contains("Unimplemented"), "{all}");
}

/// CR 701.20e: a library look whose where-X counts the hand stays a library
/// look, not a look at the hand (Descendant of Soramaro).
#[test]
fn look_at_top_x_where_x_counts_the_hand_is_a_library_look() {
    let parsed = parse(
        "{1}{U}: Look at the top X cards of your library, where X is the number of cards in your hand, then put them back in any order.",
        "Descendant of Soramaro",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        !json.contains("RevealHand") && !json.contains("Unimplemented"),
        "{json}"
    );
    assert!(json.contains("Dig") && json.contains("HandSize"), "{json}");
}

/// CR 118.12: a fronted "unless you pay {B}{B}{B}, <instructions>" gates the
/// instructions like the trailing form (Demonic Hordes).
#[test]
fn fronted_unless_you_pay_gates_the_following_instructions() {
    let parsed = parse(
        "{T}: Destroy target land.\nAt the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.",
        "Demonic Hordes",
        &[],
        &["Creature"],
        &["Demon"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("SetTapState") && json.contains("Sacrifice"),
        "{json}"
    );
    assert!(parsed.triggers[0].unless_pay.is_some(), "{json}");
}

/// CR 115.1 + CR 120.1: "target player dealt damage by this creature this
/// turn" narrows the player slot to the source's damage recipients (Wicked Akuba).
#[test]
fn target_player_dealt_damage_by_this_creature_this_turn() {
    let parsed = parse(
        "{B}: Target player dealt damage by this creature this turn loses 1 life.",
        "Wicked Akuba",
        &[],
        &["Creature"],
        &["Spirit"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        json.contains("PlayerMatching") && json.contains("OpponentDealtDamage"),
        "{json}"
    );
    assert!(json.contains("SelfRef"), "{json}");
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(!warnings.contains("SwallowedClause"), "{warnings}");
}

/// CR 102.4: "if your team controls another Warrior" is a presence condition
/// over your team's permanents (Aurora Champion).
#[test]
fn your_team_controls_another_is_a_presence_condition() {
    let parsed = parse(
        "Whenever this creature attacks, if your team controls another Warrior, tap target creature.",
        "Aurora Champion",
        &[],
        &["Creature"],
        &["Elf", "Warrior"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("YourTeam") && json.contains("Warrior"),
        "{json}"
    );
}

/// CR 509.1 + CR 506.1: "Activate only during combat after blockers are
/// declared" gates activation to the declare blockers step onward (Trap Runner).
#[test]
fn activate_only_during_combat_after_blockers_are_declared() {
    let parsed = parse(
        "{T}: Target unblocked attacking creature becomes blocked. Activate only during combat after blockers are declared. (This ability works on creatures that can't be blocked.)",
        "Trap Runner",
        &[],
        &["Creature"],
        &["Human", "Soldier"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains("CurrentPhaseIs")
            && json.contains("DeclareBlockers")
            && json.contains("EndCombat"),
        "{json}"
    );
}

/// CR 702.23a: "If it doesn't have rampage" names the keyword without its
/// number and gates the grant (Rapid Fire).
#[test]
fn doesnt_have_rampage_without_its_number_is_a_keyword_kind_check() {
    let parsed = parse(
        "Cast this spell only before blockers are declared.\nTarget creature gains first strike until end of turn. If it doesn't have rampage, that creature gains rampage 2 until end of turn. (Whenever the creature becomes blocked, it gets +2/+2 until end of turn for each creature blocking it beyond the first.)",
        "Rapid Fire",
        &[],
        &["Instant"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        json.contains("WithoutKeywordKind") && json.contains("Rampage"),
        "{json}"
    );
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(!warnings.contains("SwallowedClause"), "{warnings}");
}

/// CR 608.2c: "you draw a card and that opponent discards a card" splits at
/// the "that opponent" subject (Fungal Shambler).
#[test]
fn and_that_opponent_starts_a_new_instruction() {
    let parsed = parse(
        "Trample\nWhenever this creature deals damage to an opponent, you draw a card and that opponent discards a card.",
        "Fungal Shambler",
        &["Trample".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Fungus", "Beast"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""type":"Draw""#) && json.contains(r#""type":"Discard""#),
        "{json}"
    );
}

/// CR 205.4a: "If the exiled card is a snow land" tests both the supertype and
/// the card type of the object exiled to pay the cost (Storm Elemental).
#[test]
fn exiled_card_is_a_snow_land_checks_supertype_and_type() {
    let parsed = parse(
        "Flying\n{U}, Exile the top card of your library: Tap target creature with flying.\n{U}, Exile the top card of your library: If the exiled card is a snow land, this creature gets +1/+1 until end of turn.",
        "Storm Elemental",
        &["Flying".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Creature"],
        &["Elemental"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(
        json.contains("CostPaidObjectMatchesFilter")
            && json.contains("Snow")
            && json.contains("Land"),
        "{json}"
    );
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(!warnings.contains("SwallowedClause"), "{warnings}");
}

/// CR 603.8 + CR 105.4: "When you control no permanents of the chosen color"
/// is a state trigger whose filter reads the chosen color (Lurebound Scarecrow).
#[test]
fn control_no_permanents_of_the_chosen_color_is_a_state_trigger() {
    let parsed = parse(
        "As this creature enters, choose a color.\nWhen you control no permanents of the chosen color, sacrifice this creature.",
        "Lurebound Scarecrow",
        &[],
        &["Artifact", "Creature"],
        &["Scarecrow"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(
        json.contains("StateCondition")
            && json.contains("ControlsNone")
            && json.contains("IsChosenColor"),
        "{json}"
    );
}

/// CR 613.1e: "This creature is the chosen color" is a self-affecting Layer-5
/// static (Alloy Golem).
#[test]
fn self_is_the_chosen_color_is_a_static() {
    let parsed = parse(
        "As this creature enters, choose a color.\nThis creature is the chosen color. (It's still an artifact.)",
        "Alloy Golem",
        &[],
        &["Artifact", "Creature"],
        &["Golem"],
    );
    let json = serde_json::to_string(&parsed.statics).unwrap();
    assert!(
        json.contains("AddChosenColor") && json.contains("SelfRef"),
        "{json}"
    );
    let abilities = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!abilities.contains("Unimplemented"), "{abilities}");
}

#[test]
fn you_return_a_nonland_card_to_your_hand_this_way_gates_the_damage() {
    let text = "Return target card from your graveyard to your hand. If you return a nonland card to your hand this way, Vengeful Rebirth deals damage equal to that card's mana value to any target.\nExile Vengeful Rebirth.";
    let parsed = parse(text, "Vengeful Rebirth", &[], &["Sorcery"], &[]);
    let debug = format!("{:?}", parsed.abilities);
    assert!(debug.contains("ZoneChangedThisWay"), "{debug}");
    assert!(debug.contains("\"destination\":\"Hand\""), "{debug}");
}

/// CR 701.9a + CR 400.7: "a card in a graveyard that was discarded or put there
/// from a library this turn" is the union of the two histories, and "this turn"
/// stays with the history instead of becoming a duration (Ghost of Ramirez
/// DePietro).
#[test]
fn graveyard_card_discarded_or_put_there_from_a_library_this_turn() {
    use crate::types::keywords::{Keyword, PartnerType};
    let parsed = parse(
        "Ghost of Ramirez DePietro can't be blocked by creatures with toughness 3 or greater.\nWhenever Ghost of Ramirez DePietro deals combat damage to a player, choose up to one target card in a graveyard that was discarded or put there from a library this turn. Put that card into its owner's hand.\nPartner (You can have two commanders if both have partner.)",
        "Ghost of Ramirez DePietro",
        &[Keyword::Partner(PartnerType::Generic)],
        &["Creature"],
        &["Spirit", "Pirate"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("\"AnyOf\""), "{json}");
    assert!(
        json.contains("{\"type\":\"CardActionThisTurn\",\"action\":\"Discarded\"}"),
        "{json}"
    );
    assert!(
        json.contains("\"type\":\"ZoneChangedThisTurn\",\"from\":\"Library\",\"to\":\"Graveyard\""),
        "{json}"
    );
    assert!(!json.contains("\"UntilEndOfTurn\""), "{json}");
}

/// CR 115.1 + CR 601.2c + CR 208.1: "any number of target creatures with equal
/// toughness" is a relation among the chosen targets — a target-set constraint
/// — not a restriction on any single creature (V.A.T.S.).
#[test]
fn targets_with_equal_toughness_share_the_quality() {
    use crate::types::ability::{SharedQuality, SharedQualityRelation};
    use crate::types::game_state_kinds::TargetSelectionConstraint;
    use crate::types::keywords::Keyword;
    let parsed = parse(
        "Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nChoose any number of target creatures with equal toughness. Destroy the chosen creatures.",
        "V.A.T.S.",
        &[Keyword::SplitSecond],
        &["Instant"],
        &[],
    );
    let spell = &parsed.abilities[0];
    assert_eq!(
        spell.target_constraints,
        vec![TargetSelectionConstraint::SharesQualities {
            qualities: vec![SharedQuality::Toughness],
            relation: SharedQualityRelation::Shares,
        }]
    );
    assert!(spell.multi_target.is_some(), "{spell:?}");
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("\"Destroy\""), "{json}");
}

/// CR 109.1 + CR 205.4a: "target card in a graveyard other than a basic land
/// card" removes basic land cards from the target population; the negation of
/// the supertype-and-type conjunction is a whole-filter `Not` (Surgical
/// Extraction, Extirpate, Kotose).
#[test]
fn target_card_other_than_a_basic_land_card_excludes_the_type_phrase() {
    let parsed = parse(
        "({B/P} can be paid with either {B} or 2 life.)\nChoose target card in a graveyard other than a basic land card. Search its owner's graveyard, hand, and library for any number of cards with the same name as that card and exile them. Then that player shuffles.",
        "Surgical Extraction",
        &[],
        &["Instant"],
        &[],
    );
    let Effect::TargetOnly { target } = &*parsed.abilities[0].effect else {
        panic!("expected TargetOnly, got {:?}", parsed.abilities[0].effect);
    };
    let TargetFilter::And { filters } = target else {
        panic!("expected And[card in graveyard, Not(basic land)], got {target:?}");
    };
    let debug = format!("{filters:?}");
    assert!(debug.contains("Not"), "{debug}");
    assert!(debug.contains("Basic"), "{debug}");
    assert!(debug.contains("Graveyard"), "{debug}");
    assert!(
        parsed.parse_warnings.is_empty(),
        "{:?}",
        parsed.parse_warnings
    );
}

/// CR 310.9 + CR 310.9e: "If an opponent protects it" reads the target battle's
/// protector; the "Otherwise" branch is its complement (Portent Tracker).
#[test]
fn an_opponent_protects_it_reads_the_battle_protector() {
    let parsed = parse(
        "{T}: Untap target land.\n{T}: Choose target battle. If an opponent protects it, remove a defense counter from it. Otherwise, put a defense counter on it. Activate only as a sorcery.",
        "Portent Tracker",
        &[],
        &["Creature"],
        &["Satyr", "Scout"],
    );
    let json = serde_json::to_string(&parsed.abilities[1]).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("\"ProtectorMatches\""), "{json}");
    assert!(json.contains("\"RemoveCounter\""), "{json}");
    assert!(json.contains("\"PutCounter\""), "{json}");
    assert!(!json.contains("\"SelfRef\""), "{json}");
}

/// CR 105.2 + CR 205.2a + CR 702.5a: an Enchant leg may list colors in
/// disjunction ("red or green creature" — Encase in Ice) or stack card types in
/// conjunction ("artifact creature" — Domineer).
#[test]
fn enchant_leg_reads_a_color_disjunction_and_a_type_conjunction() {
    use crate::types::ability::{FilterProp, TargetFilter, TypeFilter};
    use crate::types::mana::ManaColor;
    let parsed = parse(
        "Enchant red or green creature\nEnchanted creature doesn't untap during its controller's untap step.",
        "Controlled Instincts",
        &["Enchant".parse::<crate::types::keywords::Keyword>().unwrap()],
        &["Enchantment"],
        &["Aura"],
    );
    let enchant = parsed
        .extracted_keywords
        .iter()
        .find_map(|k| match k {
            crate::types::keywords::Keyword::Enchant(f) => Some(f.clone()),
            _ => None,
        })
        .expect("enchant keyword");
    let TargetFilter::Typed(typed) = enchant else {
        panic!("{enchant:?}");
    };
    assert_eq!(typed.type_filters, vec![TypeFilter::Creature]);
    assert_eq!(
        typed.properties,
        vec![FilterProp::AnyOf {
            props: vec![
                FilterProp::HasColor {
                    color: ManaColor::Red
                },
                FilterProp::HasColor {
                    color: ManaColor::Green
                },
            ]
        }]
    );

    let parsed = parse(
        "Enchant artifact creature\nYou control enchanted artifact creature.",
        "Domineer",
        &["Enchant"
            .parse::<crate::types::keywords::Keyword>()
            .unwrap()],
        &["Enchantment"],
        &["Aura"],
    );
    let enchant = parsed
        .extracted_keywords
        .iter()
        .find_map(|k| match k {
            crate::types::keywords::Keyword::Enchant(f) => Some(f.clone()),
            _ => None,
        })
        .expect("enchant keyword");
    let TargetFilter::Typed(typed) = enchant else {
        panic!("{enchant:?}");
    };
    assert_eq!(
        typed.type_filters,
        vec![TypeFilter::Artifact, TypeFilter::Creature]
    );
}

/// CR 603.7a + CR 400.7: Grinning Totem — the "if you haven't played it" gate
/// is redundant with a sweep of the exiled card (a played card is a new
/// object), so the delayed upkeep body moves the tracked exiled card from exile
/// to its owner's graveyard instead of an unbound graveyard move.
#[test]
fn unplayed_exiled_card_gate_reads_as_a_bound_exile_sweep() {
    let parsed = parse(
        "{2}, {T}, Sacrifice this artifact: Search target opponent's library for a card and exile it. Then that player shuffles. Until the beginning of your next upkeep, you may play that card. At the beginning of your next upkeep, if you haven't played it, put it into its owner's graveyard.",
        "Grinning Totem",
        &[],
        &["Artifact"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains(r#""type":"ChangeZoneAll","origin":"Exile","destination":"Graveyard","target":{"type":"TrackedSet""#), "{json}");
}

/// CR 611.2a + CR 603.7a + CR 400.7: the play-window sweep gate names the
/// player the permission went to — "the player hasn't played the card" in a
/// per-player trigger (Elkin Lair, whose grant binds to the exiled card's
/// owner) and the plural "any of those cards you didn't play" (Three Wishes).
/// Both read as a bound sweep of the exiled set.
#[test]
fn unplayed_exile_sweep_gate_reads_for_any_grantee_and_the_plural() {
    let elkin = parse(
        "At the beginning of each player's upkeep, that player exiles a card at random from their hand. The player may play that card this turn. At the beginning of the next end step, if the player hasn't played the card, they put it into their graveyard.",
        "Elkin Lair",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&elkin.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""grantee":{"type":"ObjectOwner"}"#),
        "{json}"
    );
    assert!(json.contains(r#""type":"ChangeZoneAll","origin":"Exile","destination":"Graveyard","target":{"type":"TrackedSet""#), "{json}");

    let wishes = parse(
        "Exile the top three cards of your library face down. You may look at those cards for as long as they remain exiled. Until your next turn, you may play those cards. At the beginning of your next upkeep, put any of those cards you didn't play into your graveyard.",
        "Three Wishes",
        &[],
        &["Instant"],
        &[],
    );
    let json = serde_json::to_string(&wishes.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains(r#""type":"ChangeZoneAll","origin":"Exile","destination":"Graveyard","target":{"type":"TrackedSet""#), "{json}");
}

/// CR 201.2a: "an instant or sorcery spell with the chosen name" restricts
/// both types by the name (Double Stroke, Iterative Analysis); before, the
/// suffix bound only the sorcery leg and any instant set the trigger off.
#[test]
fn chosen_name_suffix_distributes_over_a_type_union() {
    for (name, text) in [
        (
            "Iterative Analysis",
            "Hidden agenda (Start the game with this conspiracy face down in the command zone and secretly choose a card name. You may turn this conspiracy face up any time and reveal that name.)\nWhenever you cast an instant or sorcery spell with the chosen name, you may draw a card.",
        ),
        (
            "Double Stroke",
            "Hidden agenda (Start the game with this conspiracy face down in the command zone and secretly choose a card name. You may turn this conspiracy face up any time and reveal that name.)\nWhenever you cast an instant or sorcery spell with the chosen name, you may copy it. You may choose new targets for the copy.",
        ),
    ] {
        let parsed = parse(text, name, &[], &["Conspiracy"], &[]);
        let Some(TargetFilter::Or { filters }) = parsed.triggers[0].valid_card.clone() else {
            panic!("{name}: {:?}", parsed.triggers[0].valid_card);
        };
        assert_eq!(filters.len(), 2, "{name}");
        for leg in &filters {
            assert!(
                matches!(leg, TargetFilter::And { filters } if filters.contains(&TargetFilter::HasChosenName)),
                "{name}: {leg:?}"
            );
        }
    }
}

/// CR 201.2a + CR 701.23a: Lobotomy — "the chosen card" names the card the
/// reveal choice published, so the multi-zone same-name exile is read.
#[test]
fn same_name_as_the_chosen_card_reads_the_multi_zone_exile() {
    let parsed = parse(
        "Target player reveals their hand, then you choose a card other than a basic land card from it. Search that player's graveyard, hand, and library for all cards with the same name as the chosen card and exile them. Then that player shuffles.",
        "Lobotomy",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("SameNameAsParentTarget"), "{json}");
}

/// CR 603.7c + CR 603.10d: Coffin Queen — "When ~ becomes untapped or you lose
/// control of ~" is a self-disjunctive delayed trigger whose second leg is the
/// source's control change from its controller's side.
#[test]
fn self_disjunctive_delayed_trigger_reads_losing_control_of_the_source() {
    let parsed = parse(
        "You may choose not to untap this creature during your untap step.\n{2}{B}, {T}: Put target creature card from a graveyard onto the battlefield under your control. When this creature becomes untapped or you lose control of this creature, exile that creature.",
        "Coffin Queen",
        &[],
        &["Creature"],
        &["Zombie", "Wizard"],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("Untaps"), "{json}");
    assert!(json.contains("ChangesController"), "{json}");
}

/// CR 120.1 + CR 603.4: Vessel of the All-Consuming — "if it has dealt 10 or
/// more damage to that player this turn" sums the source's damage to the
/// trigger's damaged player (`ScopedPlayer`).
#[test]
fn source_dealt_n_or_more_damage_to_that_player_this_turn_condition() {
    let parsed = parse(
        "Trample\nWhenever this creature deals damage, put a +1/+1 counter on it.\nWhenever this creature deals damage to a player, if it has dealt 10 or more damage to that player this turn, they lose the game.",
        "Vessel of the All-Consuming",
        &[crate::types::keywords::Keyword::Trample],
        &["Enchantment", "Creature"],
        &["Ogre", "Shaman"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(json.contains("DamageDealtThisTurn"), "{json}");
    assert!(json.contains("ScopedPlayer"), "{json}");
    assert!(json.contains("LoseTheGame"), "{json}");
}

/// CR 608.2k + CR 202.3: Infernal Kirin — "discards all cards with that
/// spell's mana value" in a cast trigger reads the cast spell's mana value
/// (`ObjectManaValue { EventSource }`), not a revealed card's.
#[test]
fn discard_all_cards_with_that_spells_mana_value_reads_the_event_spell() {
    let parsed = parse(
        "Flying\nWhenever you cast a Spirit or Arcane spell, target player reveals their hand and discards all cards with that spell's mana value.",
        "Infernal Kirin",
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Kirin", "Spirit"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""type":"ObjectManaValue","scope":{"type":"EventSource"}"#),
        "{json}"
    );
    assert!(json.contains(r#""type":"Discard""#), "{json}");
}

/// CR 509.1a + CR 609.4: "Tapped creatures you control can block as though
/// they were untapped." (Masako the Humorless) is a block permission static.
#[test]
fn tapped_creatures_can_block_as_though_untapped() {
    let face = parse(
        "Flash\nTapped creatures you control can block as though they were untapped.",
        "Masako the Humorless",
        &[crate::types::keywords::Keyword::Flash],
        &["Creature"],
        &["Human", "Advisor"],
    );
    let json = serde_json::to_string(&face.statics).unwrap();
    assert!(json.contains("CanBlockWhileTapped"), "{json}");
    assert!(json.contains("Tapped"), "{json}");
    assert!(!format!("{face:?}").contains("Unimplemented"));
}

/// CR 508.1d + CR 603.4: "if that creature had to attack this combat"
/// (Firkraag, Cunning Instigator) is an intervening-if on the creature that dealt
/// the combat damage.
#[test]
fn had_to_attack_this_combat_is_an_intervening_if_on_the_damage_source() {
    let face = parse(
        "Flying, haste\nWhenever one or more Dragons you control attack an opponent, goad target creature that player controls.\nWhenever a creature deals combat damage to one of your opponents, if that creature had to attack this combat, you put a +1/+1 counter on Firkraag and you draw a card.",
        "Firkraag, Cunning Instigator",
        &[
            crate::types::keywords::Keyword::Flying,
            crate::types::keywords::Keyword::Haste,
        ],
        &["Creature"],
        &["Dragon"],
    );
    let json = serde_json::to_string(&face.triggers).unwrap();
    assert!(json.contains("HadToAttackThisCombat"), "{json}");
    assert!(!format!("{face:?}").contains("Unimplemented"), "{face:#?}");
}

/// CR 601.2c + CR 115.1d + CR 702.33d: "Choose any target, then choose another
/// target for each time this spell was kicked" (Comet Storm, Strength of the
/// Tajuru) is ONE target declaration whose exact count is one plus the kick
/// count, and "each of them" names every chosen target.
#[test]
fn choose_another_target_for_each_kick_is_one_counted_declaration() {
    use crate::types::ability::{QuantityExpr, QuantityRef};
    for (name, text, typed) in [
        (
            "Comet Storm",
            "Multikicker {1} (You may pay an additional {1} any number of times as you cast this spell.)\nChoose any target, then choose another target for each time this spell was kicked. Comet Storm deals X damage to each of them.",
            false,
        ),
        (
            "Strength of the Tajuru",
            "Multikicker {1} (You may pay an additional {1} any number of times as you cast this spell.)\nChoose target creature, then choose another target creature for each time this spell was kicked. Put X +1/+1 counters on each of them.",
            true,
        ),
    ] {
        let parsed = crate::parser::oracle::parse_oracle_text(
            text,
            name,
            &["Multikicker".to_string()],
            &["Instant".to_string()],
            &[],
        );
        assert!(parsed.parse_warnings.is_empty(), "{name}: {:?}", parsed.parse_warnings);
        let head = &parsed.abilities[0];
        // "Deals X damage to each of them" folds into the declaration as one
        // damage instruction over every declared target (players included).
        let target = match head.effect.as_ref() {
            Effect::TargetOnly { target } | Effect::DealDamage { target, .. } => target,
            _ => panic!("{name}: the head must stay the declaration: {head:#?}"),
        };
        assert_eq!(
            matches!(head.effect.as_ref(), Effect::DealDamage { .. }),
            !typed,
            "{name}: {head:#?}"
        );
        if !typed {
            assert!(head.sub_ability.is_none(), "{name}: {head:#?}");
        }
        assert_eq!(matches!(target, TargetFilter::Typed(_)), typed, "{name}: {target:?}");
        let spec = head.multi_target.as_ref().expect("counted target declaration");
        let one_plus_kicks = QuantityExpr::Sum {
            exprs: vec![
                QuantityExpr::Fixed { value: 1 },
                QuantityExpr::Ref {
                    qty: QuantityRef::KickerCount,
                },
            ],
        };
        assert_eq!(spec.min, one_plus_kicks, "{name}");
        assert_eq!(spec.max.as_ref(), Some(&one_plus_kicks), "{name}");
        if typed {
            let tail = head.sub_ability.as_deref().expect("the effect on each of them");
            assert!(
                !matches!(tail.effect.as_ref(), Effect::TargetOnly { .. }),
                "{name}: the second choose must fold into the first: {tail:#?}"
            );
        }
        assert!(!format!("{parsed:?}").contains("Unimplemented"), "{name}");
    }
}

/// CR 509.1g + CR 608.2i: a block partner described by kind ("a legendary
/// creature", "a Zombie", "equipped creature") or not named at all ("that
/// blocked or was blocked this turn", "if it was blocked this turn") is one
/// `FilterProp::BlockedWithPartner`, with the direction read relative to the
/// partner and the window the clause names.
#[test]
fn block_partner_by_kind_is_one_block_history_property() {
    use crate::types::ability::{BlockPairDirection, CombatHistoryScope, FilterProp};
    fn props(parsed: &crate::parser::oracle::ParsedAbilities) -> Vec<FilterProp> {
        let text = serde_json::to_value(parsed).expect("serializable");
        let mut found = Vec::new();
        fn walk(value: &serde_json::Value, found: &mut Vec<FilterProp>) {
            match value {
                serde_json::Value::Object(map) => {
                    if map.get("type").and_then(|t| t.as_str()) == Some("BlockedWithPartner") {
                        found.push(serde_json::from_value(value.clone()).expect("a FilterProp"));
                    }
                    map.values().for_each(|v| walk(v, found));
                }
                serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, found)),
                _ => {}
            }
        }
        walk(&text, &mut found);
        found
    }
    for (name, text, types, subtypes, keywords, direction, scope, any_partner) in [
        (
            "You Cannot Pass!",
            "Destroy target creature that blocked or was blocked by a legendary creature this turn.",
            "Instant",
            "",
            "",
            BlockPairDirection::Either,
            CombatHistoryScope::ThisTurn,
            false,
        ),
        (
            "Time to Reflect",
            "Exile target creature that blocked or was blocked by a Zombie this turn.",
            "Instant",
            "",
            "",
            BlockPairDirection::Either,
            CombatHistoryScope::ThisTurn,
            false,
        ),
        (
            "Heat Stroke",
            "At end of combat, destroy each creature that blocked or was blocked this turn.",
            "Enchantment",
            "",
            "",
            BlockPairDirection::Either,
            CombatHistoryScope::ThisTurn,
            true,
        ),
        (
            "Fyndhorn Druid",
            "When this creature dies, if it was blocked this turn, you gain 4 life.",
            "Creature",
            "Elf",
            "",
            BlockPairDirection::SubjectIsBlocker,
            CombatHistoryScope::ThisTurn,
            true,
        ),
        (
            "Sea Troll",
            "{U}: Regenerate this creature. Activate only if this creature blocked or was blocked by a blue creature this turn.",
            "Creature",
            "Troll",
            "Regenerate",
            BlockPairDirection::Either,
            CombatHistoryScope::ThisTurn,
            false,
        ),
        (
            "Plasma Caster",
            "Equipped creature gets +1/+1.\nWhenever equipped creature attacks, you get {E}{E} (two energy counters).\nPay {E}{E}: Choose target creature that's blocking equipped creature. Flip a coin. If you win the flip, exile the chosen creature. Otherwise, this Equipment deals 1 damage to it.\nEquip {2}",
            "Artifact",
            "Equipment",
            "Equip",
            BlockPairDirection::CandidateIsBlocker,
            CombatHistoryScope::Now,
            false,
        ),
    ] {
        let keywords: Vec<String> = keywords
            .split_terminator(',')
            .map(str::to_string)
            .collect();
        let subtypes: Vec<String> = subtypes
            .split_terminator(',')
            .map(str::to_string)
            .collect();
        let parsed = crate::parser::oracle::parse_oracle_text(
            text,
            name,
            &keywords,
            &[types.to_string()],
            &subtypes,
        );
        assert!(parsed.parse_warnings.is_empty(), "{name}: {:?}", parsed.parse_warnings);
        assert!(
            !format!("{parsed:?}").contains("Unimplemented"),
            "{name}: {parsed:#?}"
        );
        let found = props(&parsed);
        assert_eq!(found.len(), 1, "{name}: {found:?}");
        let FilterProp::BlockedWithPartner {
            direction: d,
            scope: s,
            partner,
        } = &found[0]
        else {
            unreachable!()
        };
        assert_eq!((*d, *s), (direction, scope), "{name}");
        assert_eq!(
            matches!(partner.as_ref(), TargetFilter::Any),
            any_partner,
            "{name}: {partner:?}"
        );
    }
}

/// CR 120.2a / CR 120.2b: "if it was dealt noncombat damage this turn" reads the
/// damage class as part of the same look-back property the bare "was dealt
/// damage this turn" builds, and the following "Otherwise" sentence is its
/// opposite branch (Grisly Sigil).
#[test]
fn was_dealt_damage_of_a_kind_is_one_parameterized_property() {
    use crate::types::ability::{DamageKindFilter, FilterProp};
    let name = "Grisly Sigil";
    let text = "Casualty 1 (As you cast this spell, you may sacrifice a creature with power 1 or greater. When you do, copy this spell and you may choose a new target for the copy.)\nChoose target creature or planeswalker. If it was dealt noncombat damage this turn, Grisly Sigil deals 3 damage to it and you gain 3 life. Otherwise, Grisly Sigil deals 1 damage to it and you gain 1 life.";
    let parsed = crate::parser::oracle::parse_oracle_text(
        text,
        name,
        &["Casualty".to_string()],
        &["Sorcery".to_string()],
        &[],
    );
    assert!(
        parsed.parse_warnings.is_empty(),
        "{name}: {:?}",
        parsed.parse_warnings
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
    // The parsed abilities print as JSON: the property carries its damage kind.
    let compact: String = debug.chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(
        compact
            .matches(r#""type":"WasDealtDamageThisTurn","kind":"NoncombatOnly""#)
            .count(),
        1,
        "{name}: {parsed:#?}"
    );
    // A bare record without the kind still deserializes to "any damage".
    let bare: FilterProp =
        serde_json::from_str(r#"{"type":"WasDealtDamageThisTurn"}"#).expect("bare record");
    assert_eq!(
        bare,
        FilterProp::WasDealtDamageThisTurn {
            kind: DamageKindFilter::Any,
        }
    );
}

/// CR 201.2a + CR 608.2c: "If it has the same name as a card in your graveyard"
/// after a reveal gates on the revealed card through the shared same-name
/// frame, and "Otherwise" is its else branch (Candles of Leng).
#[test]
fn revealed_card_sharing_a_name_is_a_revealed_card_condition() {
    use crate::types::ability::{AbilityCondition, FilterProp, SharedQuality};
    let name = "Candles of Leng";
    let text = "{4}, {T}: Reveal the top card of your library. If it has the same name as a card in your graveyard, put it into your graveyard. Otherwise, draw a card.";
    let parsed =
        crate::parser::oracle::parse_oracle_text(text, name, &[], &["Artifact".to_string()], &[]);
    assert!(
        parsed.parse_warnings.is_empty(),
        "{name}: {:?}",
        parsed.parse_warnings
    );
    assert!(
        !format!("{parsed:?}").contains("Unimplemented"),
        "{name}: {parsed:#?}"
    );
    let gate = parsed.abilities[0]
        .sub_ability
        .as_deref()
        .expect("the conditional move");
    let Some(AbilityCondition::RevealedHasCardType {
        card_types,
        subtype_filter: Some(filter),
        ..
    }) = &gate.condition
    else {
        panic!("{name}: {gate:#?}");
    };
    assert!(card_types.is_empty(), "{name}");
    let TargetFilter::Typed(typed) = filter.as_ref() else {
        panic!("{name}: {filter:?}");
    };
    assert!(
        matches!(
            typed.properties.as_slice(),
            [FilterProp::SharesQuality {
                quality: SharedQuality::Name,
                reference: Some(_),
                ..
            }]
        ),
        "{name}: {typed:?}"
    );
    assert!(
        gate.else_ability.is_some(),
        "{name}: Otherwise is the else branch"
    );
}

/// CR 201.2 + CR 608.2c: the trailing "if another permanent with the same name
/// is on the battlefield" gates the destroy on its target through the shared
/// same-name reference, keeping "another" (Winnow).
#[test]
fn another_permanent_with_the_same_name_gates_the_target() {
    use crate::types::ability::{AbilityCondition, FilterProp, SharedQuality};
    let name = "Winnow";
    let text = "Destroy target nonland permanent if another permanent with the same name is on the battlefield.\nDraw a card.";
    let parsed =
        crate::parser::oracle::parse_oracle_text(text, name, &[], &["Instant".to_string()], &[]);
    assert!(
        parsed.parse_warnings.is_empty(),
        "{name}: {:?}",
        parsed.parse_warnings
    );
    assert!(
        !format!("{parsed:?}").contains("Unimplemented"),
        "{name}: {parsed:#?}"
    );
    let destroy = &parsed.abilities[0];
    let Some(AbilityCondition::TargetMatchesFilter {
        filter: TargetFilter::Typed(typed),
        ..
    }) = &destroy.condition
    else {
        panic!("{name}: {destroy:#?}");
    };
    let [FilterProp::SharesQuality {
        quality: SharedQuality::Name,
        reference: Some(reference),
        ..
    }] = typed.properties.as_slice()
    else {
        panic!("{name}: {typed:?}");
    };
    assert!(
        format!("{reference:?}").contains("Another"),
        "{name}: {reference:?}"
    );
    let draw = destroy.sub_ability.as_deref().expect("Draw a card");
    assert!(
        draw.condition.is_none(),
        "{name}: the draw is unconditional"
    );
}

/// CR 122.1: "This ability can't cause the total number of +1/+0 counters on ~
/// to be greater than N" caps the preceding "put up to X" on the source at N
/// minus the counters of that kind already there (Clockwork Beast, Avian, Swarm,
/// Steed).
#[test]
fn self_counter_ceiling_caps_the_up_to_placement() {
    use crate::types::ability::{QuantityExpr, QuantityRef};
    for (name, keywords, text, cap) in [
        (
            "Clockwork Beast",
            vec![],
            "This creature enters with seven +1/+0 counters on it.\nAt end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than seven. Activate only during your upkeep.",
            7,
        ),
        (
            "Clockwork Swarm",
            vec![],
            "This creature enters with four +1/+0 counters on it.\nThis creature can't be blocked by Walls.\nAt end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than four. Activate only during your upkeep.",
            4,
        ),
        (
            "Clockwork Avian",
            vec!["Flying".to_string()],
            "Flying\nThis creature enters with four +1/+0 counters on it.\nAt end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than four. Activate only during your upkeep.",
            4,
        ),
        (
            "Clockwork Steed",
            vec![],
            "This creature enters with four +1/+0 counters on it.\nThis creature can't be blocked by artifact creatures.\nAt end of combat, if this creature attacked or blocked this combat, remove a +1/+0 counter from it.\n{X}, {T}: Put up to X +1/+0 counters on this creature. This ability can't cause the total number of +1/+0 counters on this creature to be greater than four. Activate only during your upkeep.",
            4,
        ),
    ] {
        let parsed = crate::parser::oracle::parse_oracle_text(
            text,
            name,
            &keywords,
            &["Artifact".to_string(), "Creature".to_string()],
            &[],
        );
        assert!(parsed.parse_warnings.is_empty(), "{name}: {:?}", parsed.parse_warnings);
        assert!(
            !format!("{parsed:?}").contains("Unimplemented"),
            "{name}: {parsed:#?}"
        );
        let activated = parsed
            .abilities
            .iter()
            .find(|a| matches!(*a.effect, Effect::PutCounter { .. }))
            .expect("the placement");
        let Effect::PutCounter {
            count: QuantityExpr::UpTo { max },
            ..
        } = activated.effect.as_ref()
        else {
            panic!("{name}: {activated:#?}");
        };
        let QuantityExpr::Min { exprs } = max.as_ref() else {
            panic!("{name}: {max:?}");
        };
        assert!(
            matches!(&exprs[0], QuantityExpr::Ref { qty: QuantityRef::Variable { .. } }),
            "{name}: {exprs:?}"
        );
        assert!(
            format!("{:?}", exprs[1]).contains(&format!("Fixed {{ value: {cap} }}")),
            "{name}: {exprs:?}"
        );
        assert!(activated.sub_ability.is_none(), "{name}: the cap is not its own instruction");
    }
}

/// CR 107.1: in "twice the number of age counters on ~ minus 2" the factor binds
/// the count alone — X is 2n − 2, the mana last paid for the cumulative upkeep
/// (Heart of Bogardan ruling) — never 2(n − 2).
#[test]
fn multiplier_binds_tighter_than_a_trailing_minus() {
    use crate::types::ability::QuantityExpr;
    let name = "Heart of Bogardan";
    let text = "Cumulative upkeep {2} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhen a player doesn't pay this enchantment's cumulative upkeep, this enchantment deals X damage to target player or planeswalker and each creature that player or that planeswalker's controller controls, where X is twice the number of age counters on this enchantment minus 2.";
    let parsed = crate::parser::oracle::parse_oracle_text(
        text,
        name,
        &["Cumulative upkeep".to_string()],
        &["Enchantment".to_string()],
        &[],
    );
    assert!(
        parsed.parse_warnings.is_empty(),
        "{name}: {:?}",
        parsed.parse_warnings
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let damage = execute.sub_ability.as_deref().expect("the damage");
    let Effect::DamageAll { amount, .. } = damage.effect.as_ref() else {
        panic!("{name}: {damage:#?}");
    };
    let QuantityExpr::Offset { inner, offset: -2 } = amount else {
        panic!("{name}: {amount:?}");
    };
    assert!(
        matches!(inner.as_ref(), QuantityExpr::Multiply { factor: 2, .. }),
        "{name}: {amount:?}"
    );
}

/// CR 105.1 + CR 105.4: "choose black or red" is a color choice limited to the
/// listed colors, so "the chosen color" reads it; "you or a white creature you
/// control" keeps both damage recipients.
#[test]
fn color_list_choice_and_you_or_controlled_creature_recipient() {
    use crate::types::ability::{ChoiceType, ControllerRef};
    use crate::types::mana::ManaColor;
    let name = "Mangara's Equity";
    let text = "As this enchantment enters, choose black or red.\nAt the beginning of your upkeep, sacrifice this enchantment unless you pay {1}{W}.\nWhenever a creature of the chosen color deals damage to you or a white creature you control, this enchantment deals that much damage to that creature.";
    let parsed = parse(text, name, &[], &["Enchantment"], &[]);
    let choose = parsed.replacements[0].execute.as_deref().expect("choice");
    let Effect::Choose { choice_type, .. } = choose.effect.as_ref() else {
        panic!("{name}: {choose:#?}");
    };
    let ChoiceType::Color { excluded } = choice_type else {
        panic!("{name}: {choice_type:?}");
    };
    assert_eq!(
        excluded,
        &vec![ManaColor::White, ManaColor::Blue, ManaColor::Green],
        "{name}"
    );
    let trigger = parsed
        .triggers
        .iter()
        .find(|t| t.valid_source.is_some())
        .expect("damage trigger");
    let Some(TargetFilter::Or { filters }) = &trigger.valid_target else {
        panic!("{name}: {:?}", trigger.valid_target);
    };
    assert_eq!(filters[0], TargetFilter::Controller, "{name}");
    let TargetFilter::Typed(creature) = &filters[1] else {
        panic!("{name}: {filters:?}");
    };
    assert_eq!(creature.controller, Some(ControllerRef::You), "{name}");
}

/// CR 601.2 + CR 608.2c: after "an opponent casts", "that opponent" is the
/// spell's caster.
#[test]
fn that_opponent_after_an_opponent_casts_is_the_caster() {
    let name = "Swindler's Scheme";
    let text = "Whenever an opponent casts a spell from their hand, you may reveal the top card of your library. If it shares a card type with that spell, counter that spell and that opponent may cast the revealed card without paying its mana cost.";
    let parsed = parse(text, name, &[], &["Enchantment"], &[]);
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("DefendingPlayer"), "{name}: {parsed:#?}");
    assert!(debug.contains("TriggeringPlayer"), "{name}: {parsed:#?}");
    // CR 701.20a + CR 608.2c: "the revealed card" is the card the reveal
    // published, not the countered spell.
    // `LastRevealed` is both the type-sharing subject and the cast target.
    assert!(
        debug.matches("LastRevealed").count() >= 2,
        "{name}: {parsed:#?}"
    );
}

#[test]
fn n_or_more_creatures_attacked_this_turn_is_a_typed_count() {
    let name = "Case of the Gateway Express";
    let text = "When this Case enters, choose target creature you don't control. Each creature you control deals 1 damage to that creature.\nTo solve — Three or more creatures attacked this turn. (If unsolved, solve at the beginning of your end step.)\nSolved — Creatures you control get +1/+0.";
    let parsed = parse(text, name, &[], &["Enchantment"], &["Case"]);
    let debug = format!("{parsed:?}");
    assert!(debug.contains("AttackedThisTurn"), "{name}: {parsed:#?}");
    assert!(!debug.contains("Text {"), "{name}: {parsed:#?}");
}

#[test]
fn attached_subject_pronoun_state_gates_read_the_host() {
    for (name, text) in [
        (
            "Spectral Cloak",
            "Enchant creature\nEnchanted creature has shroud as long as it's untapped. (It can't be the target of spells or abilities.)",
        ),
        (
            "Tahngarth's Rage",
            "Enchant creature\nEnchanted creature gets +3/+0 as long as it's attacking. Otherwise, it gets -2/-1.",
        ),
    ] {
        // The "Enchant creature" line carries the Enchant keyword itself.
        let parsed = parse(text, name, &[], &["Enchantment"], &["Aura"]);
        let debug = format!("{parsed:?}");
        assert!(debug.contains("RecipientMatchesFilter"), "{name}: {parsed:#?}");
        assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
        assert!(!debug.contains("SourceIs"), "{name}: {parsed:#?}");
    }
}

#[test]
fn a_typed_card_in_your_graveyard_is_controller_scoped() {
    for (name, text, types, subtypes, kws) in [
        (
            "Windwright Mage",
            "Lifelink (Damage dealt by this creature also causes you to gain that much life.)\nThis creature has flying as long as an artifact card is in your graveyard.",
            &["Artifact", "Creature"][..],
            &["Human", "Wizard"][..],
            &[crate::types::keywords::Keyword::Lifelink][..],
        ),
        (
            "Vengeful Firebrand",
            "This creature has haste as long as a Warrior card is in your graveyard.\n{R}: This creature gets +1/+0 until end of turn.",
            &["Creature"][..],
            &["Elemental", "Warrior"][..],
            &[][..],
        ),
    ] {
        let parsed = parse(text, name, kws, types, subtypes);
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
        assert!(
            debug.contains("Owned { controller: You }"),
            "{name}: {parsed:#?}"
        );
        assert!(debug.contains("Graveyard"), "{name}: {parsed:#?}");
    }
}

#[test]
fn an_opponent_owns_a_card_in_exile_is_an_owner_scoped_presence() {
    let name = "Warden of the Beyond";
    let text = "Vigilance (Attacking doesn't cause this creature to tap.)\nThis creature gets +2/+2 as long as an opponent owns a card in exile.";
    let parsed = parse(
        text,
        name,
        &[crate::types::keywords::Keyword::Vigilance],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("Owned { controller: Opponent }"),
        "{name}: {parsed:#?}"
    );
    assert!(
        debug.contains("InZone { zone: Exile }"),
        "{name}: {parsed:#?}"
    );
}

#[test]
fn negated_pronoun_combat_gate_reads_each_affected_creature() {
    let name = "Arcades Sabboth";
    let text = "Flying\nAt the beginning of your upkeep, sacrifice Arcades Sabboth unless you pay {G}{W}{U}.\nEach untapped creature you control gets +0/+2 as long as it's not attacking.\n{W}: Arcades Sabboth gets +0/+1 until end of turn.";
    let parsed = parse(
        text,
        name,
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Elder", "Dragon"],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("RecipientMatchesFilter"),
        "{name}: {parsed:#?}"
    );
    assert!(!debug.contains("SourceIsAttacking"), "{name}: {parsed:#?}");
}

#[test]
fn conditional_grant_list_splits_into_one_gated_static_per_item() {
    // Tribal Golem's card data lists "Regenerate" among its keywords.
    let golem_keywords = [crate::types::keywords::Keyword::Unknown(
        "Regenerate".to_string(),
    )];
    for (name, text, types, subtypes, kws, count) in [
        (
            "Tek",
            "This creature gets +0/+2 as long as you control a Plains, has flying as long as you control an Island, gets +2/+0 as long as you control a Swamp, has first strike as long as you control a Mountain, and has trample as long as you control a Forest.",
            &["Artifact", "Creature"][..],
            &["Dragon"][..],
            &[][..],
            5,
        ),
        (
            "Tribal Golem",
            "This creature has trample as long as you control a Beast, haste as long as you control a Goblin, first strike as long as you control a Soldier, flying as long as you control a Wizard, and \"{B}: Regenerate this creature\" as long as you control a Zombie.",
            &["Artifact", "Creature"][..],
            &["Golem"][..],
            &golem_keywords[..],
            5,
        ),
    ] {
        let parsed = parse(text, name, kws, types, subtypes);
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
        assert_eq!(parsed.statics.len(), count, "{name}: {parsed:#?}");
        assert!(
            parsed.statics.iter().all(|def| def.condition.is_some()),
            "{name}: {parsed:#?}"
        );
    }
}

#[test]
fn attached_pronoun_state_conjoins_a_game_state_condition() {
    let name = "Snow Devil";
    let text = "Enchant creature\nEnchanted creature has flying.\nEnchanted creature has first strike as long as it's blocking and you control a snow land.";
    let parsed = parse(text, name, &[], &["Enchantment"], &["Aura"]);
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(debug.contains("And {"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("RecipientMatchesFilter"),
        "{name}: {parsed:#?}"
    );
    assert!(debug.contains("Snow"), "{name}: {parsed:#?}");
}

#[test]
fn attacked_during_last_turn_is_a_typed_history_gate() {
    use crate::types::keywords::Keyword;
    for (name, text, types, subtypes, kws, recipient) in [
        (
            "Giant Turtle",
            "This creature can't attack if it attacked during your last turn.",
            &["Creature"][..],
            &["Turtle"][..],
            &[][..],
            false,
        ),
        (
            "Goblin Rock Sled",
            "Trample\nThis creature doesn't untap during your untap step if it attacked during your last turn.\nThis creature can't attack unless defending player controls a Mountain.",
            &["Creature"][..],
            &["Goblin"][..],
            &[Keyword::Trample][..],
            false,
        ),
        (
            "Tangle Kelp",
            "Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature doesn't untap during its controller's untap step if it attacked during its controller's last turn.",
            &["Enchantment"][..],
            &["Aura"][..],
            &[][..],
            true,
        ),
    ] {
        let parsed = parse(text, name, kws, types, subtypes);
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
        assert!(!debug.contains("SwallowedClause"), "{name}: {parsed:#?}");
        assert!(
            debug.contains("AttackedDuringControllersLastTurn"),
            "{name}: {parsed:#?}"
        );
        assert_eq!(
            debug.contains("RecipientMatchesFilter"),
            recipient,
            "{name}: {parsed:#?}"
        );
    }
}

#[test]
fn an_aura_you_controlled_was_attached_to_it_is_a_leaving_object_presence() {
    let name = "Dawn Evangel";
    let text = "Whenever a creature dies, if an Aura you controlled was attached to it, return target creature card with mana value 2 or less from your graveyard to your hand.";
    let parsed = parse(
        text,
        name,
        &[],
        &["Enchantment", "Creature"],
        &["Human", "Cleric"],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("AttachmentsOnLeavingObject"),
        "{name}: {parsed:#?}"
    );
}

#[test]
fn a_player_puts_a_permanent_onto_the_battlefield_is_an_etb_trigger() {
    for (name, text) in [
        (
            "Overburden",
            "Whenever a player puts a nontoken creature onto the battlefield, that player returns a land they control to its owner's hand.",
        ),
        (
            "Nature's Wrath",
            "At the beginning of your upkeep, sacrifice this enchantment unless you pay {G}.\nWhenever a player puts an Island or blue permanent onto the battlefield, that player sacrifices an Island or blue permanent of their choice.\nWhenever a player puts a Swamp or black permanent onto the battlefield, that player sacrifices a Swamp or black permanent of their choice.",
        ),
    ] {
        let parsed = parse(text, name, &[], &["Enchantment"], &[]);
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("Unknown("), "{name}: {parsed:#?}");
        assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
        assert!(debug.contains("ChangesZone"), "{name}: {parsed:#?}");
        // "that player" is the event's player: `TriggeringPlayer` on a return,
        // `ScopedPlayer` (bound from the trigger event) on a sacrifice.
        assert!(
            debug.contains("TriggeringPlayer") || debug.contains("ScopedPlayer"),
            "{name}: {parsed:#?}"
        );
    }
}

#[test]
fn unless_pays_life_equal_to_its_toughness_reads_the_target() {
    let name = "Essence Vortex";
    let text = "Destroy target creature unless its controller pays life equal to its toughness. A creature destroyed this way can't be regenerated.";
    let parsed = parse(text, name, &[], &["Instant"], &[]);
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("SwallowedClause"), "{name}: {parsed:#?}");
    assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
    assert!(debug.contains("PayLife"), "{name}: {parsed:#?}");
    assert!(debug.contains("Toughness"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("ParentTargetController"),
        "{name}: {parsed:#?}"
    );
}

#[test]
fn leading_as_long_as_flash_permission_is_a_gated_casting_option() {
    let name = "Hungering Yeti";
    let text = "As long as you control a green or blue permanent, you may cast this spell as though it had flash. (You may cast it any time you could cast an instant.)";
    let parsed = parse(text, name, &[], &["Creature"], &["Yeti"]);
    let debug = format!("{parsed:?}");
    assert!(parsed.statics.is_empty(), "{name}: {parsed:#?}");
    assert!(!debug.contains("SwallowedClause"), "{name}: {parsed:#?}");
    assert!(debug.contains("AsThoughHadFlash"), "{name}: {parsed:#?}");
}

#[test]
fn unless_you_exile_the_top_creature_card_of_your_graveyard_is_a_typed_cost() {
    let name = "Barrow Ghoul";
    let text = "At the beginning of your upkeep, sacrifice this creature unless you exile the top creature card of your graveyard.";
    let parsed = parse(text, name, &[], &["Creature"], &["Zombie"]);
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
    assert!(debug.contains("TopOfGraveyard"), "{name}: {parsed:#?}");
    assert!(debug.contains("Exile {"), "{name}: {parsed:#?}");
}

#[test]
fn presence_gates_on_exile_graveyard_counters_and_single_graveyard_are_typed() {
    use crate::types::keywords::Keyword;
    for (name, text, kws, needle) in [
        (
            "Howling Galefang",
            "Vigilance\nThis creature has haste as long as you own a card in exile that has an Adventure.",
            vec![Keyword::Vigilance],
            "HasAdventure",
        ),
        (
            "Bloodfire Enforcers",
            "This creature has first strike and trample as long as an instant card and a sorcery card are in your graveyard.",
            vec![],
            "And {",
        ),
        (
            "Tenacious Hunter",
            "As long as a creature has a -1/-1 counter on it, this creature has vigilance and deathtouch.",
            vec![],
            "Minus1Minus1",
        ),
        (
            "Swimmer in Nightmares",
            "This creature gets +3/+0 as long as there are ten or more cards in a single graveyard.\nThis creature can't be blocked as long as you control an Ashiok planeswalker.",
            vec![],
            "AllPlayers",
        ),
    ] {
        let parsed = parse(text, name, &kws, &["Creature"], &[]);
        let debug = format!("{parsed:?}");
        assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
        assert!(!debug.contains("Unimplemented"), "{name}: {parsed:#?}");
        assert!(debug.contains(needle), "{name}: {parsed:#?}");
    }
}

#[test]
fn cant_attack_alone_unless_is_a_gated_combat_alone_restriction() {
    let name = "Pipsqueak, Rebel Strongarm";
    let text = "Pipsqueak can't attack alone unless he has a +1/+1 counter on him.";
    let parsed = parse(
        text,
        name,
        &[],
        &["Legendary", "Creature"],
        &["Human", "Rebel", "Ally"],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(!debug.contains("CantAttack"), "{name}: {parsed:#?}");
    assert!(debug.contains("CombatAlone"), "{name}: {parsed:#?}");
    assert!(debug.contains("Plus1Plus1"), "{name}: {parsed:#?}");
}

#[test]
fn they_all_share_a_color_gates_on_the_whole_affected_population() {
    let name = "Common Cause";
    let text = "Nonartifact creatures get +2/+2 as long as they all share a color.";
    let parsed = parse(text, name, &[], &["Enchantment"], &[]);
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(
        debug.contains("ObjectCountBySharedQuality"),
        "{name}: {parsed:#?}"
    );
}

#[test]
fn rolled_n_or_more_dice_this_turn_counts_roll_die_actions() {
    let name = "The Space Family Goblinson";
    let text = "The Space Family Goblinson has trample as long as you've rolled three or more dice this turn.\nWhenever you roll a die, put a +1/+1 counter on The Space Family Goblinson.";
    let parsed = parse(
        text,
        name,
        &[],
        &["Legendary", "Creature"],
        &["Goblin", "Guest"],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unrecognized"), "{name}: {parsed:#?}");
    assert!(debug.contains("RollDie"), "{name}: {parsed:#?}");
    assert!(debug.contains("value: 3"), "{name}: {parsed:#?}");
}

#[test]
fn protection_from_each_of_its_colors_is_a_recipient_color_set() {
    let parsed = parse(
        "Each creature has protection from each of its colors.",
        "Earnest Fellowship",
        &[],
        &["Enchantment"],
        &[],
    );
    let debug = format!("{parsed:?}");
    assert!(debug.contains("EachColor(OwnColors)"), "{parsed:#?}");
    assert!(!debug.contains("CardType("), "{parsed:#?}");
    assert!(!debug.contains("Unrecognized"), "{parsed:#?}");
}

#[test]
fn protection_from_each_mana_value_of_the_chosen_quality_is_a_parity_filter() {
    let parsed = parse(
        "As this creature enters, choose odd or even. (Zero is even.)\nThis creature has protection from each mana value of the chosen quality.",
        "Lavabrink Venturer",
        &[],
        &["Creature"],
        &["Human", "Soldier"],
    );
    let debug = format!("{parsed:?}");
    assert!(debug.contains("ManaValueParity"), "{parsed:#?}");
    assert!(debug.contains("SourceChosen"), "{parsed:#?}");
    assert!(!debug.contains("CardType(\"each mana value"), "{parsed:#?}");
}

#[test]
fn protection_from_each_of_that_spells_colors_reads_the_triggering_spell() {
    let parsed = parse(
        "When an opponent casts a creature spell, if this permanent is an enchantment, it becomes a 4/4 Giant creature with protection from each of that spell's colors.",
        "Opal Titan",
        &[],
        &["Enchantment"],
        &[],
    );
    let debug = format!("{parsed:?}");
    // The trigger body prints as JSON: the referent sits under `ColorsOf`.
    let compact: String = debug.split_whitespace().collect();
    assert!(
        compact.contains("\"ColorsOf\":{\"type\":\"TriggeringSource\"}"),
        "{parsed:#?}"
    );
    assert!(!compact.contains("\"CardType\""), "{parsed:#?}");
}

/// CR 603.4 + CR 608.2k: in "if this permanent is an enchantment, it becomes …"
/// the gate's subject is the body's "it", whatever the trigger event names.
#[test]
fn source_characteristic_gate_binds_the_body_pronoun_to_the_source() {
    for (text, name) in [
        (
            "When an opponent casts a spell, if this permanent is an enchantment, it becomes a 1/1 Bird creature with flying.",
            "Veil of Birds",
        ),
        (
            "When a creature is put into an opponent's graveyard from the battlefield, if this permanent is an enchantment, it becomes a 3/2 Phyrexian Imp creature with flying.",
            "Lurking Skirge",
        ),
    ] {
        let parsed = parse(text, name, &[], &["Enchantment"], &[]);
        let execute: String = format!("{:?}", parsed.triggers[0].execute)
            .split_whitespace()
            .collect();
        assert!(
            execute.contains("\"affected\":{\"type\":\"SelfRef\"}"),
            "{parsed:#?}"
        );
        assert!(!execute.contains("TriggeringSource"), "{parsed:#?}");
    }
}

/// CR 609.7a: "a source of your choice" in a prevent-all clause, in either the
/// "would deal" or the "dealt … by" position, scopes the shield to the chosen
/// source instead of dropping it.
#[test]
fn prevent_all_damage_from_a_source_of_your_choice_scopes_the_shield() {
    for (text, name, card_type) in [
        (
            "Prevent all damage a source of your choice would deal this turn.",
            "Pay No Heed",
            "Instant",
        ),
        (
            "When this enchantment enters, you get {E}{E}{E}{E} (four energy counters).\nPay {E}{E}: Prevent all damage that would be dealt to you this turn by a source of your choice.",
            "Consulate Surveillance",
            "Enchantment",
        ),
    ] {
        let parsed = parse(text, name, &[], &[card_type], &[]);
        let debug = format!("{:?}", parsed.abilities);
        assert!(debug.contains("ChosenDamageSource"), "{name}: {debug}");
    }
}

/// CR 400.3 + CR 608.2c: "return all <A> on the battlefield and all <B> in
/// graveyards to their owners' hands" is one mass return over both zones.
#[test]
fn return_all_battlefield_and_graveyard_populations_is_one_instruction() {
    use crate::types::zones::Zone;
    let parsed = parse(
        "Return all creatures on the battlefield and all creature cards in graveyards to their owners' hands.",
        "Soulquake",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 1);
    let ability = &parsed.abilities[0];
    assert!(ability.sub_ability.is_none(), "{:?}", ability.sub_ability);
    match &*ability.effect {
        Effect::ChangeZoneAll {
            origin,
            destination,
            target,
            ..
        } => {
            assert_eq!(*origin, None);
            assert_eq!(*destination, Zone::Hand);
            let zones = target.population_zones();
            assert!(zones.contains(&Zone::Battlefield), "{zones:?}");
            assert!(zones.contains(&Zone::Graveyard), "{zones:?}");
        }
        other => panic!("esperava ChangeZoneAll: {other:?}"),
    }
}

/// CR 611.2a + CR 402.2: a spell's "your maximum hand size is reduced by three
/// for the rest of the game" is a rule-changing effect carried on an emblem.
#[test]
fn spell_maximum_hand_size_reduction_for_the_rest_of_the_game_is_an_emblem() {
    let parsed = parse(
        "Draw three cards. Your maximum hand size is reduced by three for the rest of the game.",
        "Inspired Idea",
        &[],
        &["Sorcery"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("CreateEmblem"), "{debug}");
    assert!(debug.contains("\"AdjustedBy\":-3"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 702.14a: "Snow swampwalk" on a card whose MTGJSON keyword list is empty
/// is a landwalk keyword with the compound qualifier "Snow Swamp".
#[test]
fn supertype_qualified_landwalk_line_is_a_landwalk_keyword() {
    let parsed = parse(
        "Snow swampwalk (This creature can't be blocked as long as defending player controls a snow Swamp.)",
        "Legions of Lim-Dûl",
        &[],
        &["Creature"],
        &["Zombie"],
    );
    assert_eq!(
        parsed.extracted_keywords,
        vec![crate::types::keywords::Keyword::Landwalk(
            "Snow Swamp".to_string()
        )]
    );
    assert!(parsed.abilities.is_empty(), "{:?}", parsed.abilities);
}

/// CR 614.12 + CR 701.21a: "As this enchantment enters, sacrifice all lands you
/// control" is an as-enters instruction (Overlaid Terrain).
#[test]
fn as_enters_sacrifice_all_lands_you_control_is_a_replacement() {
    let parsed = parse(
        "As this enchantment enters, sacrifice all lands you control.\nLands you control have \"{T}: Add two mana of any one color.\"",
        "Overlaid Terrain",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&parsed.replacements).unwrap();
    assert!(json.contains("Sacrifice"), "{json}");
    let all = serde_json::to_string(&(&parsed.abilities, &parsed.statics)).unwrap();
    assert!(!all.contains("Unimplemented"), "{all}");
    assert_eq!(parsed.statics.len(), 1);
}

/// CR 702.22: "loses all "bands with other" abilities" removes the keyword
/// family; the quotes name a keyword, they are not a granted ability.
#[test]
fn loses_all_bands_with_other_abilities_removes_the_keyword_family() {
    let parsed = parse(
        "{T}: Target creature loses all \"bands with other\" abilities until end of turn.",
        "Shelkin Brownie",
        &[],
        &["Creature"],
        &["Ouphe"],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(
        debug.contains("\"type\":\"RemoveKeyword\",\"keyword\":{\"BandsWithOther\""),
        "{debug}"
    );
    assert!(!debug.contains("GrantAbility"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");

    let tolaria = parse(
        "{T}: Add {U}.\n{T}: Target creature loses banding and all \"bands with other\" abilities until end of turn. Activate only during any upkeep step.",
        "Tolaria",
        &[],
        &["Land"],
        &[],
    );
    let debug = format!("{:?}", tolaria.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(
        debug.contains("\"type\":\"RemoveKeyword\",\"keyword\":{\"BandsWithOther\""),
        "{debug}"
    );
    assert!(
        debug.contains("\"type\":\"RemoveKeyword\",\"keyword\":\"Banding\""),
        "{debug}"
    );
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 109.4: "each player who controls the fewest creatures" scopes the
/// players tied for the cross-player minimum (LE against the Min).
#[test]
fn each_player_who_controls_the_fewest_is_a_min_extremum_scope() {
    let parsed = parse(
        "You and permanents you control have protection from Salamanders.\nAt the beginning of your end step, each player who controls the fewest creatures creates a 4/3 blue Salamander Warrior creature token.",
        "Gor Muldrak, Amphinologist",
        &[],
        &["Creature"],
        &["Human", "Scout"],
    );
    let debug = format!("{:?}", parsed.triggers)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("\"comparator\":\"LE\""), "{debug}");
    assert!(debug.contains("\"aggregate\":\"Min\""), "{debug}");
    assert!(debug.contains("Token"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 508.1a + CR 603.4: "if ~ didn't attack or come under your control this
/// turn" conjoins both absences as the trigger's intervening-if (Mad Dog).
#[test]
fn didnt_attack_or_come_under_your_control_is_a_conjoined_absence() {
    let parsed = parse(
        "At the beginning of your end step, if this creature didn't attack or come under your control this turn, sacrifice it.",
        "Mad Dog",
        &[],
        &["Creature"],
        &["Dog"],
    );
    let debug = format!("{:?}", parsed.triggers)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("AttackedThisTurn"), "{debug}");
    assert!(
        debug.contains("ControlledContinuouslySinceTurnBegan"),
        "{debug}"
    );
    assert!(debug.contains("Sacrifice"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 105.3 + CR 611.2a: a comma list of predicates after "becomes <color>"
/// keeps the color and every following predicate in one continuous effect with
/// the leading duration.
#[test]
fn becomes_color_comma_predicate_list_is_one_continuous_effect() {
    use crate::types::ability::{ContinuousModification, Duration};
    use crate::types::mana::ManaColor;
    let parsed = parse(
        "Until end of turn, target creature becomes black, gets +1/-1, and gains \"{B}: Regenerate this creature.\"",
        "Defiling Tears",
        &[],
        &["Instant"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 1, "{:?}", parsed.abilities);
    let Effect::GenericEffect {
        static_abilities,
        duration,
        ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("{:?}", parsed.abilities[0].effect);
    };
    assert_eq!(*duration, Some(Duration::UntilEndOfTurn));
    assert_eq!(static_abilities.len(), 1, "{static_abilities:?}");
    let modifications = &static_abilities[0].modifications;
    assert!(modifications.contains(&ContinuousModification::SetColor {
        colors: vec![ManaColor::Black]
    }));
    assert!(modifications.contains(&ContinuousModification::AddPower { value: 1 }));
    assert!(modifications.contains(&ContinuousModification::AddToughness { value: -1 }));
    assert!(
        modifications
            .iter()
            .any(|m| matches!(m, ContinuousModification::GrantAbility { .. })),
        "{modifications:?}"
    );
    // A two-color list still reads both colors.
    let parsed = parse(
        "Target creature becomes white and blue until end of turn.",
        "Test",
        &[],
        &["Instant"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities);
    assert!(debug.contains("White") && debug.contains("Blue"), "{debug}");
}

/// CR 615.5 + CR 105.2: a prevented-this-way rider qualified by a source color
/// ("If damage from a black source is prevented this way") gates the rider on
/// the prevented event's source having that color.
#[test]
fn color_qualified_prevented_this_way_rider_gates_on_the_source_color() {
    for (name, text, color) in [
        (
            "Shadowbane",
            "The next time a source of your choice would deal damage to you and/or creatures you control this turn, prevent that damage. If damage from a black source is prevented this way, you gain that much life.",
            "Black",
        ),
        (
            "Honorable Passage",
            "The next time a source of your choice would deal damage to any target this turn, prevent that damage. If damage from a red source is prevented this way, Honorable Passage deals that much damage to the source's controller.",
            "Red",
        ),
    ] {
        let parsed = parse(text, name, &[], &["Instant"], &[]);
        let debug = format!("{:?}", parsed.abilities)
            .split_whitespace()
            .collect::<String>();
        assert!(
            debug.contains("PostReplacementDamageSourceMatchesFilter"),
            "{debug}"
        );
        assert!(
            debug.contains(&format!("\"HasColor\",\"color\":\"{color}\"")),
            "{debug}"
        );
        assert!(!debug.contains("Subtype"), "{debug}");
        assert!(!debug.contains("Unimplemented"), "{debug}");
    }
}

/// CR 506.2 + CR 508.5: "the top card of defending player's library" reads the
/// library of the player the source is attacking.
#[test]
fn defending_players_library_is_a_dig_owner() {
    let parsed = parse(
        "Whenever this creature attacks and isn't blocked, look at the top card of defending player's library. You may put that card on the bottom of that player's library.",
        "Coral Fighters",
        &[],
        &["Creature"],
        &["Merfolk", "Soldier"],
    );
    let debug = format!("{:?}", parsed.triggers)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("\"type\":\"Dig\""), "{debug}");
    assert!(debug.contains("DefendingPlayer"), "{debug}");
    assert!(debug.contains("PutAtLibraryPosition"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 602.2 + CR 602.5b + CR 504.1: "Any player may activate this ability but
/// only during their draw step" — any activator, gated to the activator's own
/// draw step.
#[test]
fn any_player_activation_gated_to_their_draw_step() {
    let parsed = parse(
        "{2}: Draw a card. Any player may activate this ability but only during their draw step.",
        "Well of Knowledge",
        &[],
        &["Artifact"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("IsYourTurn"), "{debug}");
    assert!(debug.contains("\"Draw\""), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
    assert!(
        parsed.abilities[0].activator_filter.is_some(),
        "{:?}",
        parsed.abilities[0]
    );
}

/// CR 105.2 + CR 608.2k: "discards all cards of each of the sacrificed
/// creature's colors" is a discard of every card sharing a color with the
/// cost-paid object.
#[test]
fn cards_of_each_of_the_sacrificed_creatures_colors_share_a_color_with_it() {
    let parsed = parse(
        "As an additional cost to cast this spell, sacrifice a creature.\nTarget player reveals their hand and discards all cards of each of the sacrificed creature's colors.",
        "Mind Extraction",
        &[],
        &["Sorcery"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("\"type\":\"Discard\""), "{debug}");
    assert!(debug.contains("\"quality\":\"Color\""), "{debug}");
    assert!(debug.contains("CostPaidObject"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 602.5b + CR 512.1: "during their turn before the end step" composes the
/// activator's-turn gate with a window that excludes the end and cleanup steps.
#[test]
fn any_player_activation_gated_to_their_turn_before_the_end_step() {
    let parsed = parse(
        "At the beginning of each player's end step, put a charge counter on this enchantment for each untapped land that player controls.\nRemove a charge counter from this enchantment: Add {C}. Any player may activate this ability but only during their turn before the end step.",
        "Mana Cache",
        &[],
        &["Enchantment"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("DuringYourTurn"), "{debug}");
    assert!(debug.contains("\"Cleanup\""), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
    assert!(parsed.abilities[0].activator_filter.is_some());
}

/// CR 506.1 + CR 511.1: "Activate only before the end of combat step" excludes
/// the end of combat step and every later step of the turn.
#[test]
fn activation_window_before_the_end_of_combat_step() {
    let parsed = parse(
        "{T}: Choose target attacking or blocking creature whose controller controls an Island. This creature deals 2 damage to that creature at end of combat. Activate only before the end of combat step.",
        "Dwarven Sea Clan",
        &[],
        &["Creature"],
        &["Dwarf"],
    );
    let debug = format!("{:?}", parsed.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("\"EndCombat\""), "{debug}");
    assert!(debug.contains("\"Not\""), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 404.1 + CR 404.2: "with three or more creature cards above it" and
/// "three or more creature cards are above this card" count every matching card
/// above the source in its graveyard.
#[test]
fn three_or_more_creature_cards_above_the_source_in_its_graveyard() {
    let shadow = parse(
        "Haste\nAt the beginning of your upkeep, if this card is in your graveyard with three or more creature cards above it, you may put this card onto the battlefield.",
        "Nether Shadow",
        &[crate::types::keywords::Keyword::Haste],
        &["Creature"],
        &["Spirit"],
    );
    let debug = format!("{:?}", shadow.triggers);
    assert!(debug.contains("CardsAbove"), "{debug}");
    assert!(debug.contains("AtLeast { count: 3 }"), "{debug}");
    let ghoul = parse(
        "Haste\n{B}: Return this card from your graveyard to the battlefield. Activate only during your upkeep and only if three or more creature cards are above this card.",
        "Ashen Ghoul",
        &[crate::types::keywords::Keyword::Haste],
        &["Creature"],
        &["Zombie"],
    );
    let debug = format!("{:?}", ghoul.abilities)
        .split_whitespace()
        .collect::<String>();
    assert!(debug.contains("CardsAbove"), "{debug}");
    assert!(debug.contains("\"count\":3"), "{debug}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
}

/// CR 201.2a + CR 608.2c: "put one of those cards onto the battlefield if it has
/// the same name as a permanent" is the dig's kept-card filter, not a swallowed
/// condition.
#[test]
fn dig_kept_card_named_like_a_permanent_is_its_filter() {
    let parsed = parse(
        "Look at the top seven cards of your library. You may put one of those cards onto the battlefield if it has the same name as a permanent. Put the rest on the bottom of your library in any order.",
        "Mitotic Manipulation",
        &[],
        &["Sorcery"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities);
    assert!(debug.contains("NameMatchesAnyPermanent"), "{debug}");
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(!warnings.contains("Condition_If"), "{warnings}");
}

/// CR 608.2c + CR 205.2a: a trailing "if it shares a card type with the card
/// exiled this way" gates the targeted return on the target sharing a card type
/// with the exile-cost card.
#[test]
fn target_shares_a_card_type_with_the_card_exiled_this_way() {
    let parsed = parse(
        "{2}, Exile a card from your hand: Return target card from your graveyard to your hand if it shares a card type with the card exiled this way. (Artifact, battle, creature, enchantment, kindred, instant, land, planeswalker, and sorcery are card types.)",
        "Holistic Wisdom",
        &[],
        &["Enchantment"],
        &[],
    );
    let debug = format!("{:?}", parsed.abilities[0].condition);
    assert!(debug.contains("TargetMatchesFilter"), "{debug}");
    assert!(debug.contains("SharesQuality"), "{debug}");
    assert!(debug.contains("CostPaidObject"), "{debug}");
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(!warnings.contains("Condition_If"), "{warnings}");
}

/// CR 508.1d: "If a creature you control attacks, this creature also attacks if
/// able" is the conditional attack requirement borne by the source alone.
#[test]
fn source_also_attacks_if_a_creature_you_control_attacks() {
    let parsed = parse(
        "If a creature you control attacks, this creature also attacks if able.",
        "Ekundu Cyclops",
        &[],
        &["Creature"],
        &["Cyclops"],
    );
    assert!(parsed.abilities.is_empty(), "{:?}", parsed.abilities);
    let [st] = parsed.statics.as_slice() else {
        panic!("one static: {:?}", parsed.statics);
    };
    assert_eq!(
        st.mode,
        crate::types::statics::StaticMode::MustAttackIfControllerAttacks
    );
    assert_eq!(st.affected, Some(TargetFilter::SelfRef));
}

/// CR 601.2c + CR 506.2: "target creature of defending player's choice" names
/// the defending player as the slot's announcer.
#[test]
fn target_of_defending_players_choice_is_announced_by_the_defender() {
    let parsed = parse(
        "Whenever this creature attacks, put a +1/+1 counter on target creature of defending player's choice.",
        "Erithizon",
        &[],
        &["Creature"],
        &["Beast"],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("body");
    assert_eq!(
        execute.target_chooser,
        Some(TargetFilter::DefendingPlayer {
            reading: crate::types::ability::AttackRelationReading::Current
        }),
        "{execute:?}"
    );
    assert!(
        !format!("{execute:?}").contains("Unimplemented"),
        "{execute:?}"
    );
}

/// CR 506.2 + CR 404.2: "put the top creature card of defending player's
/// graveyard onto the battlefield under your control" moves the topmost
/// creature card of the defending player's graveyard; the "this creature"
/// rider keeps naming the source.
#[test]
fn put_top_creature_card_of_defending_players_graveyard_binds_its_owner() {
    let parsed = parse(
        "Whenever this creature attacks and isn't blocked, you may put the top creature card of defending player's graveyard onto the battlefield under your control. If you do, this creature assigns no combat damage this turn.",
        "Bone Dancer",
        &[],
        &["Creature"],
        &["Zombie"],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("body");
    let debug = format!("{execute:?}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
    assert!(debug.contains("TopOfGraveyard"), "{debug}");
    assert!(debug.contains("DefendingPlayer"), "{debug}");
    assert!(debug.contains("AssignNoCombatDamage"), "{debug}");
    // CR 201.5: "this creature" in the rider names Bone Dancer, not the card
    // the move brought back, so the move does not forward its result.
    assert!(!execute.forward_result, "{debug}");
}

/// CR 603.2c + CR 109.5: "whenever a spell or ability an opponent controls
/// causes you to discard a card" fires once per card you discard, gated on an
/// opponent controlling the discard's cause; "this card" keeps its self-ref
/// form.
#[test]
fn opponent_caused_discard_of_any_card_is_a_cause_gated_trigger() {
    use crate::types::ability::TriggerConstraint;
    use crate::types::triggers::TriggerMode;
    let parsed = parse(
        "Whenever a spell or ability an opponent controls causes you to discard a card, you gain 2 life and you may draw a card.",
        "Spiritual Focus",
        &[],
        &["Enchantment"],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(trigger.mode, TriggerMode::Discarded);
    assert_eq!(trigger.valid_target, Some(TargetFilter::Controller));
    assert!(matches!(
        trigger.valid_card,
        Some(TargetFilter::Typed(ref tf)) if tf.properties.is_empty()
    ));
    assert!(matches!(
        trigger.constraint,
        Some(TriggerConstraint::EventSourceControlledBy {
            controller: crate::types::ability::ControllerRef::Opponent,
            ..
        })
    ));
    let self_ref = parse(
        "When a spell or ability an opponent controls causes you to discard this card, you gain 2 life.",
        "Testcard",
        &[],
        &["Creature"],
        &["Beast"],
    );
    assert_eq!(self_ref.triggers[0].valid_card, Some(TargetFilter::SelfRef));
}

/// CR 607.2a + CR 208.1 + CR 205.3: "has the power, toughness, and creature
/// types of the last creature card exiled with it" reads the most recent
/// creature card of the source's linked-exile pile: base P/T (layer 7b), the
/// creature types replace the host's (layer 4), and "It's still a Shapeshifter"
/// keeps that subtype. The gate counts linked creature cards.
#[test]
fn characteristics_of_the_last_creature_card_exiled_with_the_source() {
    use crate::types::ability::{
        Comparator, ContinuousModification, LinkedExileSelector, ObjectScope, QuantityExpr,
        QuantityRef, StaticCondition,
    };
    use crate::types::card_type::{CoreType, SubtypeSet};
    let parsed = parse(
        "Imprint — When this creature enters, you may exile target nontoken creature.\nAs long as a card exiled with this creature is a creature card, this creature has the power, toughness, and creature types of the last creature card exiled with it. It's still a Shapeshifter.",
        "Duplicant",
        // "Imprint" is an ability word (CR 207.2c), not a keyword ability.
        &[],
        &["Artifact", "Creature"],
        &["Shapeshifter"],
    );
    let scope = ObjectScope::LinkedExileCard {
        selector: LinkedExileSelector::MostRecent {
            card_type: Some(CoreType::Creature),
        },
    };
    let stat = &parsed.statics[0];
    assert_eq!(stat.affected, Some(TargetFilter::SelfRef));
    assert_eq!(
        stat.modifications,
        vec![
            ContinuousModification::SetPowerDynamic {
                value: QuantityExpr::Ref {
                    qty: QuantityRef::Power {
                        scope,
                        target_slot: crate::types::ability::PowerTargetSlot::Derived,
                    },
                },
            },
            ContinuousModification::SetToughnessDynamic {
                value: QuantityExpr::Ref {
                    qty: QuantityRef::Toughness { scope },
                },
            },
            ContinuousModification::RemoveAllSubtypes {
                set: SubtypeSet::Creature,
            },
            ContinuousModification::AddSubtypesOf {
                set: SubtypeSet::Creature,
                scope,
            },
            ContinuousModification::AddSubtype {
                subtype: "Shapeshifter".to_string(),
            },
        ]
    );
    assert!(matches!(
        &stat.condition,
        Some(StaticCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::CardsExiledBySource { card_types },
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 1 },
        }) if card_types.len() == 1
    ));
    assert_eq!(parsed.triggers.len(), 1);
    assert!(!format!("{parsed:?}").contains("Unimplemented"));
}

/// CR 701.34a + CR 122.1 + CR 608.2c: "choose any number of permanents you
/// control that had a counter put on them this way" chooses among the
/// proliferate's counter recipients you control: a `TrackedSetFiltered` with
/// the `CounterPut` cause, and "Those permanents" phase out.
#[test]
fn choose_among_permanents_that_had_a_counter_put_on_them_this_way() {
    use crate::types::ability::ThisWayCause;
    let parsed = parse(
        "Proliferate, then choose any number of permanents you control that had a counter put on them this way. Those permanents phase out. (To proliferate, choose any number of permanents and/or players, then give each another counter of each kind already there. Treat phased-out permanents and anything attached to them as though they don't exist until their controller's next turn.)",
        "Ripples of Potential",
        &[],
        &["Instant"],
        &[],
    );
    let spell = &parsed.abilities[0];
    assert!(matches!(*spell.effect, Effect::Proliferate));
    let choose = spell.sub_ability.as_ref().expect("choose");
    let Effect::ChooseObjectsIntoTrackedSet {
        chooser: TargetFilter::Controller,
        filter:
            TargetFilter::TrackedSetFiltered {
                filter,
                caused_by: Some(ThisWayCause::CounterPut),
                ..
            },
        min: 0,
        max: None,
        ..
    } = &*choose.effect
    else {
        panic!(
            "expected a CounterPut tracked-set choice, got {:?}",
            choose.effect
        );
    };
    assert!(matches!(
        filter.as_ref(),
        TargetFilter::Typed(tf)
            if tf.controller == Some(crate::types::ability::ControllerRef::You)
    ));
    // CR 107.1c: "any number of" is the choice's own cardinality, not a
    // target count, so no target slot is declared.
    assert!(choose.multi_target.is_none());
    let phase = choose.sub_ability.as_ref().expect("phase out");
    assert!(matches!(
        *phase.effect,
        Effect::PhaseOut {
            target: TargetFilter::TrackedSet { .. },
        }
    ));
    assert!(!format!("{parsed:?}").contains("Unimplemented"));
    assert!(
        parsed.parse_warnings.is_empty(),
        "{:?}",
        parsed.parse_warnings
    );
}

/// CR 702.35a + CR 601.2b + CR 601.2d: Avacyn's Judgment's madness branch
/// re-divides X among "those permanents and/or players": it announces the base
/// clause's targets itself, at most X of them, so a madness cast announces its
/// targets and division for X, not for the base 2.
#[test]
fn madness_instead_redivides_x_among_the_announced_targets() {
    use crate::types::ability::{AbilityCondition, CastVariantPaid, QuantityExpr, QuantityRef};
    let parsed = parse(
        "Madness {X}{R} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nAvacyn's Judgment deals 2 damage divided as you choose among any number of targets. If this spell's madness cost was paid, it deals X damage divided as you choose among those permanents and/or players instead.",
        "Avacyn's Judgment",
        &[],
        &["Sorcery"],
        &[],
    );
    assert!(
        parsed.parse_warnings.is_empty(),
        "no swallowed clause: {:?}",
        parsed.parse_warnings
    );
    let spell = &parsed.abilities[0];
    assert!(matches!(
        &*spell.effect,
        Effect::DealDamage {
            target: TargetFilter::Any,
            ..
        }
    ));
    let madness = spell.sub_ability.as_ref().expect("the madness branch");
    assert!(matches!(
        &madness.condition,
        Some(AbilityCondition::ConditionInstead { inner })
            if matches!(
                inner.as_ref(),
                AbilityCondition::CastVariantPaid {
                    variant: CastVariantPaid::Madness,
                    ..
                }
            )
    ));
    let x = QuantityExpr::Ref {
        qty: QuantityRef::Variable {
            name: "X".to_string(),
        },
    };
    assert!(matches!(
        &*madness.effect,
        Effect::DealDamage {
            amount,
            target: TargetFilter::Any,
            ..
        } if *amount == x
    ));
    assert!(madness.distribute.is_some());
    let count = madness.multi_target.as_ref().expect("its own target count");
    assert_eq!(count.max, Some(x));
}

/// CR 506.2 + CR 508.6 + CR 603.4: "if one or more players being attacked are
/// poisoned" (Norn's Decree) is an intervening-if over the players the
/// triggering player is attacking, any player included, each read for poison.
#[test]
fn players_being_attacked_are_poisoned_is_an_attacked_players_count() {
    use crate::types::ability::{
        Comparator, CountScope, PlayerFilter, PlayerRelation, QuantityExpr, QuantityRef,
        TriggerCondition,
    };
    use crate::types::player::PlayerCounterKind;
    let parsed = parse(
        "Whenever one or more creatures an opponent controls deal combat damage to you, that opponent gets a poison counter.\nWhenever a player attacks, if one or more players being attacked are poisoned, the attacking player draws a card.",
        "Norn's Decree",
        &[],
        &["Enchantment"],
        &[],
    );
    assert!(
        parsed.parse_warnings.is_empty(),
        "{:?}",
        parsed.parse_warnings
    );
    let attack = &parsed.triggers[1];
    let execute = attack.execute.as_ref().expect("the draw");
    assert!(matches!(&*execute.effect, Effect::Draw { .. }));
    let Some(TriggerCondition::QuantityComparison {
        lhs: QuantityExpr::Ref {
            qty: QuantityRef::PlayerCount { filter },
        },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    }) = &attack.condition
    else {
        panic!("attacked-players condition: {:?}", attack.condition);
    };
    assert_eq!(
        filter,
        &PlayerFilter::PlayerAttribute {
            relation: PlayerRelation::AttackedByTriggeringPlayer,
            attr: Box::new(QuantityRef::PlayerCounter {
                kind: PlayerCounterKind::Poison,
                scope: CountScope::ScopedPlayer,
            }),
            comparator: Comparator::GE,
            value: Box::new(QuantityExpr::Fixed { value: 1 }),
        }
    );
}

/// CR 110.2 + CR 400.7: "each creature that entered the battlefield under your
/// control this turn" (Shaile, Dean of Radiance) names the entry controller and
/// the entry turn; "this turn" belongs to the relative clause, not to a
/// duration of the ability.
#[test]
fn entered_under_your_control_this_turn_is_the_entry_controller() {
    use crate::types::ability::{ControllerRef, FilterProp, TargetFilter};
    use crate::types::keywords::Keyword;
    let parsed = parse(
        "Flying, vigilance\n{T}: Put a +1/+1 counter on each creature that entered the battlefield under your control this turn.",
        "Shaile, Dean of Radiance",
        &[Keyword::Flying, Keyword::Vigilance],
        &["Legendary", "Creature"],
        &["Bird", "Cleric"],
    );
    assert!(
        parsed.parse_warnings.is_empty(),
        "{:?}",
        parsed.parse_warnings
    );
    let ability = &parsed.abilities[0];
    assert_eq!(ability.duration, None, "{ability:?}");
    let Effect::PutCounterAll {
        target: TargetFilter::Typed(typed),
        ..
    } = &*ability.effect
    else {
        panic!("{:?}", ability.effect);
    };
    assert_eq!(typed.controller, None, "any current controller");
    assert!(typed
        .properties
        .contains(&FilterProp::EnteredUnderControlOf {
            controller: ControllerRef::You
        }));
    assert!(typed.properties.contains(&FilterProp::EnteredThisTurn));
}

/// CR 614.1c + CR 607.2a: "As this creature enters, exile an instant or sorcery
/// card from your graveyard." (Living Lore) is an entry replacement whose
/// execute is the single-card exile its P/T and later cast read.
#[test]
fn as_enters_exile_from_your_graveyard_is_an_entry_replacement() {
    use crate::types::replacements::ReplacementEvent;
    use crate::types::zones::Zone;
    let parsed = parse(
        "As this creature enters, exile an instant or sorcery card from your graveyard.\nLiving Lore's power and toughness are each equal to the exiled card's mana value.\nWhenever this creature deals combat damage, you may sacrifice it. If you do, you may cast the exiled card without paying its mana cost.",
        "Living Lore",
        &[],
        &["Creature"],
        &["Avatar"],
    );
    assert!(parsed.abilities.is_empty(), "{:?}", parsed.abilities);
    assert_eq!(parsed.replacements.len(), 1, "{parsed:#?}");
    let replacement = &parsed.replacements[0];
    assert_eq!(replacement.event, ReplacementEvent::Moved);
    assert_eq!(replacement.valid_card, Some(TargetFilter::SelfRef));
    assert_eq!(replacement.destination_zone, Some(Zone::Battlefield));
    let execute = replacement.execute.as_ref().expect("execute");
    assert!(
        matches!(
            &*execute.effect,
            Effect::ChangeZone {
                origin: Some(Zone::Graveyard),
                destination: Zone::Exile,
                ..
            }
        ),
        "{:?}",
        execute.effect
    );
    // A single card: the ranged "any number of" exile is Sutured Ghoul's shape.
    assert!(execute.multi_target.is_none(), "{execute:?}");
}

/// CR 608.2c + CR 608.2d: "You may put a land card from among them onto the
/// battlefield" after an exile of the top cards (Aminatou's Augury) picks ONE
/// member of the exiled set; "put all land cards from among them" moves the
/// whole matching set.
#[test]
fn a_card_from_among_them_is_a_single_pick_from_the_set() {
    let sub_effect = |text: &str| {
        let parsed = parse(text, "Teste", &[], &["Sorcery"], &[]);
        let sub = parsed.abilities[0]
            .sub_ability
            .as_ref()
            .unwrap_or_else(|| panic!("{parsed:#?}"));
        (*sub.effect).clone()
    };
    let single = sub_effect(
        "Exile the top eight cards of your library. You may put a land card from among them onto the battlefield.",
    );
    assert!(
        matches!(
            &single,
            Effect::ChangeZone {
                target: TargetFilter::TrackedSetFiltered { .. },
                ..
            }
        ),
        "{single:?}"
    );
    let mass = sub_effect(
        "Exile the top eight cards of your library. Put all land cards from among them onto the battlefield.",
    );
    assert!(
        matches!(
            &mass,
            Effect::ChangeZoneAll {
                target: TargetFilter::TrackedSetFiltered { .. },
                ..
            }
        ),
        "{mass:?}"
    );
}

/// CR 706.3b + CR 608.2c + CR 113.7: Journey to the Lost City's rows parse
/// whole. The 10—19 row counts the creature cards among the exiled cards; the
/// 20 row's "sacrifice it" follows a plural mass move, so "it" is the
/// enchantment itself.
#[test]
fn journey_to_the_lost_city_rows_parse_whole() {
    let text = "At the beginning of your upkeep, exile the top four cards of your library, then roll a d20.\n1\u{2014}9 | You may put a land card from among those cards onto the battlefield.\n10\u{2014}19 | Create a 2/2 green Wolf creature token, then put a +1/+1 counter on it for each creature card among those cards.\n20 | Put all permanent cards exiled with this enchantment onto the battlefield, then sacrifice it.";
    let parsed = parse(text, "Journey to the Lost City", &[], &["Enchantment"], &[]);
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""type":"Sacrifice","target":{"type":"SelfRef"}"#),
        "{json}"
    );
    assert!(
        json.contains(r#""type":"FilteredTrackedSetSize""#),
        "{json}"
    );
    // The 1—9 row picks one land, never a mass move of the exiled lands.
    assert_eq!(
        json.matches(r#""type":"ChangeZoneAll""#).count(),
        1,
        "{json}"
    );
}

/// CR 611.2a + CR 608.2c + CR 119.7 + CR 119.8: Teferi's Reproach —
/// "until that player's next turn" is the targeted opponent's window, and
/// "their life total" and "they control" name that opponent, not the caster.
#[test]
fn teferis_reproach_binds_every_clause_to_the_target_opponent() {
    let text = "Choose target opponent. Until that player's next turn, they gain protection from everything and their life total can't change. All nonland permanents they control phase out. (While they're phased out, they're treated as though they don't exist. They phase in before that player untaps during their next untap step.)\nExile Teferi's Reproach.";
    let parsed = parse(text, "Teferi's Reproach", &[], &["Instant"], &[]);
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(r#""UntilNextTurnOf":{"player":{"type":"Target"}}"#),
        "{json}"
    );
    assert!(
        json.contains(r#""mode":"CantLoseLife","affected":{"type":"DeclaredPlayer","group":0}"#),
        "{json}"
    );
    assert!(
        json.contains(r#""controller":{"DeclaredPlayer":{"group":0}}"#),
        "{json}"
    );
    assert!(!json.contains(r#""controller":"You""#), "{json}");
}

/// CR 508.1a + CR 726.1: "Whenever you attack the player who has the
/// initiative" names the defender by the designation they hold, like "attacks
/// the monarch" (Loot Dispute).
#[test]
fn loot_dispute_attacks_the_initiative_holder() {
    let text = "When this enchantment enters, you take the initiative and create a Treasure token.\nWhenever you attack the player who has the initiative, create a Treasure token.\nLoud Ruckus — Whenever you complete a dungeon, create a 5/5 red Dragon creature token with flying.";
    let parsed = parse(text, "Loot Dispute", &[], &["Enchantment"], &[]);
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert!(
        json.contains(
            r#""attack_target_filter":{"DesignationHolder":{"designation":{"type":"Initiative"}}}"#
        ),
        "{json}"
    );
}

/// CR 613.1f + CR 605.1a: "lose(s) all abilities except mana abilities" keeps
/// the exception on the removal, in a static (Blood Sun) and in a resolved
/// effect (Town-Razer Tyrant) alike.
#[test]
fn loses_all_abilities_except_mana_abilities_keeps_the_exception() {
    let sun = parse(
        "When this enchantment enters, draw a card.\nAll lands lose all abilities except mana abilities.",
        "Blood Sun",
        &[],
        &["Enchantment"],
        &[],
    );
    let json = serde_json::to_string(&sun.statics).unwrap();
    assert!(
        json.contains(r#"{"type":"RemoveAllAbilities","except":"Mana"}"#),
        "{json}"
    );
    let tyrant = parse(
        "Flying\nWhen this creature enters, target nonbasic land you don't control loses all abilities except mana abilities and gains \"At the beginning of your upkeep, this permanent deals 2 damage to you unless you sacrifice it.\"",
        "Town-Razer Tyrant",
        &[crate::types::keywords::Keyword::Flying],
        &["Creature"],
        &["Dragon"],
    );
    let json = serde_json::to_string(&tyrant.triggers).unwrap();
    assert!(
        json.contains(r#"{"type":"RemoveAllAbilities","except":"Mana"}"#),
        "{json}"
    );
    assert!(!json.contains(r#"{"type":"RemoveAllAbilities"}"#), "{json}");
    // CR 611.2a: the removal and the quoted upkeep trigger state no duration,
    // so the effect lasts until end of game (the land's controller is taxed on
    // every later upkeep, not only on a turn that already passed its upkeep).
    let body = tyrant.triggers[0].execute.as_deref().expect("ETB body");
    assert_eq!(
        body.duration,
        Some(crate::types::ability::Duration::Permanent),
        "{body:#?}"
    );
}

/// CR 602.2b + CR 701.21a + CR 603.4: "if one or more permanents were
/// sacrificed to activate it" is an intervening-if read from the activation
/// event (Ashnod the Uncaring), beside the non-mana qualifier.
#[test]
fn ashnod_reads_permanents_sacrificed_to_activate_it() {
    use crate::types::ability::TriggerCondition;
    let ashnod = parse(
        "Deathtouch\nWhenever you activate an ability of an artifact or creature that isn't a mana ability, if one or more permanents were sacrificed to activate it, you may copy that ability. You may choose new targets for the copy. (Sacrificing an artifact for mana to activate an ability doesn't count.)",
        "Ashnod the Uncaring",
        &[crate::types::keywords::Keyword::Deathtouch],
        &["Legendary", "Creature"],
        &["Human", "Artificer"],
    );
    assert_eq!(ashnod.triggers.len(), 1, "{:#?}", ashnod.triggers);
    let trigger = &ashnod.triggers[0];
    assert_eq!(
        trigger.condition,
        Some(TriggerCondition::And {
            conditions: vec![
                TriggerCondition::ActivatedAbilityIsNonMana,
                TriggerCondition::PaidToActivateAtLeast {
                    payment: crate::types::ability::ActivationPayment::PermanentsSacrificed,
                    minimum: 1,
                },
            ],
        }),
        "{trigger:#?}"
    );
    let body = trigger.execute.as_deref().expect("copy body");
    assert!(
        matches!(
            &*body.effect,
            crate::types::ability::Effect::CopySpell { .. }
        ),
        "{body:#?}"
    );
    assert!(body.optional, "{body:#?}");
}

#[test]
fn tpring_watches_the_creatures_that_fought_this_way() {
    use crate::types::ability::{DelayedTriggerCondition, Effect, TargetFilter};
    use crate::types::identifiers::TrackedSetId;
    let tpring = parse(
        "Kal-if-fee — When T'Pring enters, choose another target creature you control and target creature an opponent controls. You may have the chosen creatures fight each other. Whenever a creature that fought this way dies this turn, you draw a card.",
        "T'Pring, Never Parted",
        &[],
        &["Legendary", "Creature"],
        &["Vulcan", "Citizen"],
    );
    assert_eq!(tpring.triggers.len(), 1, "{:#?}", tpring.triggers);
    let mut node = tpring.triggers[0].execute.as_deref();
    let mut fight = None;
    let mut delayed = None;
    while let Some(def) = node {
        match &*def.effect {
            Effect::Fight { .. } => fight = Some(def),
            Effect::CreateDelayedTrigger { .. } => delayed = Some(def),
            _ => {}
        }
        node = def.sub_ability.as_deref();
    }
    assert!(fight.expect("fight").optional, "{:#?}", tpring.triggers);
    let Effect::CreateDelayedTrigger {
        condition: DelayedTriggerCondition::WheneverEvent { trigger, .. },
        effect,
        uses_tracked_set,
    } = &*delayed.expect("delayed trigger").effect
    else {
        panic!("{:#?}", tpring.triggers);
    };
    assert!(*uses_tracked_set);
    assert_eq!(trigger.origin, Some(crate::types::zones::Zone::Battlefield));
    assert_eq!(
        trigger.destination,
        Some(crate::types::zones::Zone::Graveyard)
    );
    let Some(TargetFilter::And { filters }) = &trigger.valid_card else {
        panic!("{trigger:#?}");
    };
    assert!(
        filters.contains(&TargetFilter::TrackedSet {
            id: TrackedSetId(0)
        }),
        "{trigger:#?}"
    );
    assert!(
        matches!(&*effect.effect, Effect::Draw { .. }),
        "{effect:#?}"
    );
}

/// CR 122.1 + CR 608.2c + CR 608.2d: Exotic Pets repeats once per kind of
/// counter among the creatures you control, putting a counter of that kind on
/// one of the two Fish, chosen as each placement resolves.
#[test]
fn exotic_pets_puts_each_kind_on_a_chosen_fish() {
    use crate::types::ability::{
        Effect, QuantityExpr, QuantityRef, TargetChoiceTiming, TargetFilter,
    };
    let pets = parse(
        "Create two 1/1 blue Fish creature tokens with \"This token can't be blocked.\" Then for each kind of counter among creatures you control, put a counter of that kind on either of those tokens.",
        "Exotic Pets",
        &[],
        &["Instant"],
        &[],
    );
    assert_eq!(pets.abilities.len(), 1, "{:#?}", pets.abilities);
    let spell = &pets.abilities[0];
    assert!(matches!(&*spell.effect, Effect::Token { .. }), "{spell:#?}");
    let place = spell.sub_ability.as_deref().expect("placement");
    assert!(
        matches!(
            &*place.effect,
            Effect::PutChosenCounter {
                target: TargetFilter::LastCreated,
                target_condition: None,
                ..
            }
        ),
        "{place:#?}"
    );
    assert_eq!(place.target_choice_timing, TargetChoiceTiming::Resolution);
    assert!(
        matches!(
            place.repeat_for,
            Some(QuantityExpr::Ref {
                qty: QuantityRef::DistinctCounterKindsAmong { .. }
            })
        ),
        "{place:#?}"
    );
}

/// CR 601.2h + CR 608.2c: "for each Spirit sacrificed this way" after a printed
/// optional sacrifice cost reads the spell's own payment record, and the cost
/// is linked to that record; a resolving sacrifice keeps the tracked-set read.
#[test]
fn optional_sacrifice_cost_count_reads_the_payment_record() {
    use crate::types::ability::{
        AdditionalCost, AdditionalCostOrigin, AdditionalCostPaymentMeasure, QuantityExpr,
        QuantityRef,
    };
    let paid = QuantityRef::AdditionalCostPaymentCountFor {
        measure: AdditionalCostPaymentMeasure::ObjectsPaid,
        origin: AdditionalCostOrigin::Printed,
        origin_ordinal: Some(0),
    };
    let reads_paid = |q: &QuantityExpr| q.any_ref(&mut |leaf| *leaf == paid);
    let greed = parse(
        "As an additional cost to cast this spell, you may sacrifice any number of Spirits.\nTarget player loses 2 life plus 2 life for each Spirit sacrificed this way. You gain that much life.",
        "Devouring Greed",
        &[],
        &["Sorcery"],
        &["Arcane"],
    );
    let Effect::LoseLife { amount, .. } = greed.abilities[0].effect.as_ref() else {
        panic!("expected LoseLife, got {:?}", greed.abilities[0].effect);
    };
    assert!(reads_paid(amount), "{amount:?}");
    assert!(matches!(
        greed.additional_cost,
        Some(AdditionalCost::Optional {
            printed_additional_cost_ordinal: Some(0),
            ..
        })
    ));
    let rage = parse(
        "As an additional cost to cast this spell, you may sacrifice any number of Spirits.\nTarget creature gets +3/+0 until end of turn. For each Spirit sacrificed this way, that creature gets an additional +3/+0 until end of turn.",
        "Devouring Rage",
        &[],
        &["Instant"],
        &["Arcane"],
    );
    let repeat = rage.abilities[0]
        .sub_ability
        .as_ref()
        .and_then(|sub| sub.repeat_for.as_ref())
        .expect("the additional pump repeats");
    assert!(reads_paid(repeat), "{repeat:?}");
    // No printed sacrifice cost: the clause stays on the tracked set.
    let plain = parse(
        "Sacrifice any number of Spirits. You gain 2 life for each Spirit sacrificed this way.",
        "Probe",
        &[],
        &["Sorcery"],
        &[],
    );
    assert!(plain.additional_cost.is_none());
    let mut node = Some(&plain.abilities[0]);
    while let Some(current) = node {
        current
            .effect
            .for_each_quantity_expr(&mut |q| assert!(!reads_paid(q), "{q:?}"));
        node = current.sub_ability.as_deref();
    }
}

/// CR 603.4 + CR 305.6: "that player" in a phase trigger's domain
/// intervening-if binds to the scoped (active) player, like "that player has".
#[test]
fn mask_of_intolerance_domain_condition_reads_that_player() {
    use crate::types::ability::{
        Comparator, ControllerRef, QuantityExpr, QuantityRef, TriggerCondition,
    };
    let parsed = parse(
        "At the beginning of each player's upkeep, if there are four or more basic land types among lands that player controls, this artifact deals 3 damage to that player.",
        "Mask of Intolerance",
        &[],
        &["Artifact"],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(
        trigger.condition,
        Some(TriggerCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::BasicLandTypeCount {
                    controller: ControllerRef::ScopedPlayer,
                },
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 4 },
        })
    );
    let execute = trigger.execute.as_ref().expect("trigger body");
    assert!(matches!(
        execute.effect.as_ref(),
        Effect::DealDamage {
            target: TargetFilter::ScopedPlayer,
            ..
        }
    ));
}

/// CR 500.1 + CR 603.7a + CR 406.3: "at the beginning of the end step of
/// {that player's | your} next turn" is a delayed trigger in that player's
/// next turn, skipping the current one (Suppress, Kardum). Suppress's exile is
/// face down, even under the target-player subject wrapper.
#[test]
fn end_step_of_a_players_next_turn_is_a_delayed_trigger() {
    use crate::types::ability::{
        DelayedTriggerCondition, DelayedTriggerPlayerBinding, ExileConcealment, TurnGate,
    };
    use crate::types::phase::Phase;
    let suppress = parse(
        "Target player exiles all cards from their hand face down. At the beginning of the end step of that player's next turn, that player returns those cards to their hand.",
        "Suppress",
        &[],
        &["Sorcery"],
        &[],
    );
    let exile = suppress.abilities[0].sub_ability.as_deref().expect("exile");
    assert!(
        matches!(*exile.effect, Effect::ChangeZoneAll { .. }),
        "{exile:?}"
    );
    assert_eq!(exile.face_down_in_exile, ExileConcealment::FaceDown);
    let delayed = exile.sub_ability.as_deref().expect("delayed");
    let Effect::CreateDelayedTrigger { condition, .. } = &*delayed.effect else {
        panic!("{delayed:?}");
    };
    assert!(matches!(
        condition,
        DelayedTriggerCondition::AtNextPhaseForPlayer {
            phase: Phase::End,
            gate: TurnGate::AfterCreationTurn,
            binding: DelayedTriggerPlayerBinding::ParentTargetOwner,
            ..
        }
    ));
    let kardum = parse(
        "When Kardum dies, put all cards you own exiled with it into your hand. At the beginning of the end step of your next turn, discard those cards.",
        "Kardum, Patron of Flames",
        &[],
        &["Creature"],
        &["Demon"],
    );
    let text = format!("{:?}", kardum.triggers);
    assert!(!text.contains("Unimplemented"), "{text}");
    assert!(text.contains("AfterCreationTurn"), "{text}");
}

/// CR 603.7 + CR 601.2a: "When you cast it this turn, ..." after a
/// cast-permission instruction is a one-shot delayed trigger on the cast of
/// the card the permission named; "that card" in the body is the cast spell,
/// and the body keeps its own duration (Havengul Lich).
#[test]
fn when_you_cast_it_this_turn_is_a_delayed_cast_trigger() {
    use crate::types::ability::{DelayedTriggerCondition, Duration};
    use crate::types::triggers::TriggerMode;
    let lich = parse(
        "{1}: You may cast target creature card in a graveyard this turn. When you cast it this turn, this creature gains all activated abilities of that card until end of turn.",
        "Havengul Lich",
        &[],
        &["Creature"],
        &["Zombie", "Wizard"],
    );
    let delayed = lich.abilities[0].sub_ability.as_deref().expect("delayed");
    let Effect::CreateDelayedTrigger {
        condition, effect, ..
    } = &*delayed.effect
    else {
        panic!("{delayed:?}");
    };
    let DelayedTriggerCondition::WhenNextEvent { trigger, .. } = condition else {
        panic!("{condition:?}");
    };
    assert_eq!(trigger.mode, TriggerMode::SpellCast);
    assert_eq!(trigger.valid_card, Some(TargetFilter::ParentTarget));
    assert_eq!(trigger.valid_target, Some(TargetFilter::Controller));
    let Effect::GainActivatedAbilitiesOfTarget {
        target,
        recipient,
        duration,
        ..
    } = &*effect.effect
    else {
        panic!("{effect:?}");
    };
    assert_eq!(*target, TargetFilter::TriggeringSource);
    assert_eq!(*recipient, TargetFilter::SelfRef);
    assert_eq!(*duration, Some(Duration::UntilEndOfTurn));
}

/// CR 603.7c + CR 608.2c: a delayed trigger that watches the parent's target
/// ("When that creature leaves the battlefield this turn") keeps the printed
/// source in its body — "sacrifice this creature" is the source, not the
/// target (Kjeldoran Elite Guard, Heart Wolf). A pronoun in the same body
/// still names the watched object.
#[test]
fn parent_watching_delayed_body_keeps_this_creature() {
    use crate::types::ability::DelayedTriggerCondition;
    let body_target = |text: &str| {
        let card = parse(text, "Test Guard", &[], &["Creature"], &["Human"]);
        let delayed = card.abilities[0].sub_ability.as_deref().expect("delayed");
        let Effect::CreateDelayedTrigger {
            condition, effect, ..
        } = &*delayed.effect
        else {
            panic!("{delayed:?}");
        };
        assert!(
            matches!(
                condition,
                DelayedTriggerCondition::WhenLeavesPlayFiltered {
                    filter: TargetFilter::ParentTarget,
                    ..
                }
            ),
            "{condition:?}"
        );
        let Effect::Sacrifice { target, .. } = &*effect.effect else {
            panic!("{effect:?}");
        };
        target.clone()
    };
    assert_eq!(
        body_target("{T}: Target creature gets +2/+2 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat."),
        TargetFilter::SelfRef
    );
    assert_ne!(
        body_target("{T}: Target creature gets +2/+2 until end of turn. When that creature leaves the battlefield this turn, sacrifice it."),
        TargetFilter::SelfRef
    );
}

/// CR 506.2 + CR 802.2a + CR 602.1b: "only if defending player controls a/no
/// <type>" reads as "some defending player controls at least one / none"
/// (Arcum's Sleigh, Kjeldoran Guard).
#[test]
fn defending_player_activation_restriction_counts_defending_players() {
    use crate::types::ability::{
        ActivationRestriction, Comparator, ParsedCondition, PlayerFilter, PlayerRelation,
        QuantityExpr, QuantityRef,
    };
    let restriction = |text: &str| {
        let card = parse(text, "Test", &[], &["Artifact"], &[]);
        card.abilities[0]
            .activation_restrictions
            .iter()
            .find_map(|r| match r {
                ActivationRestriction::RequiresCondition {
                    condition: Some(ParsedCondition::QuantityComparison { lhs, .. }),
                } => Some(lhs.clone()),
                _ => None,
            })
            .expect("restriction")
    };
    let per_player = |lhs: QuantityExpr| match lhs {
        QuantityExpr::Ref {
            qty:
                QuantityRef::PlayerCount {
                    filter:
                        PlayerFilter::ControlsCount {
                            relation,
                            comparator,
                            count,
                            ..
                        },
                },
        } => (relation, comparator, *count),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        per_player(restriction("{2}, {T}: Target creature gains vigilance until end of turn. Activate only during combat and only if defending player controls a snow land.")),
        (
            PlayerRelation::Defending,
            Comparator::GE,
            QuantityExpr::Fixed { value: 1 }
        )
    );
    assert_eq!(
        per_player(restriction("{T}: Target creature gets +1/+1 until end of turn. Activate only during combat and only if defending player controls no snow lands.")),
        (
            PlayerRelation::Defending,
            Comparator::EQ,
            QuantityExpr::Fixed { value: 0 }
        )
    );
}

/// CR 509.1: "Activate only before blockers are declared" is a combat-window
/// activation restriction (Acidic Dagger), not an unrecognized clause.
#[test]
fn activate_only_before_blockers_are_declared_is_a_window() {
    use crate::types::ability::ActivationRestriction;
    let dagger = parse(
        "{4}, {T}: Whenever target creature deals combat damage to a non-Wall creature this turn, destroy that non-Wall creature. When the targeted creature leaves the battlefield this turn, sacrifice this artifact. Activate only before blockers are declared.",
        "Acidic Dagger",
        &[],
        &["Artifact"],
        &[],
    );
    assert_eq!(
        dagger.abilities[0].activation_restrictions,
        vec![ActivationRestriction::BeforeBlockersDeclared]
    );
    assert!(
        !format!("{dagger:?}").contains("Unimplemented"),
        "{dagger:?}"
    );
}

/// CR 510.1a: the base-form predicate "assign no combat damage" after a
/// causative "have" is the same transient grant (Cloak of Confusion).
#[test]
fn causative_have_assign_no_combat_damage_is_read() {
    use crate::types::statics::StaticMode;
    let cloak = parse(
        "Enchant creature you control\nWhenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.",
        "Cloak of Confusion",
        &[],
        &["Enchantment"],
        &["Aura"],
    );
    let execute = cloak.triggers[0].execute.as_deref().expect("execute");
    assert!(execute.optional);
    let Effect::GenericEffect {
        static_abilities, ..
    } = &*execute.effect
    else {
        panic!("{execute:?}");
    };
    assert_eq!(static_abilities[0].mode, StaticMode::AssignNoCombatDamage);
    assert_eq!(
        static_abilities[0].affected,
        Some(TargetFilter::TriggeringSource)
    );
    assert!(!format!("{cloak:?}").contains("Unimplemented"), "{cloak:?}");
}

/// CR 603.7b: "This turn, when <event>, <body>" is a multi-fire delayed trigger
/// for the turn (the stated duration lifts the "only once" default); the bare
/// "and" conjunct and an "If you do" sentence after the body's "you may" stay
/// inside the delayed body (Delif's Cube, Delif's Cone).
#[test]
fn this_turn_when_is_a_delayed_trigger_with_its_whole_body() {
    use crate::types::ability::DelayedTriggerCondition;
    let delayed_body = |text: &str, name: &str| {
        let card = parse(text, name, &[], &["Artifact"], &[]);
        assert!(!format!("{card:?}").contains("Unimplemented"), "{card:?}");
        let root = &card.abilities[0];
        let delayed = root.sub_ability.as_deref().expect("delayed");
        assert!(delayed.sub_ability.is_none(), "nothing runs at activation");
        let Effect::CreateDelayedTrigger {
            condition, effect, ..
        } = &*delayed.effect
        else {
            panic!("{delayed:?}");
        };
        let DelayedTriggerCondition::WheneverEvent { trigger, .. } = condition else {
            panic!("{condition:?}");
        };
        assert_eq!(trigger.valid_card, Some(TargetFilter::ParentTarget));
        (**effect).clone()
    };
    let cube = delayed_body(
        "{2}, {T}: This turn, when target creature you control attacks and isn't blocked, it assigns no combat damage this turn and you put a cube counter on this artifact.",
        "Delif's Cube",
    );
    assert!(
        matches!(*cube.effect, Effect::GenericEffect { .. }),
        "{cube:?}"
    );
    assert!(
        matches!(
            cube.sub_ability.as_deref().map(|s| &*s.effect),
            Some(Effect::PutCounter { .. })
        ),
        "{cube:?}"
    );
    let cone = delayed_body(
        "{T}, Sacrifice this artifact: This turn, when target creature you control attacks and isn't blocked, you may gain life equal to its power. If you do, it assigns no combat damage this turn.",
        "Delif's Cone",
    );
    assert!(cone.optional);
    assert!(matches!(*cone.effect, Effect::GainLife { .. }), "{cone:?}");
    assert!(
        matches!(
            cone.sub_ability.as_deref().map(|s| &*s.effect),
            Some(Effect::GenericEffect { .. })
        ),
        "{cone:?}"
    );
}

/// CR 115.7c: "change any targets of target <spell>" retargets any number of
/// the targeted spell's targets — the whole-set retarget (Sideswipe).
#[test]
fn change_any_targets_of_target_spell_is_a_whole_set_retarget() {
    use crate::types::game_state_kinds::RetargetScope;
    let card = parse(
        "You may change any targets of target Arcane spell.",
        "Sideswipe",
        &[],
        &["Instant"],
        &[],
    );
    let root = &card.abilities[0];
    assert!(root.optional, "{root:?}");
    let Effect::ChangeTargets {
        target,
        scope,
        forced_to,
        ..
    } = &*root.effect
    else {
        panic!("{root:?}");
    };
    assert_eq!(*scope, RetargetScope::All);
    assert!(forced_to.is_none());
    assert!(format!("{target:?}").contains("Arcane"), "{target:?}");
}

/// CR 201.2 + CR 608.2c: every mass slot of Moratorium Stone's list keeps its
/// name relation to the target card — the zone phrase before "with the same
/// name as that card" no longer hides it, and "with that name" binds to the
/// announced target instead of being dropped (which exiled every permanent).
#[test]
fn moratorium_stone_mass_slots_keep_the_target_name() {
    use crate::types::ability::FilterProp;
    let card = parse(
        "{2}, {T}: Exile target card from a graveyard.\n{2}{W}{B}, {T}, Sacrifice this artifact: Exile target nonland card from a graveyard, all other cards from graveyards with the same name as that card, and all permanents with that name.",
        "Moratorium Stone",
        &[],
        &["Artifact"],
        &[],
    );
    let root = &card.abilities[1];
    assert!(
        matches!(&*root.effect, Effect::ChangeZone { .. }),
        "{root:?}"
    );
    let mut slot = root.sub_ability.as_deref();
    let mut slots = 0;
    while let Some(def) = slot {
        let Effect::ChangeZoneAll {
            target: TargetFilter::Typed(tf),
            ..
        } = &*def.effect
        else {
            panic!("mass exile slot: {def:?}");
        };
        assert!(
            tf.properties.contains(&FilterProp::SameNameAsParentTarget),
            "{tf:?}"
        );
        slots += 1;
        slot = def.sub_ability.as_deref();
    }
    assert_eq!(slots, 2);
}

/// CR 201.2 + CR 608.2c: the same binding on the bare-"and" compound path.
#[test]
fn and_all_permanents_with_that_name_binds_the_target_name() {
    use crate::types::ability::FilterProp;
    let card = parse(
        "Destroy target artifact and all permanents with that name.",
        "Test",
        &[],
        &["Sorcery"],
        &[],
    );
    let sub = card.abilities[0].sub_ability.as_deref().expect("mass slot");
    let Effect::DestroyAll {
        target: TargetFilter::Typed(tf),
        ..
    } = &*sub.effect
    else {
        panic!("{sub:?}");
    };
    assert!(
        tf.properties.contains(&FilterProp::SameNameAsParentTarget),
        "{tf:?}"
    );
}

/// CR 201.2a + CR 109.2a: "with the same name as another card in their hand"
/// narrows a discard to the cards that share a name with another card of the
/// same (discarding player's) hand.
#[test]
fn discard_all_with_the_same_name_as_another_card_in_their_hand() {
    use crate::types::ability::{FilterProp, SharedQuality};
    let card = parse(
        "Target player reveals their hand. That player discards all nonland cards with the same name as another card in their hand.",
        "Hint of Insanity",
        &[],
        &["Sorcery"],
        &[],
    );
    let sub = card.abilities[0].sub_ability.as_deref().expect("discard");
    let Effect::Discard {
        filter: Some(TargetFilter::Typed(tf)),
        ..
    } = &*sub.effect
    else {
        panic!("{sub:?}");
    };
    let Some(FilterProp::SharesQuality {
        quality: SharedQuality::Name,
        reference: Some(reference),
        ..
    }) = tf.properties.first()
    else {
        panic!("{tf:?}");
    };
    let TargetFilter::Typed(reference) = &**reference else {
        panic!("{reference:?}");
    };
    assert!(reference.properties.contains(&FilterProp::Another));
    assert!(reference.properties.contains(&FilterProp::InZone {
        zone: crate::types::zones::Zone::Hand
    }));
}

/// CR 113.7 + CR 109.2: "activated ability from an artifact source" (and the
/// "from <type list> [source]" spellings) restricts the countered ability by
/// its source instead of being dropped into "any activated ability".
#[test]
fn counter_target_ability_from_a_typed_source_keeps_the_source_filter() {
    use crate::types::ability::FilterProp;
    fn source_filter(effect: &Effect) -> Option<TargetFilter> {
        let Effect::Counter { target, .. } = effect else {
            return None;
        };
        let TargetFilter::And { filters } = target else {
            return None;
        };
        filters.iter().find_map(|leg| match leg {
            TargetFilter::Typed(tf) => tf.properties.iter().find_map(|p| match p {
                FilterProp::AbilitySourceMatches { filter } => Some((**filter).clone()),
                _ => None,
            }),
            _ => None,
        })
    }
    for (text, name, types) in [
        (
            "Counter target activated ability from an artifact source. (Mana abilities can't be targeted.)",
            "Rust",
            &["Instant"][..],
        ),
        (
            "Counter target activated ability from an artifact, creature, enchantment, or land. That permanent's activated abilities can't be activated this turn. (Mana abilities can't be targeted.)\nDraw a card.",
            "Interdict",
            &["Instant"][..],
        ),
    ] {
        let card = parse(text, name, &[], types, &[]);
        let filter = source_filter(&card.abilities[0].effect)
            .unwrap_or_else(|| panic!("{name}: {:?}", card.abilities[0].effect));
        assert!(!matches!(filter, TargetFilter::Any), "{name}");
    }
    // Ouphe Vandals: the conjoined "destroy that artifact" names the source.
    let card = parse(
        "{G}, Sacrifice this creature: Counter target activated ability from an artifact source and destroy that artifact if it's on the battlefield. (Mana abilities can't be targeted.)",
        "Ouphe Vandals",
        &[],
        &["Creature"],
        &[],
    );
    let ability = &card.abilities[0];
    assert!(source_filter(&ability.effect).is_some(), "{ability:?}");
    assert!(
        matches!(
            &*ability.effect,
            Effect::Counter {
                source_rider: Some(crate::types::ability::CounterSourceRider::Destroy),
                ..
            }
        ),
        "{ability:?}"
    );
    assert!(ability.sub_ability.is_none(), "{ability:?}");
}

/// CR 105.2 + CR 608.2c: "if that permanent / it shares a color with the most
/// common color among all permanents or a color tied for most common" gates the
/// effect on the target's color (Barrin's Unmaking, Tsabo's Assassin).
#[test]
fn target_shares_most_common_color_condition() {
    use crate::types::ability::{AbilityCondition, FilterProp};
    for (text, name, types) in [
        (
            "Return target permanent to its owner's hand if that permanent shares a color with the most common color among all permanents or a color tied for most common.",
            "Barrin's Unmaking",
            &["Instant"][..],
        ),
        (
            "{T}: Destroy target creature if it shares a color with the most common color among all permanents or a color tied for most common. A creature destroyed this way can't be regenerated.",
            "Tsabo's Assassin",
            &["Creature"][..],
        ),
    ] {
        let card = parse(text, name, &[], types, &[]);
        let ability = &card.abilities[0];
        let Some(AbilityCondition::TargetMatchesFilter {
            filter: TargetFilter::Typed(tf),
            use_lki: false,
            ..
        }) = &ability.condition
        else {
            panic!("{name}: {:?}", ability.condition);
        };
        assert_eq!(
            tf.properties,
            vec![FilterProp::SharesColorWithMostCommonColor],
            "{name}"
        );
    }
}

/// CR 102.3 + CR 102.4: "each player on your team" is every player who is not
/// your opponent (only you outside a team game), and "each player who
/// discarded a card this way" reads the optional discard it fans out over
/// (Azra Bladeseeker).
#[test]
fn each_player_on_your_team_discard_then_draw() {
    use crate::types::ability::{PlayerFilter, PlayerRelation};
    use crate::types::event_kinds::PlayerActionKind;
    let card = parse(
        "When this creature enters, each player on your team may discard a card, then each player who discarded a card this way draws a card.",
        "Azra Bladeseeker",
        &[],
        &["Creature"],
        &[],
    );
    let execute = card.triggers[0].execute.as_deref().expect("execute");
    assert!(
        matches!(&*execute.effect, Effect::Discard { .. }),
        "{execute:?}"
    );
    assert!(execute.optional, "{execute:?}");
    assert_eq!(
        execute.player_scope,
        Some(PlayerFilter::AllExcept {
            exclude: Box::new(PlayerFilter::Opponent),
            relation: PlayerRelation::All,
        })
    );
    let draw = execute.sub_ability.as_deref().expect("draw");
    assert!(matches!(&*draw.effect, Effect::Draw { .. }), "{draw:?}");
    assert_eq!(
        draw.player_scope,
        Some(PlayerFilter::PerformedActionThisWay {
            relation: PlayerRelation::All,
            action: PlayerActionKind::Discard,
        })
    );
}

/// CR 608.2d: "gains A, B, or C" with no "your choice of" is a choice of one
/// keyword (an "and" list still grants all of them), and "<instruction> or
/// <subject> gains A, B, or C" splits at the first "or", the one between the
/// two instructions (Flowstone Sculpture, Nature's Blessing).
#[test]
fn bare_or_keyword_list_is_a_choice() {
    fn keyword_branches(effect: &Effect) -> Vec<String> {
        let Effect::ChooseOneOf { branches, .. } = effect else {
            panic!("expected a choice: {effect:?}");
        };
        branches
            .iter()
            .map(|b| b.description.clone().unwrap_or_default())
            .collect()
    }
    let card = parse(
        "{2}: This creature gains flying, first strike, or trample until end of turn.",
        "Test Choice",
        &[],
        &["Creature"],
        &[],
    );
    assert_eq!(keyword_branches(&card.abilities[0].effect).len(), 3);

    let card = parse(
        "{2}: This creature gains flying and first strike until end of turn.",
        "Test Conjunction",
        &[],
        &["Creature"],
        &[],
    );
    assert!(
        !matches!(&*card.abilities[0].effect, Effect::ChooseOneOf { .. }),
        "{:?}",
        card.abilities[0].effect
    );

    let card = parse(
        "{2}, Discard a card: Put a +1/+1 counter on this creature or this creature gains flying, first strike, or trample. (This effect lasts indefinitely.)",
        "Flowstone Sculpture",
        &[],
        &["Artifact", "Creature"],
        &[],
    );
    let Effect::ChooseOneOf { branches, .. } = &*card.abilities[0].effect else {
        panic!("{:?}", card.abilities[0].effect);
    };
    assert_eq!(branches.len(), 2);
    assert!(matches!(&*branches[0].effect, Effect::PutCounter { .. }));
    assert_eq!(keyword_branches(&branches[1].effect).len(), 3);

    // CR 601.2c: Nature's Blessing announces "target creature" before the
    // branch is chosen; both branches act on that target.
    let card = parse(
        "{G}{W}, Discard a card: Put a +1/+1 counter on target creature or that creature gains banding, first strike, or trample.",
        "Nature's Blessing",
        &[],
        &["Enchantment"],
        &[],
    );
    let ability = &card.abilities[0];
    let Effect::TargetOnly {
        target: TargetFilter::Typed(_),
    } = &*ability.effect
    else {
        panic!("{:?}", ability.effect);
    };
    let choice = ability.sub_ability.as_deref().expect("choice");
    let Effect::ChooseOneOf { branches, .. } = &*choice.effect else {
        panic!("{:?}", choice.effect);
    };
    assert!(matches!(
        &*branches[0].effect,
        Effect::PutCounter {
            target: TargetFilter::ParentTarget,
            ..
        }
    ));
    assert_eq!(keyword_branches(&branches[1].effect).len(), 3);
}

/// CR 120.1 + CR 608.2c: "and N additional damage to <recipients>" is the
/// same damage continuation as "and N damage to <recipients>" (Tropical
/// Storm).
#[test]
fn additional_damage_continuation_keeps_its_recipients() {
    use crate::types::ability::{FilterProp, QuantityExpr};
    use crate::types::mana::ManaColor;
    let card = parse(
        "Tropical Storm deals X damage to each creature with flying and 1 additional damage to each blue creature.",
        "Tropical Storm",
        &[],
        &["Sorcery"],
        &[],
    );
    let ability = &card.abilities[0];
    assert!(
        matches!(&*ability.effect, Effect::DamageAll { .. }),
        "{:?}",
        ability.effect
    );
    let second = ability.sub_ability.as_deref().expect("second segment");
    let Effect::DamageAll { amount, target, .. } = &*second.effect else {
        panic!("{:?}", second.effect);
    };
    assert_eq!(*amount, QuantityExpr::Fixed { value: 1 });
    let TargetFilter::Typed(filter) = target else {
        panic!("{target:?}");
    };
    assert!(filter.properties.contains(&FilterProp::HasColor {
        color: ManaColor::Blue
    }));
}

/// CR 404.2 + CR 115.1 + CR 608.2c: "the top card of target player's
/// graveyard" binds the targeted player as the pile's owner, and "if the top
/// card of <owner> graveyard is a <type> card, put that card …" gates on that
/// card's type and moves that same card (Guiding Spirit).
#[test]
fn graveyard_top_card_type_gate_moves_that_card() {
    use crate::types::ability::{
        AbilityCondition, ControllerRef, FilterProp, QuantityExpr, QuantityRef,
    };
    let card = parse(
        "{T}: If the top card of target player's graveyard is a creature card, put that card on top of that player's library.",
        "Guiding Spirit",
        &[],
        &["Creature"],
        &[],
    );
    let ability = &card.abilities[0];
    let Effect::PutAtLibraryPosition {
        target: TargetFilter::Typed(moved),
        ..
    } = &*ability.effect
    else {
        panic!("{:?}", ability.effect);
    };
    assert!(moved.properties.contains(&FilterProp::Owned {
        controller: ControllerRef::TargetPlayer
    }));
    assert!(moved
        .properties
        .iter()
        .any(|p| matches!(p, FilterProp::TopOfGraveyard { .. })));
    assert!(moved.type_filters.is_empty(), "moves the top card itself");
    let Some(AbilityCondition::QuantityCheck {
        lhs:
            QuantityExpr::Ref {
                qty:
                    QuantityRef::ObjectCount {
                        filter: TargetFilter::Typed(gate),
                    },
            },
        ..
    }) = &ability.condition
    else {
        panic!("{:?}", ability.condition);
    };
    assert_eq!(
        gate.type_filters,
        vec![crate::types::ability::TypeFilter::Creature]
    );
    assert_eq!(gate.properties, moved.properties);
}

/// CR 115.7a: "The new target must be a <player | type>." after a
/// change-the-target effect narrows the new target (Rebound, Silver Wyvern);
/// a restriction tied to a controller is not read as a bare kind.
#[test]
fn new_target_must_be_restricts_the_retarget() {
    let new_target_of = |text: &str, types: &str| {
        let card = parse(text, "X", &[], &[types], &[]);
        let ability = card.abilities.last().expect("ability");
        match &*ability.effect {
            Effect::ChangeTargets {
                forced_to: None,
                new_target,
                ..
            } => new_target.clone(),
            other => panic!("{text}: {other:?}"),
        }
    };
    assert_eq!(
        new_target_of(
            "Change the target of target spell that targets only a player. The new target must be a player.",
            "Instant",
        ),
        Some(TargetFilter::Player)
    );
    let Some(TargetFilter::Typed(creature)) = new_target_of(
        "Flying\n{U}: Change the target of target spell or ability that targets only this creature. The new target must be a creature.",
        "Creature",
    ) else {
        panic!("creature restriction");
    };
    assert_eq!(
        creature.type_filters,
        vec![crate::types::ability::TypeFilter::Creature]
    );
    assert!(creature.controller.is_none() && creature.properties.is_empty());
    let card = parse(
        "Change the target of target spell that targets only a player. The new target must be a creature you control.",
        "X",
        &[],
        &["Instant"],
        &[],
    );
    assert!(
        !matches!(
            &*card.abilities[0].effect,
            Effect::ChangeTargets {
                new_target: Some(_),
                ..
            }
        ),
        "{:?}",
        card.abilities[0]
    );
}

/// CR 613.4b + CR 107.3c: "X/X" in a base-P/T set reads the "where X is"
/// definition (Unruly Krasis), and a single-axis set takes a bare number or
/// quantity expression (Arni Brokenbrow: "1 plus the greatest power among
/// other creatures you control").
#[test]
fn base_pt_set_reads_x_and_single_axis_values() {
    use crate::types::ability::{ContinuousModification, QuantityExpr, QuantityRef};
    let mods_of = |effect: &Effect| -> Vec<ContinuousModification> {
        let Effect::GenericEffect {
            static_abilities, ..
        } = effect
        else {
            panic!("{effect:?}");
        };
        static_abilities[0].modifications.clone()
    };
    let krasis = parse(
        "Whenever this creature attacks, you may have the base power and toughness of another target creature you control become X/X until end of turn, where X is this creature's power.",
        "Unruly Krasis",
        &[],
        &["Creature"],
        &[],
    );
    let execute = krasis.triggers[0].execute.as_deref().expect("execute");
    let mods = mods_of(&execute.effect);
    assert_eq!(mods.len(), 2, "{mods:?}");
    for m in &mods {
        let (ContinuousModification::SetPowerDynamic { value }
        | ContinuousModification::SetToughnessDynamic { value }) = m
        else {
            panic!("{m:?}");
        };
        assert!(
            matches!(
                value,
                QuantityExpr::Ref {
                    qty: QuantityRef::Power { .. }
                }
            ),
            "{value:?}"
        );
    }
    let arni = parse(
        "Boast — {1}: You may have Arni's base power become 1 plus the greatest power among other creatures you control until end of turn. (Activate only if this creature attacked this turn and only once each turn.)",
        "Arni Brokenbrow",
        &[],
        &["Legendary", "Creature"],
        &[],
    );
    let mods = mods_of(&arni.abilities[0].effect);
    assert!(
        matches!(
            mods.as_slice(),
            [ContinuousModification::SetPowerDynamic {
                value: QuantityExpr::Offset { offset: 1, .. }
            }]
        ),
        "{mods:?}"
    );
    let fixed = parse(
        "{1}: This creature's base toughness becomes 5 until end of turn.",
        "X",
        &[],
        &["Creature"],
        &[],
    );
    assert_eq!(
        mods_of(&fixed.abilities[0].effect),
        vec![ContinuousModification::SetToughness { value: 5 }]
    );
}

/// CR 601.2i + CR 603.4: "if it was the second spell you cast this turn" is a
/// cast-provenance intervening-if with an ordinal (Codespell Cleric).
#[test]
fn was_the_nth_spell_you_cast_is_an_ordinal_was_cast() {
    use crate::types::ability::{ControllerRef, TriggerCondition};
    let parsed = parse(
        "When this creature enters, if it was the second spell you cast this turn, put a +1/+1 counter on target creature.",
        "Codespell Cleric",
        &[],
        &["Creature"],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(
        trigger.condition,
        Some(TriggerCondition::WasCast {
            zone: None,
            controller: Some(ControllerRef::You),
            owner: None,
            nth_spell_this_turn: Some(2),
        })
    );
    let execute = trigger.execute.as_deref().expect("execute");
    assert!(
        matches!(*execute.effect, Effect::PutCounter { .. }),
        "{:?}",
        execute.effect
    );
}

/// CR 614.1c + CR 702.33d: "As ~ enters, if it was kicked, mill N cards" is
/// the as-enters mill replacement, gated on the kicker payment.
#[test]
fn as_enters_mill_accepts_a_kicker_gate() {
    use crate::types::ability::ReplacementCondition;
    let parsed = parse(
        "As this creature enters, if it was kicked, mill four cards.",
        "Monstrous War-Leech",
        &[],
        &["Creature"],
        &[],
    );
    let replacement = &parsed.replacements[0];
    let execute = replacement.execute.as_deref().expect("execute");
    assert!(
        matches!(*execute.effect, Effect::Mill { .. }),
        "{:?}",
        execute.effect
    );
    assert!(execute.condition.is_none(), "{:?}", execute.condition);
    assert_eq!(
        replacement.condition,
        Some(ReplacementCondition::CastViaKicker {
            variant: None,
            kicker_cost: None,
        })
    );
}

/// CR 115.10 + CR 608.2c + CR 608.2f: inside a "for each player" fan-out,
/// "deals N damage to that player and each creature that player controls" is
/// one simultaneous damage action whose player audience is the iterated player
/// and whose creatures are that player's, with the amount suffix too.
#[test]
fn per_player_sweep_damages_the_iterated_player_and_their_creatures() {
    use crate::types::ability::{ControllerRef, PlayerFilter};
    for text in [
        "For each player, ~ deals 2 damage to that player and each creature that player controls.",
        "For each player, ~ deals damage to that player and each creature that player controls equal to the number of creatures they control.",
    ] {
        let parsed = parse(text, "Incite Rebellion", &[], &["Sorcery"], &[]);
        let ability = &parsed.abilities[0];
        assert_eq!(ability.player_scope, Some(PlayerFilter::All), "{ability:?}");
        let Effect::DamageAll {
            target: TargetFilter::Typed(creatures),
            player_filter,
            ..
        } = &*ability.effect
        else {
            panic!("{text}: {:?}", ability.effect);
        };
        assert_eq!(player_filter, &Some(PlayerFilter::ScopedPlayer));
        assert_eq!(creatures.controller, Some(ControllerRef::ScopedPlayer));
        assert!(ability.sub_ability.is_none(), "{ability:?}");
    }
}

/// CR 608.2c + CR 115.1: after an instruction that declared exactly one object
/// target, a bare "with lesser power" compares against that target's power,
/// reading its announced slot, and "another" contrasts with that target rather
/// than with the ability source (Kamiz, Obscura Oculus). The chosen creature is
/// what "that creature" then names.
#[test]
fn lesser_power_after_a_declared_target_compares_with_that_target() {
    use crate::types::ability::{
        Comparator, FilterProp, ObjectScope, PowerTargetSlot, PtStat, QuantityExpr, QuantityRef,
    };
    let parsed = parse(
        "Whenever you attack, target attacking creature can't be blocked this turn. It connives. Then choose another attacking creature with lesser power. That creature gains double strike until end of turn.",
        "Kamiz, Obscura Oculus",
        &[],
        &["Creature"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let connive = execute.sub_ability.as_deref().expect("connive");
    let choose = connive.sub_ability.as_deref().expect("choose");
    let Effect::ChooseObjectsIntoTrackedSet {
        filter: TargetFilter::Typed(filter),
        ..
    } = &*choose.effect
    else {
        panic!("{:?}", choose.effect);
    };
    assert!(filter.properties.contains(&FilterProp::PtComparison {
        stat: PtStat::Power,
        scope: crate::types::ability::PtValueScope::Current,
        comparator: Comparator::LT,
        value: QuantityExpr::Ref {
            qty: QuantityRef::Power {
                scope: ObjectScope::Target,
                target_slot: PowerTargetSlot::ReadsAnnounced,
            },
        },
    }));
    assert!(filter.properties.contains(&FilterProp::DistinctFrom {
        reference: Box::new(TargetFilter::ParentTarget),
    }));
    assert!(!filter.properties.contains(&FilterProp::Another));
    let grant = choose.sub_ability.as_deref().expect("double strike");
    let Effect::GenericEffect { target, .. } = &*grant.effect else {
        panic!("{:?}", grant.effect);
    };
    assert!(
        matches!(target, Some(TargetFilter::TrackedSet { .. })),
        "{target:?}"
    );
}

/// CR 608.2c + CR 608.2d: "for each different <quality> among <objects>, choose
/// a <object> with that <quality>" is one choice of one object per distinct
/// value, and "not chosen this way" reads its complement.
#[test]
fn one_object_per_distinct_quality_is_one_choice() {
    use crate::types::ability::{
        FilterProp, ObjectSelectionCardinality, SharedQuality, TypeFilter,
    };
    use crate::types::identifiers::TrackedSetId;
    let parsed = parse(
        "For each different power among creatures on the battlefield, choose a creature with that power. Destroy each creature not chosen this way.",
        "Celestial Judgment",
        &[],
        &["Sorcery"],
        &[],
    );
    let spell = &parsed.abilities[0];
    assert!(spell.repeat_for.is_none(), "{:?}", spell.repeat_for);
    let Effect::ChooseObjectsIntoTrackedSet {
        filter: TargetFilter::Typed(filter),
        cardinality,
        ..
    } = &*spell.effect
    else {
        panic!("{:?}", spell.effect);
    };
    assert_eq!(
        *cardinality,
        Some(ObjectSelectionCardinality::OnePerDistinct {
            quality: SharedQuality::Power
        })
    );
    assert_eq!(filter.type_filters, vec![TypeFilter::Creature]);
    let destroy = spell.sub_ability.as_deref().expect("destroy");
    let Effect::DestroyAll {
        target: TargetFilter::Typed(swept),
        ..
    } = &*destroy.effect
    else {
        panic!("{:?}", destroy.effect);
    };
    assert!(swept.properties.contains(&FilterProp::Not {
        prop: Box::new(FilterProp::InTrackedSet {
            id: TrackedSetId(0)
        }),
    }));

    // A quality the counted population does not name stays a gap.
    let mismatched = parse(
        "For each different power among creatures on the battlefield, choose a creature with that toughness. Destroy each creature not chosen this way.",
        "Test Card",
        &[],
        &["Sorcery"],
        &[],
    );
    assert!(!matches!(
        &*mismatched.abilities[0].effect,
        Effect::ChooseObjectsIntoTrackedSet { .. }
    ));
}

/// CR 608.2c + CR 201.5: "other than that creature or ~" excludes the clause's
/// object antecedent and the source — in a sacrifice (Saw) and in a control
/// condition's count (Sorin, Ravenous Neonate's −6).
#[test]
fn other_than_that_creature_or_source_excludes_both() {
    use crate::types::ability::{AbilityCondition, FilterProp, QuantityExpr, QuantityRef};
    let saw = parse(
        "Whenever equipped creature attacks, you may sacrifice a permanent other than that creature or this Equipment. If you do, draw a card.",
        "Saw",
        &[],
        &["Artifact"],
        &["Equipment"],
    );
    let execute = saw.triggers[0].execute.as_deref().expect("execute");
    let Effect::Sacrifice {
        target: TargetFilter::Typed(sacrificed),
        ..
    } = &*execute.effect
    else {
        panic!("{:?}", execute.effect);
    };
    assert!(sacrificed.properties.contains(&FilterProp::DistinctFrom {
        reference: Box::new(TargetFilter::TriggeringSource),
    }));
    assert!(sacrificed.properties.contains(&FilterProp::Another));

    let sorin = parse(
        "[−6]: Gain control of target creature. It becomes a Vampire in addition to its other types. Put a lifelink counter on it if you control a white permanent other than that creature or Sorin.",
        "Sorin, Ravenous Neonate",
        &[],
        &["Planeswalker"],
        &["Sorin"],
    );
    let vampire = sorin.abilities[0].sub_ability.as_deref().expect("vampire");
    let counter = vampire.sub_ability.as_deref().expect("counter");
    assert!(
        matches!(&*counter.effect, Effect::PutCounter { .. }),
        "{:?}",
        counter.effect
    );
    let Some(AbilityCondition::QuantityCheck {
        lhs:
            QuantityExpr::Ref {
                qty:
                    QuantityRef::ObjectCount {
                        filter: TargetFilter::Typed(counted),
                    },
            },
        ..
    }) = &counter.condition
    else {
        panic!("{:?}", counter.condition);
    };
    assert!(counted.properties.contains(&FilterProp::DistinctFrom {
        reference: Box::new(TargetFilter::ParentTarget),
    }));
    assert!(counted.properties.contains(&FilterProp::Another));
}

/// CR 107.1c + CR 608.2c: "As many times as you choose, <instruction>" repeats
/// that sentence alone, the controller deciding before every run; the next
/// sentence stays outside the loop and reads every run's exiled cards.
#[test]
fn as_many_times_as_you_choose_loops_its_own_sentence() {
    use crate::types::ability::{
        AbilityCondition, CardTypeSetSource, CastFromZoneDriver, QuantityExpr, QuantityRef,
        RepeatContinuation, ResolutionCastPool, SubAbilityLink,
    };
    let parsed = parse(
        "Shuffle your library. As many times as you choose, you may exile the top card of your library. If the total mana value of the cards exiled this way is 13 or less, you may cast any number of spells from among those cards without paying their mana costs.",
        "Dance with Calamity",
        &[],
        &["Sorcery"],
        &[],
    );
    let shuffle = &parsed.abilities[0];
    assert!(
        matches!(&*shuffle.effect, Effect::Shuffle { .. }),
        "{:?}",
        shuffle.effect
    );
    assert!(shuffle.repeat_until.is_none());
    let exile = shuffle.sub_ability.as_deref().expect("exile");
    assert!(
        matches!(&*exile.effect, Effect::ExileTop { .. }),
        "{:?}",
        exile.effect
    );
    assert_eq!(
        exile.repeat_until,
        Some(RepeatContinuation::AsManyTimesAsChosen)
    );
    let cast = exile.sub_ability.as_deref().expect("cast");
    assert!(
        matches!(&*cast.effect, Effect::CastFromZone { .. }),
        "{:?}",
        cast.effect
    );
    assert_eq!(cast.sub_link, SubAbilityLink::SequentialSibling);
    let Effect::CastFromZone {
        driver: CastFromZoneDriver::ResolutionWindow { bounds },
        ..
    } = &*cast.effect
    else {
        panic!("{:?}", cast.effect);
    };
    assert_eq!(bounds.pool, ResolutionCastPool::SourceLinked);
    let Some(AbilityCondition::QuantityCheck {
        lhs:
            QuantityExpr::Ref {
                qty: QuantityRef::PropertyAggregate(aggregate),
            },
        ..
    }) = &cast.condition
    else {
        panic!("{:?}", cast.condition);
    };
    assert_eq!(aggregate.source(), &CardTypeSetSource::ExiledBySource);
}

/// CR 604.1 + CR 607.2e + CR 108.2: Bell Borca, Spectral Sergeant — the noting
/// static notes the mana value of each card (not token) put into exile, and
/// its linked power CDA reads the greatest number noted for it this turn.
#[test]
fn bell_borca_notes_exiled_mana_values_and_reads_the_greatest() {
    use crate::types::ability::{
        AggregateFunction, FilterProp, ObjectProperty, QuantityRef, TypeFilter,
    };
    use crate::types::statics::StaticMode;
    use crate::types::zones::Zone;
    let bell = parse(
        "Note the mana value of each card as it's put into exile.\nBell Borca's power is equal to the greatest number noted for it this turn.\nAt the beginning of your upkeep, exile the top card of your library. You may play that card this turn.",
        "Bell Borca, Spectral Sergeant",
        &[],
        &["Legendary", "Creature"],
        &["Spirit", "Soldier"],
    );
    assert!(
        bell.abilities
            .iter()
            .all(|ability| !matches!(*ability.effect, Effect::Unimplemented { .. })),
        "{:#?}",
        bell.abilities
    );
    let note = bell
        .statics
        .iter()
        .find(|def| matches!(def.mode, StaticMode::NoteAsPutInto { .. }))
        .expect("the noting static");
    assert_eq!(
        note.mode,
        StaticMode::NoteAsPutInto {
            zone: Zone::Exile,
            property: ObjectProperty::ManaValue,
        }
    );
    let Some(TargetFilter::Typed(noted)) = &note.affected else {
        panic!("the noted objects: {:?}", note.affected);
    };
    assert_eq!(noted.type_filters, vec![TypeFilter::Card]);
    assert!(noted.properties.contains(&FilterProp::NonToken));
    let reads_notes = format!("{:?}", bell.statics);
    assert!(
        reads_notes.contains(&format!(
            "{:?}",
            QuantityRef::NotedForSource {
                selection: crate::types::ability::NotedSelection::ThisTurn {
                    function: AggregateFunction::Max,
                },
            }
        )),
        "{reads_notes}"
    );
    assert_eq!(bell.triggers.len(), 1);
}

/// CR 701.15b + CR 701.16a: Serene Sleuth — the combat trigger investigates for
/// each goaded creature you control, then ends the goad of each creature you
/// control (a population, not a target).
#[test]
fn serene_sleuth_ends_the_goad_of_each_creature_you_control() {
    use crate::types::ability::{ControllerRef, EffectScope, TypeFilter};
    let sleuth = parse(
        "When this creature enters, investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nAt the beginning of combat on your turn, investigate for each goaded creature you control. Then each creature you control is no longer goaded.",
        "Serene Sleuth",
        &[],
        &["Creature"],
        &["Human", "Detective"],
    );
    assert_eq!(sleuth.triggers.len(), 2, "{:#?}", sleuth.triggers);
    let combat = sleuth.triggers[1]
        .execute
        .as_ref()
        .expect("the combat trigger's ability");
    let ungoad = combat
        .sub_ability
        .as_ref()
        .expect("the 'then' clause chains after the investigate");
    let Effect::Ungoad { target, scope } = &*ungoad.effect else {
        panic!("expected Ungoad, got {:?}", ungoad.effect);
    };
    assert_eq!(*scope, EffectScope::All);
    let TargetFilter::Typed(typed) = target else {
        panic!("a typed population: {target:?}");
    };
    assert_eq!(typed.type_filters, vec![TypeFilter::Creature]);
    assert_eq!(typed.controller, Some(ControllerRef::You));
    assert!(
        !format!("{sleuth:?}").contains("Unimplemented"),
        "{sleuth:#?}"
    );
}

/// CR 701.15b: the un-designation clause covers anaphoric and self subjects too.
#[test]
fn no_longer_goaded_reads_each_subject_shape() {
    use crate::types::ability::EffectScope;
    let effect = |text: &str| {
        let sleuth = parse(
            &format!("When this creature enters, {text}"),
            "Test Card",
            &[],
            &["Creature"],
            &[],
        );
        let trigger = sleuth.triggers.first().expect("one trigger");
        let execute = trigger.execute.as_ref().expect("an ability");
        (*execute.effect).clone()
    };
    assert_eq!(
        effect("~ is no longer goaded."),
        Effect::Ungoad {
            target: TargetFilter::SelfRef,
            scope: EffectScope::Single,
        }
    );
    assert!(matches!(
        effect("all creatures are no longer goaded."),
        Effect::Ungoad {
            scope: EffectScope::All,
            ..
        }
    ));
    assert!(matches!(
        effect("all suspected creatures are no longer suspected."),
        Effect::Unsuspect {
            scope: EffectScope::All,
            ..
        }
    ));
}

/// CR 603.2 + CR 609.1: Hero of Bretagard / Ranar — one batched exile trigger
/// with two zone-change shapes: a card you own exiled from your hand (any
/// cause), or a permanent exiled from the battlefield by a resolving spell or
/// ability you control.
#[test]
fn hand_exile_or_caused_battlefield_exile_is_one_disjunctive_batched_trigger() {
    use crate::types::ability::{
        ControllerRef, FilterProp, OriginConstraint, QuantityExpr, QuantityRef, TypeFilter,
        ZoneChangeClause,
    };
    use crate::types::keywords::Keyword;
    use crate::types::triggers::TriggerMode;
    use crate::types::zones::Zone;
    let hero = parse(
        "Whenever one or more cards are put into exile from your hand or a spell or ability you control exiles one or more permanents from the battlefield, put that many +1/+1 counters on this creature.\nAs long as this creature has five or more counters on it, it has flying and is an Angel in addition to its other types.\nAs long as this creature has ten or more counters on it, it has indestructible and is a God in addition to its other types.",
        "Hero of Bretagard",
        &[],
        &["Creature"],
        &["Human", "Warrior"],
    );
    assert_eq!(hero.triggers.len(), 1, "{:#?}", hero.triggers);
    let trigger = &hero.triggers[0];
    assert_eq!(trigger.mode, TriggerMode::ChangesZoneAll);
    assert!(trigger.batched);
    let [hand, battlefield]: &[ZoneChangeClause; 2] = trigger
        .zone_change_clauses
        .as_slice()
        .try_into()
        .expect("two clauses");
    assert_eq!(hand.origin, OriginConstraint::Equals(Zone::Hand));
    assert_eq!(hand.destination, Some(Zone::Exile));
    assert_eq!(hand.caused_by, None);
    let Some(TargetFilter::Typed(owned)) = &hand.valid_card else {
        panic!("a card you own: {:?}", hand.valid_card);
    };
    assert!(owned.type_filters.contains(&TypeFilter::Card));
    assert!(owned.properties.contains(&FilterProp::Owned {
        controller: ControllerRef::You
    }));
    assert_eq!(
        battlefield.origin,
        OriginConstraint::Equals(Zone::Battlefield)
    );
    assert_eq!(battlefield.destination, Some(Zone::Exile));
    assert_eq!(battlefield.caused_by, Some(ControllerRef::You));
    let Some(TargetFilter::Typed(permanent)) = &battlefield.valid_card else {
        panic!("permanents: {:?}", battlefield.valid_card);
    };
    assert_eq!(permanent.type_filters, vec![TypeFilter::Permanent]);
    assert!(
        !format!("{hero:?}").contains("Unimplemented") && !format!("{hero:?}").contains("Unknown"),
        "{hero:#?}"
    );
    let Some(execute) = &trigger.execute else {
        panic!("an effect");
    };
    assert!(matches!(
        &*execute.effect,
        Effect::PutCounter {
            count: QuantityExpr::Ref {
                qty: QuantityRef::EventContextAmount
            },
            ..
        }
    ));

    let ranar = parse(
        "Flying, vigilance\nThe first card you foretell each turn costs {0} to foretell.\nWhenever one or more cards are put into exile from your hand or a spell or ability you control exiles one or more permanents from the battlefield, create a 1/1 white Spirit creature token with flying.",
        "Ranar the Ever-Watchful",
        &[Keyword::Flying, Keyword::Vigilance],
        &["Creature"],
        &["Spirit", "Warrior"],
    );
    let ranar_trigger = ranar
        .triggers
        .iter()
        .find(|t| t.mode == TriggerMode::ChangesZoneAll)
        .expect("the exile trigger");
    assert_eq!(
        ranar_trigger.zone_change_clauses,
        trigger.zone_change_clauses
    );
}

/// CR 603.2 + CR 609.1 + CR 108.3: "a spell or ability [player] controls causes
/// [subject] to be [put into <zone> from <zone> | exiled from <zone>]" — one
/// caused zone-change clause; "one or more" is batched.
#[test]
fn caused_zone_change_triggers_read_cause_owner_and_zones() {
    use crate::types::ability::{ControllerRef, FilterProp, OriginConstraint, TypeFilter};
    use crate::types::triggers::TriggerMode;
    use crate::types::zones::Zone;
    let sacred = parse(
        "Whenever a spell or ability an opponent controls causes a land to be put into your graveyard from the battlefield, return that card to the battlefield.",
        "Sacred Ground",
        &[],
        &["Enchantment"],
        &[],
    );
    let trigger = &sacred.triggers[0];
    assert_eq!(trigger.mode, TriggerMode::ChangesZone);
    assert!(!trigger.batched);
    let [clause] = trigger.zone_change_clauses.as_slice() else {
        panic!("one clause: {:#?}", trigger.zone_change_clauses);
    };
    assert_eq!(clause.origin, OriginConstraint::Equals(Zone::Battlefield));
    assert_eq!(clause.destination, Some(Zone::Graveyard));
    assert_eq!(clause.caused_by, Some(ControllerRef::Opponent));
    let Some(TargetFilter::Typed(land)) = &clause.valid_card else {
        panic!("{:?}", clause.valid_card);
    };
    assert_eq!(land.type_filters, vec![TypeFilter::Land]);
    assert!(land.properties.contains(&FilterProp::Owned {
        controller: ControllerRef::You
    }));
    assert!(!format!("{sacred:?}").contains("Unknown"), "{sacred:#?}");

    let jester = parse(
        "Whenever The Madcap Jester attacks, each opponent exiles the top card of their library.\nWhenever a spell or ability you control causes one or more cards to be exiled from an opponent's library, you may play those cards until the end of your next turn. Mana of any type can be spent to cast spells this way.",
        "The Madcap Jester",
        &[],
        &["Creature"],
        &["Human", "Rogue"],
    );
    let exiled = jester
        .triggers
        .iter()
        .find(|t| t.mode == TriggerMode::ChangesZoneAll)
        .expect("the batched exile trigger");
    assert!(exiled.batched);
    let [clause] = exiled.zone_change_clauses.as_slice() else {
        panic!("one clause: {:#?}", exiled.zone_change_clauses);
    };
    assert_eq!(clause.origin, OriginConstraint::Equals(Zone::Library));
    assert_eq!(clause.destination, Some(Zone::Exile));
    assert_eq!(clause.caused_by, Some(ControllerRef::You));
    let Some(TargetFilter::Typed(card)) = &clause.valid_card else {
        panic!("{:?}", clause.valid_card);
    };
    assert!(card.properties.contains(&FilterProp::Owned {
        controller: ControllerRef::Opponent
    }));
    // CR 603.2c + CR 608.2c: "those cards" names the batch the trigger saw.
    match exiled
        .execute
        .as_deref()
        .map(|execute| execute.effect.as_ref())
    {
        Some(Effect::GrantCastingPermission {
            target: TargetFilter::Typed(filter),
            ..
        }) => assert_eq!(filter.properties, vec![FilterProp::TriggerBatchMember]),
        other => panic!("permission over the batch, got {other:?}"),
    }
    assert!(!format!("{jester:?}").contains("Unknown"), "{jester:#?}");
}

/// CR 702.85a + CR 601.2f: Smoldering Stagecoach's attack trigger grants
/// cascade twice — once to the next instant spell, once to the next sorcery
/// spell — as two independent one-shot grants.
#[test]
fn next_instant_and_next_sorcery_each_have_cascade_are_two_grants() {
    use crate::types::game_state_kinds::NextSpellModifier;
    use crate::types::keywords::Keyword;
    let def = parse(
        "Smoldering Stagecoach's power is equal to the number of instant and sorcery cards in your graveyard.\nWhenever this Vehicle attacks, the next instant spell and the next sorcery spell you cast this turn each have cascade.\nCrew 2",
        "Smoldering Stagecoach",
        &[Keyword::Crew {
            power: 2,
            once_per_turn: None,
        }],
        &["Artifact"],
        &["Vehicle"],
    );
    let execute = def.triggers[0].execute.as_deref().expect("attack trigger");
    let grant = |effect: &Effect| match effect {
        Effect::GrantNextSpellAbility {
            modifier: NextSpellModifier::HasKeyword { keyword },
            spell_filter: Some(TargetFilter::Typed(filter)),
            ..
        } => (keyword.clone(), filter.type_filters.clone()),
        other => panic!("next-spell grant, got {other:?}"),
    };
    let sub = execute.sub_ability.as_deref().expect("second grant");
    assert_eq!(
        grant(&execute.effect),
        (
            Keyword::Cascade,
            vec![crate::types::ability::TypeFilter::Instant]
        )
    );
    assert_eq!(
        grant(&sub.effect),
        (
            Keyword::Cascade,
            vec![crate::types::ability::TypeFilter::Sorcery]
        )
    );
    assert!(!format!("{def:?}").contains("Unimplemented"), "{def:#?}");
}

/// CR 607.2h + CR 603.2: "When you do, create a Food token." printed after the
/// top-of-library permission rides on the permission instead of standing as an
/// unparsed trigger.
#[test]
fn top_of_library_permission_carries_its_when_you_do_trigger() {
    let def = parse(
        "You may look at the top card of your library any time.\nWould You Like A...? \u{2014} Once each turn, you may play a historic land or cast a historic spell from the top of your library. When you do, create a Food token. (Artifacts, legendaries, and Sagas are historic.)",
        "The Fourth Doctor",
        &[],
        &["Creature"],
        &["Time Lord", "Doctor"],
    );
    assert!(def.triggers.is_empty(), "{:#?}", def.triggers);
    let rider = def
        .statics
        .iter()
        .find_map(|s| match &s.mode {
            crate::types::statics::StaticMode::TopOfLibraryCastPermission {
                play_mode: crate::types::ability::CardPlayMode::Play,
                frequency: crate::types::statics::CastFrequency::OncePerTurn,
                when_used: Some(rider),
                ..
            } => Some(rider),
            _ => None,
        })
        .expect("permission with its trigger");
    assert!(
        matches!(&*rider.effect, Effect::Token { name, .. } if name == "Food"),
        "{rider:#?}"
    );
    assert!(!format!("{def:?}").contains("Unimplemented"), "{def:#?}");
}

/// CR 107.1c + CR 608.2c: an "As many times as you choose" sentence repeats
/// every instruction it lists, not only the first, and the sentence after it
/// resolves once. CR 701.20e + CR 401.4: "the last cards you looked at this way
/// … on top in any order" places the latest look's whole pile on top.
#[test]
fn repeated_sentence_keeps_its_instruction_list_and_the_look_returns_on_top() {
    use crate::types::ability::{DigRestOrder, DigSource, QuantityExpr, SubAbilityLink};
    use crate::types::zones::Zone;
    let def = parse(
        "Look at the top five cards of your library. As many times as you choose, you may pay 1 life, put those cards on the bottom of your library in any order, then look at the top five cards of your library. Then shuffle and put the last cards you looked at this way on top in any order.",
        "Lim-Dûl's Vault",
        &[],
        &["Instant"],
        &[],
    );
    assert!(!format!("{def:?}").contains("Unimplemented"), "{def:#?}");
    let look = &def.abilities[0];
    let repeated = look.sub_ability.as_deref().expect("repeated sentence");
    assert!(repeated.repeat_until.is_some(), "{repeated:#?}");
    assert!(matches!(&*repeated.effect, Effect::PayCost { .. }));
    // The bottom placement and the new look stay inside the repeated sentence.
    let bottom = repeated.sub_ability.as_deref().expect("bottom placement");
    assert_ne!(bottom.sub_link, SubAbilityLink::SequentialSibling);
    assert!(matches!(
        &*bottom.effect,
        Effect::Dig {
            source: DigSource::PriorLook,
            rest_destination: Some(Zone::Library),
            rest_split_top_count: None,
            ..
        }
    ));
    let relook = bottom.sub_ability.as_deref().expect("new look");
    assert_ne!(relook.sub_link, SubAbilityLink::SequentialSibling);
    assert!(matches!(
        &*relook.effect,
        Effect::Dig {
            source: DigSource::Library,
            count: QuantityExpr::Fixed { value: 5 },
            ..
        }
    ));
    let shuffle = relook.sub_ability.as_deref().expect("final sentence");
    assert_eq!(shuffle.sub_link, SubAbilityLink::SequentialSibling);
    assert!(matches!(&*shuffle.effect, Effect::Shuffle { .. }));
    let on_top = shuffle.sub_ability.as_deref().expect("top placement");
    assert!(
        matches!(
            &*on_top.effect,
            Effect::Dig {
                source: DigSource::PriorLook,
                rest_destination: Some(Zone::Library),
                rest_split_top_count: Some(QuantityExpr::Fixed { value: 5 }),
                rest_order: DigRestOrder::PlayerChoice,
                ..
            }
        ),
        "{on_top:#?}"
    );
}

/// Control: a single-instruction repeated sentence still repeats alone, and a
/// bare "on top in any order" placement of an untracked noun is still a top
/// placement.
#[test]
fn single_instruction_repeat_and_bare_top_placement_keep_their_shape() {
    use crate::types::ability::{LibraryPosition, SubAbilityLink};
    let dance = parse(
        "Shuffle your library. As many times as you choose, you may exile the top card of your library. If the total mana value of the cards exiled this way is 13 or less, you may cast any number of spells from among cards exiled this way without paying their mana costs.",
        "Dance with Calamity",
        &[],
        &["Sorcery"],
        &[],
    );
    let exile = dance.abilities[0].sub_ability.as_deref().expect("repeat");
    assert!(exile.repeat_until.is_some());
    assert!(matches!(&*exile.effect, Effect::ExileTop { .. }));
    let after = exile.sub_ability.as_deref().expect("cast sentence");
    assert_eq!(after.sub_link, SubAbilityLink::SequentialSibling);

    let tutor = parse(
        "Search your library for an instant or sorcery card, reveal it, then shuffle and put that card on top.",
        "Mystical Tutor",
        &[],
        &["Instant"],
        &[],
    );
    assert!(
        format!("{tutor:?}").contains(&format!("{:?}", LibraryPosition::Top)),
        "{tutor:#?}"
    );
}

/// CR 603.12 + CR 608.2c + CR 508.3c: Nihiloor — the "When you do" reflexive
/// after "for each opponent, tap …" repeats with each instance and names that
/// instance's opponent; "Whenever you attack with a creature an opponent owns"
/// is an attack trigger per such creature, and "that player" is its owner.
#[test]
fn per_opponent_reflexive_repeats_with_its_instance_and_attack_trigger_names_the_owner() {
    use crate::types::ability::{
        AbilityCondition, ControllerRef, RepeatForTiming, SubAbilityLink, TypedFilter,
    };
    use crate::types::triggers::TriggerMode;
    let def = parse(
        "When Nihiloor enters, for each opponent, tap up to one untapped creature you control. When you do, gain control of target creature that player controls with power less than or equal to the tapped creature's power for as long as you control Nihiloor.\nWhenever you attack with a creature an opponent owns, you gain 2 life and that player loses 2 life.",
        "Nihiloor",
        &[],
        &["Creature"],
        &["Horror"],
    );
    assert!(!format!("{def:?}").contains("Unimplemented"), "{def:#?}");
    let enters = def.triggers[0].execute.as_deref().expect("enters body");
    assert_eq!(enters.repeat_timing, RepeatForTiming::SimultaneousInstances);
    assert!(matches!(&*enters.effect, Effect::SetTapState { .. }));
    let reflexive = enters.sub_ability.as_deref().expect("reflexive");
    assert_eq!(reflexive.sub_link, SubAbilityLink::ContinuationStep);
    assert_eq!(reflexive.condition, Some(AbilityCondition::WhenYouDo));
    let Effect::GainControl {
        target: TargetFilter::Typed(TypedFilter { controller, .. }),
    } = &*reflexive.effect
    else {
        panic!("gain control of a creature: {reflexive:#?}");
    };
    assert_eq!(*controller, Some(ControllerRef::ScopedPlayer));

    let attack = &def.triggers[1];
    assert_eq!(attack.mode, TriggerMode::Attacks);
    let drain = attack
        .execute
        .as_deref()
        .and_then(|e| e.sub_ability.as_deref());
    assert!(
        matches!(
            drain.map(|d| &*d.effect),
            Some(Effect::LoseLife {
                target: Some(TargetFilter::ParentTargetOwner),
                ..
            })
        ),
        "{attack:#?}"
    );
}

/// CR 404.1 + CR 115.1 + CR 608.2c: Mysterious Stranger — "for each graveyard
/// with an instant or sorcery card in it" seats one target per qualifying
/// graveyard ("from that graveyard" is that seat's graveyard), and the "two or
/// more … exiled this way" gate covers both the random choice and the copy.
#[test]
fn per_graveyard_target_fanout_gates_the_random_copy_on_two_exiled_cards() {
    use crate::types::ability::{
        AbilityCondition, Comparator, ControllerRef, CountScope, FilterProp, PlayerFilter,
        PlayerRelation, QuantityExpr, QuantityRef, SubAbilityLink, ZoneRef,
    };
    use crate::types::zones::Zone;
    let def = parse(
        "Flash\nWhen this creature enters, for each graveyard with an instant or sorcery card in it, exile target instant or sorcery card from that graveyard. If two or more cards are exiled this way, choose one of them at random and copy it. You may cast the copy without paying its mana cost.",
        "Mysterious Stranger",
        &[crate::types::keywords::Keyword::Flash],
        &["Creature"],
        &["Human", "Rogue"],
    );
    assert!(!format!("{def:?}").contains("Unimplemented"), "{def:#?}");
    let exile = def.triggers[0].execute.as_deref().expect("enters body");
    let Effect::ChangeZone { target, .. } = &*exile.effect else {
        panic!("exile: {exile:#?}");
    };
    let TargetFilter::Or { filters } = target else {
        panic!("instant or sorcery card: {target:#?}");
    };
    assert!(
        filters.iter().all(|branch| matches!(
            branch,
            TargetFilter::Typed(typed)
                if typed.properties.contains(&FilterProp::Owned {
                    controller: ControllerRef::TargetPlayer,
                }) && typed.properties.contains(&FilterProp::InZone {
                    zone: Zone::Graveyard,
                })
        )),
        "a card of the seat's own graveyard: {target:#?}"
    );
    let max = exile
        .multi_target
        .as_ref()
        .and_then(|spec| spec.max.clone());
    let Some(QuantityExpr::Ref {
        qty:
            QuantityRef::PlayerCount {
                filter:
                    PlayerFilter::PlayerAttribute {
                        relation: PlayerRelation::All,
                        attr,
                        ..
                    },
            },
    }) = max
    else {
        panic!("one target per qualifying graveyard: {exile:#?}");
    };
    assert!(
        matches!(
            &*attr,
            QuantityRef::ZoneCardCount {
                zone: ZoneRef::Graveyard,
                card_types,
                filter: None,
                scope: CountScope::ScopedPlayer,
            } if card_types.len() == 2
        ),
        "{attr:#?}"
    );

    let choose = exile.sub_ability.as_deref().expect("random choice");
    assert!(
        matches!(
            &*choose.effect,
            Effect::ChooseFromZone {
                selection: crate::types::ability::CardSelectionMode::Random,
                ..
            }
        ),
        "{choose:#?}"
    );
    assert_eq!(
        choose.condition,
        Some(AbilityCondition::QuantityCheck {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::TrackedSetSize,
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 2 },
        }),
        "two or more cards: {choose:#?}"
    );
    let copy = choose.sub_ability.as_deref().expect("copy");
    assert!(
        matches!(&*copy.effect, Effect::CastCopyOfCard { .. }),
        "{copy:#?}"
    );
    assert_eq!(
        copy.sub_link,
        SubAbilityLink::ContinuationStep,
        "the copy belongs to the gated instruction"
    );
}

/// CR 608.2c + CR 705.2 + CR 118.12a: Crooked Scales — "destroy target creature
/// you control unless you pay {3} and repeat this process" closes the lost-flip
/// outcome: the directive is that outcome's tail, gated on the paid unless-cost,
/// and the whole ability loops while the directive is reached. The won outcome
/// carries no directive.
#[test]
fn crooked_scales_paid_unless_cost_repeats_the_whole_flip() {
    use crate::types::ability::{
        AbilityCondition, AbilityDefinition, EffectOutcomeSignal, RepeatContinuation,
    };
    fn every_effect(def: &AbilityDefinition, out: &mut Vec<Effect>) {
        out.push((*def.effect).clone());
        if let Effect::FlipCoins {
            win_effect,
            lose_effect,
            ..
        } = &*def.effect
        {
            for branch in [win_effect, lose_effect].into_iter().flatten() {
                every_effect(branch, out);
            }
        }
        for next in [&def.sub_ability, &def.else_ability].into_iter().flatten() {
            every_effect(next, out);
        }
    }
    let parsed = parse(
        "{4}, {T}: Flip a coin. If you win the flip, destroy target creature an opponent controls. If you lose the flip, destroy target creature you control unless you pay {3} and repeat this process.",
        "Crooked Scales",
        &[],
        &["Artifact"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 1, "{parsed:#?}");
    let root = &parsed.abilities[0];
    let mut effects = Vec::new();
    every_effect(root, &mut effects);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::Unimplemented { .. })),
        "{root:#?}"
    );
    assert_eq!(
        root.repeat_until,
        Some(RepeatContinuation::WhileCondition {
            condition: Box::new(AbilityCondition::EffectOutcome {
                signal: EffectOutcomeSignal::RepeatDirectiveReached,
            }),
            max_iterations: None,
        }),
        "{root:#?}"
    );
    assert!(root.sub_ability.is_none(), "{root:#?}");
    let Effect::FlipCoins {
        win_effect: Some(win),
        lose_effect: Some(lose),
        ..
    } = &*root.effect
    else {
        panic!("expected a two-outcome flip, got {:?}", root.effect);
    };
    assert!(matches!(*win.effect, Effect::Destroy { .. }), "{win:#?}");
    assert!(win.sub_ability.is_none(), "{win:#?}");
    assert!(matches!(*lose.effect, Effect::Destroy { .. }), "{lose:#?}");
    assert!(lose.unless_pay.is_some(), "{lose:#?}");
    let directive = lose
        .sub_ability
        .as_deref()
        .expect("the lost outcome repeats");
    assert!(directive.effect.is_repeat_directive(), "{directive:#?}");
    assert_eq!(
        directive.condition,
        Some(AbilityCondition::effect_performed()),
        "only paying repeats"
    );
    assert!(directive.sub_ability.is_none(), "{directive:#?}");
}

/// CR 608.2c + CR 705.2: an outcome that ends in "and repeat this process"
/// without an unless-cost repeats whenever that outcome happens; after a
/// sentence break the directive stays at chain level as before.
#[test]
fn coin_outcome_and_repeat_this_process_closes_the_outcome() {
    use crate::types::ability::AbilityKind;
    let joined = crate::parser::oracle_effect::parse_effect_chain(
        "Flip a coin. If you lose the flip, draw a card and repeat this process.",
        AbilityKind::Spell,
    );
    let Effect::FlipCoins {
        lose_effect: Some(lose),
        ..
    } = &*joined.effect
    else {
        panic!("expected a flip, got {joined:#?}");
    };
    assert!(matches!(*lose.effect, Effect::Draw { .. }), "{lose:#?}");
    let directive = lose.sub_ability.as_deref().expect("directive");
    assert!(directive.effect.is_repeat_directive(), "{directive:#?}");
    assert!(directive.condition.is_none(), "the outcome is the gate");
    assert!(joined.repeat_until.is_some(), "{joined:#?}");
    let separate = crate::parser::oracle_effect::parse_effect_chain(
        "Flip a coin. If you lose the flip, draw a card. Repeat this process.",
        AbilityKind::Spell,
    );
    let Effect::FlipCoins {
        lose_effect: Some(lose),
        ..
    } = &*separate.effect
    else {
        panic!("expected a flip, got {separate:#?}");
    };
    assert!(lose.sub_ability.is_none(), "{lose:#?}");
}

/// CR 701.20a + CR 608.2c + CR 205.2a + CR 707.10c: Gandalf, Westward Voyager —
/// each opponent reveals; the copy (with new targets allowed) and each
/// opponent's draw are gated on any revealed card sharing a card type with the
/// triggering spell, and the controller draws otherwise.
#[test]
fn gandalf_gates_the_copy_on_a_revealed_card_sharing_a_type_with_the_spell() {
    let parsed = parse(
        "Whenever you cast a spell with mana value 5 or greater, each opponent reveals the top card of their library. If any of those cards shares a card type with that spell, copy that spell, you may choose new targets for the copy, and each opponent draws a card. Otherwise, you draw a card. (A copy of a permanent spell becomes a token.)",
        "Gandalf, Westward Voyager",
        &[],
        &["Creature"],
        &["Avatar", "Wizard"],
    );
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(parsed.parse_warnings.is_empty(), "{warnings}");
    let execute = parsed.triggers[0].execute.as_deref().expect("body");
    assert!(matches!(*execute.effect, Effect::RevealTop { .. }));
    assert_eq!(
        execute.player_scope,
        Some(crate::types::ability::PlayerFilter::Opponent)
    );
    let copy = execute.sub_ability.as_deref().expect("copy");
    let Effect::CopySpell {
        target, retarget, ..
    } = &*copy.effect
    else {
        panic!("{copy:#?}");
    };
    assert_eq!(*target, TargetFilter::TriggeringSource);
    assert_eq!(
        *retarget,
        crate::types::ability::CopyRetargetPermission::MayChooseNewTargets
    );
    let gate = format!("{:?}", copy.condition);
    assert!(gate.contains("FilteredTrackedSetSize"), "{gate}");
    assert!(gate.contains("SharesQuality"), "{gate}");
    assert!(gate.contains("CardType"), "{gate}");
    assert!(gate.contains("TriggeringSource"), "{gate}");
    let draw = copy.sub_ability.as_deref().expect("opponents draw");
    assert!(matches!(*draw.effect, Effect::Draw { .. }), "{draw:#?}");
    assert_eq!(
        draw.player_scope,
        Some(crate::types::ability::PlayerFilter::Opponent)
    );
    assert_eq!(draw.condition, copy.condition);
    // CR 608.2c: "Otherwise" is the alternative to the whole compound result,
    // so it hangs on its first instruction, which a false gate skips together
    // with the opponents' draw.
    assert!(draw.else_ability.is_none(), "{draw:#?}");
    let otherwise = copy.else_ability.as_deref().expect("otherwise");
    assert!(matches!(*otherwise.effect, Effect::Draw { .. }));
    assert_eq!(otherwise.player_scope, None);
}

/// CR 608.2k + CR 101.2: "that spell" in a cast trigger's prohibition names the
/// spell the trigger saw, so the ban's mana value reads the event's spell.
#[test]
fn living_breakthrough_bans_the_mana_value_of_the_cast_spell() {
    use crate::types::ability::{
        Comparator, Duration, FilterProp, GameRestriction, ObjectScope, PlayerScope,
        ProhibitedActivity, QuantityExpr, QuantityRef, RestrictionPlayerScope,
    };
    let parsed = parse(
        "Flying\nWhenever you cast a spell, your opponents can't cast spells with the same mana value as that spell until your next turn.",
        "Living Breakthrough",
        &[crate::types::keywords::Keyword::Flying],
        &["Enchantment", "Creature"],
        &["Moonfolk"],
    );
    let warnings = format!("{:?}", parsed.parse_warnings);
    assert!(parsed.parse_warnings.is_empty(), "{warnings}");
    let execute = parsed.triggers[0].execute.as_deref().expect("body");
    let Effect::AddRestriction {
        restriction:
            GameRestriction::ProhibitActivity {
                affected_players,
                activity:
                    ProhibitedActivity::CastSpells {
                        spell_filter: Some(TargetFilter::Typed(filter)),
                    },
                ..
            },
    } = &*execute.effect
    else {
        panic!("{execute:#?}");
    };
    assert_eq!(
        *affected_players,
        RestrictionPlayerScope::OpponentsOfSourceController
    );
    assert_eq!(
        filter.properties,
        vec![FilterProp::Cmc {
            comparator: Comparator::EQ,
            value: QuantityExpr::Ref {
                qty: QuantityRef::ObjectManaValue {
                    scope: ObjectScope::EventSource,
                },
            },
        }]
    );
    assert_eq!(
        execute.duration,
        Some(Duration::UntilNextTurnOf {
            player: PlayerScope::Controller,
        })
    );
    assert!(execute.sub_ability.is_none(), "{execute:#?}");
}

/// CR 115.1 + CR 607.2a: Dino DNA — "target creature card exiled with this
/// artifact" is chosen as the ability is put on the stack: a typed target in
/// exile restricted to the source's linked pile, not the pile reference read at
/// resolution.
#[test]
fn dino_dna_targets_a_creature_card_exiled_with_it() {
    use crate::types::ability::FilterProp;
    use crate::types::zones::Zone;
    let parsed = parse(
        "Imprint — {1}, {T}: Exile target creature card from a graveyard. Activate only as a sorcery.\n{6}: Create a token that's a copy of target creature card exiled with this artifact, except it's a 6/6 green Dinosaur creature with trample. Activate only as a sorcery.",
        "Dino DNA",
        &[],
        &["Artifact"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 2, "{parsed:#?}");
    let Effect::CopyTokenOf { target, .. } = &*parsed.abilities[1].effect else {
        panic!("expected CopyTokenOf, got {:?}", parsed.abilities[1].effect);
    };
    assert!(!target.is_context_ref(), "{target:?}");
    let TargetFilter::Typed(typed) = target else {
        panic!("expected a typed target, got {target:?}");
    };
    assert!(typed.properties.contains(&FilterProp::ExiledWithSource));
    assert!(typed
        .properties
        .contains(&FilterProp::InZone { zone: Zone::Exile }));
}

/// Control (Reflection Net): "a creature card exiled with this artifact" names
/// no target, so it stays the pile reference chosen at resolution.
#[test]
fn reflection_net_copy_source_stays_a_resolution_choice() {
    let parsed = parse(
        "Flash\nWhen this artifact enters, exile target creature until this artifact leaves the battlefield.\n{2}: Target creature you control becomes a copy of a creature card exiled with this artifact. Activate only as a sorcery and only once.",
        "Reflection Net",
        &[crate::types::keywords::Keyword::Flash],
        &["Artifact"],
        &[],
    );
    let ability = parsed.abilities.last().expect("the copy ability");
    let text = format!("{:?}", ability.effect);
    assert!(text.contains("ExiledBySource"), "{text}");
    assert!(!text.contains("ExiledWithSource"), "{text}");
}

const NINE_FINGERS_KEENE: &str = "Menace\nWard—Pay 9 life.\nWhenever Nine-Fingers Keene deals combat damage to a player, look at the top nine cards of your library. You may put a Gate card from among them onto the battlefield. Then if you control nine or more Gates, put the rest into your hand. Otherwise, put the rest on the bottom of your library in a random order.";

/// CR 608.2c + CR 701.20e: a gated "put the rest" leaves the unkept pile in the
/// library and moves it as its own conditional instruction, and the
/// "Otherwise" alternative moves the same pile to the library's bottom in a
/// random order.
#[test]
fn gated_put_the_rest_moves_the_unkept_pile_on_either_branch() {
    use crate::types::ability::{DigRestRemainder, LibraryPosition};
    use crate::types::zones::Zone;
    let parsed = parse(
        NINE_FINGERS_KEENE,
        "Nine-Fingers Keene",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Rogue"],
    );
    let dig = parsed.triggers[0].execute.as_deref().expect("execute");
    let Effect::Dig {
        destination,
        rest_destination,
        rest_remainder,
        ..
    } = &*dig.effect
    else {
        panic!("expected Dig, got {:?}", dig.effect);
    };
    assert_eq!(*destination, Some(Zone::Battlefield));
    assert_eq!(*rest_destination, None);
    assert_eq!(*rest_remainder, DigRestRemainder::StayInLibrary);
    let gated = dig.sub_ability.as_deref().expect("the gated rest move");
    assert!(gated.condition.is_some(), "{gated:?}");
    let pile_move = |effect: &Effect| match effect {
        Effect::ChangeZoneAll {
            origin: Some(Zone::Library),
            destination,
            target: TargetFilter::TrackedSet { .. },
            library_position,
            random_order,
            ..
        } => Some((*destination, library_position.clone(), *random_order)),
        _ => None,
    };
    assert_eq!(pile_move(&gated.effect), Some((Zone::Hand, None, false)));
    let otherwise = gated.else_ability.as_deref().expect("the Otherwise branch");
    assert_eq!(
        pile_move(&otherwise.effect),
        Some((Zone::Library, Some(LibraryPosition::Bottom), true))
    );
}

/// Control: an ungated "put the rest" still patches the look itself.
#[test]
fn ungated_put_the_rest_still_patches_the_look() {
    use crate::types::zones::Zone;
    let parsed = parse(
        "Look at the top four cards of your library. You may put a land card from among them onto the battlefield. Put the rest into your hand.",
        "Zzz",
        &[],
        &["Sorcery"],
        &[],
    );
    let Effect::Dig {
        rest_destination, ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("expected Dig, got {:?}", parsed.abilities[0].effect);
    };
    assert_eq!(*rest_destination, Some(Zone::Hand));
    assert!(parsed.abilities[0].sub_ability.is_none());
}

/// CR 120.1 + CR 608.2c: "players dealt damage this way" / "each <player |
/// opponent> dealt damage this way" scope the instruction to the players the
/// preceding damage reached; a prohibition keeps its subject and binds it to
/// the scoped player.
#[test]
fn dealt_damage_this_way_players_scope_the_following_instruction() {
    use crate::parser::oracle_effect::parse_effect_chain;
    use crate::types::ability::{
        AbilityKind, GameRestriction, PlayerFilter, PlayerRelation, RestrictionPlayerScope,
    };
    let scoped = |relation| Some(PlayerFilter::DealtDamageThisWay { relation });
    let fury = parse_effect_chain(
        "~ deals X damage divided as you choose among any number of targets. Tap each creature dealt damage this way. Players dealt damage this way can't cast noncreature spells this turn.",
        AbilityKind::Spell,
    );
    let tap = fury.sub_ability.as_deref().expect("the tap");
    let Effect::SetTapState { target, .. } = &*tap.effect else {
        panic!("expected SetTapState, got {:?}", tap.effect);
    };
    assert!(
        matches!(
            target,
            TargetFilter::TrackedSetFiltered {
                caused_by: None,
                ..
            }
        ),
        "{target:?}"
    );
    let silence = tap.sub_ability.as_deref().expect("the prohibition");
    assert_eq!(silence.player_scope, scoped(PlayerRelation::All));
    let Effect::AddRestriction {
        restriction: GameRestriction::ProhibitActivity {
            affected_players, ..
        },
    } = &*silence.effect
    else {
        panic!("expected AddRestriction, got {:?}", silence.effect);
    };
    assert_eq!(*affected_players, RestrictionPlayerScope::ScopedPlayer);

    let emblem = parse_effect_chain(
        "~ deals 6 damage to each opponent. Each player dealt damage this way gets an emblem with \"At the beginning of your upkeep, this emblem deals 3 damage to you.\"",
        AbilityKind::Activated,
    );
    let gets = emblem.sub_ability.as_deref().expect("the emblem");
    assert_eq!(gets.player_scope, scoped(PlayerRelation::All));
    assert!(
        matches!(&*gets.effect, Effect::CreateEmblem { .. }),
        "{:?}",
        gets.effect
    );

    let discard = parse_effect_chain(
        "~ deals 2 damage to each player. Each opponent dealt damage this way discards a card.",
        AbilityKind::Spell,
    );
    let discards = discard.sub_ability.as_deref().expect("the discard");
    assert_eq!(discards.player_scope, scoped(PlayerRelation::Opponent));
    assert!(
        matches!(&*discards.effect, Effect::Discard { .. }),
        "{:?}",
        discards.effect
    );
}

/// CR 608.2c: the instructions printed after a predicate-looped process's
/// directive run once, after its last pass. The root keeps the process's own
/// predicate and the structural directive node marks where the process ends
/// (Demonlord Belzenlok, Rally the Horde, Claim Jumper).
#[test]
fn instructions_after_a_repeated_process_follow_its_end_marker() {
    use crate::parser::oracle_effect::parse_effect_chain;
    use crate::types::ability::{
        AbilityCondition, AbilityDefinition, AbilityKind, Comparator, FilterProp, QuantityExpr,
        QuantityRef, RepeatContinuation,
    };
    use crate::types::card_type::CoreType;
    use crate::types::zones::Zone;
    fn chain(root: &AbilityDefinition) -> Vec<&AbilityDefinition> {
        std::iter::successors(Some(root), |def| def.sub_ability.as_deref()).collect()
    }
    fn predicate(root: &AbilityDefinition) -> (&AbilityCondition, Option<u32>) {
        match &root.repeat_until {
            Some(RepeatContinuation::WhileCondition {
                condition,
                max_iterations,
            }) => (condition, *max_iterations),
            other => panic!("expected a WhileCondition loop, got {other:?}"),
        }
    }

    let belzenlok = parse_effect_chain(
        "exile cards from the top of your library until you exile a nonland card, then put that card into your hand. If the card's mana value is 4 or greater, repeat this process. ~ deals 1 damage to you for each card put into your hand this way.",
        AbilityKind::Spell,
    );
    let (condition, cap) = predicate(&belzenlok);
    assert_eq!(cap, None);
    assert_eq!(
        *condition,
        AbilityCondition::RevealedHasCardType {
            card_types: vec![],
            additional_filter: Some(FilterProp::Cmc {
                comparator: Comparator::GE,
                value: QuantityExpr::Fixed { value: 4 },
            }),
            subtype_filter: None,
        }
    );
    let nodes = chain(&belzenlok);
    assert_eq!(nodes.len(), 4, "{nodes:#?}");
    assert!(
        nodes[2].effect.is_repeat_directive(),
        "{:?}",
        nodes[2].effect
    );
    let Effect::DealDamage { amount, .. } = &*nodes[3].effect else {
        panic!("expected DealDamage, got {:?}", nodes[3].effect);
    };
    assert!(
        matches!(
            amount,
            QuantityExpr::Ref {
                qty: QuantityRef::FilteredTrackedSetSize {
                    destination: Some(Zone::Hand),
                    ..
                }
            }
        ),
        "{amount:?}"
    );

    let rally = parse_effect_chain(
        "Exile the top card of your library. Exile the top card of your library. Exile the top card of your library. If the last card exiled isn't a land card, repeat this process. Create a 1/1 red Warrior creature token for each nonland card exiled this way.",
        AbilityKind::Spell,
    );
    let (condition, _) = predicate(&rally);
    assert_eq!(
        *condition,
        AbilityCondition::Not {
            condition: Box::new(AbilityCondition::RevealedHasCardType {
                card_types: vec![CoreType::Land],
                additional_filter: None,
                subtype_filter: None,
            }),
        }
    );
    let nodes = chain(&rally);
    assert_eq!(nodes.len(), 5, "{nodes:#?}");
    assert!(
        nodes[3].effect.is_repeat_directive(),
        "{:?}",
        nodes[3].effect
    );
    assert!(
        matches!(&*nodes[4].effect, Effect::Token { .. }),
        "{:?}",
        nodes[4].effect
    );

    // A process with nothing after its directive gets no end marker.
    let bare = parse_effect_chain(
        "Exile the top card of your library. If the exiled card is a land card, repeat this process.",
        AbilityKind::Spell,
    );
    assert!(bare.repeat_until.is_some());
    assert!(chain(&bare)
        .iter()
        .all(|def| !def.effect.is_repeat_directive()));

    let jumper = parse_effect_chain(
        "you may search your library for a Plains card and put it onto the battlefield tapped. Then if an opponent controls more lands than you, repeat this process once. If you search your library this way, shuffle.",
        AbilityKind::Spell,
    );
    let (_, cap) = predicate(&jumper);
    assert_eq!(cap, Some(1));
    let nodes = chain(&jumper);
    let marker = nodes
        .iter()
        .position(|def| def.effect.is_repeat_directive())
        .expect("the end marker");
    assert!(
        matches!(&*nodes[marker + 1].effect, Effect::Shuffle { .. }),
        "{nodes:#?}"
    );
}

/// CR 603.4 + CR 120.2a: "if equipped creature didn't deal combat damage to a
/// creature this turn, sacrifice it" (Thirsting Axe) reads the attached
/// creature's combat damage to creatures, with the negated polarity, and its
/// "it" is that creature, not the Equipment. Wolverine's affirmative self form
/// keeps its at-least-one reading.
#[test]
fn attached_subject_damage_history_gate_binds_the_body_anaphor() {
    use crate::types::ability::{
        Comparator, DamageKindFilter, FilterProp, QuantityExpr, QuantityRef, TriggerCondition,
        TypedFilter,
    };
    let axe = parse(
        "Equipped creature gets +4/+0.\nAt the beginning of your end step, if equipped creature didn't deal combat damage to a creature this turn, sacrifice it.\nEquip {2}",
        "Thirsting Axe",
        &[],
        &["Artifact"],
        &["Equipment"],
    );
    let trigger = &axe.triggers[0];
    let equipped =
        TargetFilter::Typed(TypedFilter::creature().properties(vec![FilterProp::EquippedBy]));
    match &trigger.condition {
        Some(TriggerCondition::QuantityComparison {
            lhs:
                QuantityExpr::Ref {
                    qty:
                        QuantityRef::DamageDealtThisTurn {
                            source,
                            target,
                            damage_kind,
                            ..
                        },
                },
            comparator,
            rhs,
        }) => {
            assert_eq!(**source, equipped);
            assert_eq!(**target, TargetFilter::Typed(TypedFilter::creature()));
            assert_eq!(*damage_kind, DamageKindFilter::CombatOnly);
            assert_eq!(*comparator, Comparator::LT);
            assert_eq!(*rhs, QuantityExpr::Fixed { value: 1 });
        }
        other => panic!("expected a damage-history gate, got {other:#?}"),
    }
    match &*trigger.execute.as_ref().unwrap().effect {
        Effect::Sacrifice { target, .. } => assert_eq!(*target, equipped),
        other => panic!("expected the equipped creature sacrificed, got {other:?}"),
    }

    let wolverine = parse(
        "At the beginning of each end step, if Wolverine dealt damage to another creature this turn, put a +1/+1 counter on him.",
        "Wolverine, Best There Is",
        &[],
        &["Creature"],
        &["Human", "Mutant", "Hero"],
    );
    assert!(
        matches!(
            &wolverine.triggers[0].condition,
            Some(TriggerCondition::QuantityComparison {
                comparator: Comparator::GE,
                ..
            })
        ),
        "{:#?}",
        wolverine.triggers[0].condition
    );
}

/// CR 106.12 + CR 608.2c: Desolation — "each player who tapped a
/// land for mana this turn" is the players whose turn history holds that
/// action, and "each player who sacrificed a Plains this way" the players who
/// sacrificed a Plains to that instruction.
#[test]
fn desolation_scopes_its_players_by_turn_and_resolution_history() {
    use crate::types::ability::{
        Comparator, PlayerFilter, PlayerRelation, PlayerScope, QuantityExpr, QuantityRef,
    };
    use crate::types::event_kinds::PlayerActionKind;
    let parsed = parse(
        "At the beginning of each end step, each player who tapped a land for mana this turn sacrifices a land of their choice. This enchantment deals 2 damage to each player who sacrificed a Plains this way.",
        "Desolation",
        &[],
        &["Enchantment"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    assert!(
        matches!(&*execute.effect, Effect::Sacrifice { .. }),
        "{execute:#?}"
    );
    assert_eq!(
        execute.player_scope,
        Some(PlayerFilter::PlayerAttribute {
            relation: PlayerRelation::All,
            attr: Box::new(QuantityRef::PlayerActionsThisTurn {
                player: PlayerScope::ScopedPlayer,
                action: PlayerActionKind::TappedLandForMana,
            }),
            comparator: Comparator::GE,
            value: Box::new(QuantityExpr::Fixed { value: 1 }),
        })
    );
    let damage = execute.sub_ability.as_deref().expect("damage");
    match &*damage.effect {
        Effect::DamageEachPlayer { player_filter, .. } => {
            let json = serde_json::to_string(player_filter).unwrap();
            assert!(json.contains("TrackedSetPossessor"), "{json}");
            assert!(json.contains("Plains"), "{json}");
            assert!(json.contains("Sacrificed"), "{json}");
        }
        other => panic!("expected damage to each player, got {other:?}"),
    }
}

/// CR 101.1 + CR 704.5i: Sanctum Lurker — "Planeswalkers you control aren't put
/// into their owners' graveyards for having 0 loyalty" exempts the controller's
/// planeswalkers from the zero-loyalty state-based action; the singular form
/// reads the same way.
#[test]
fn zero_loyalty_exemption_names_its_affected_permanents() {
    use crate::types::ability::{ControllerRef, TargetFilter, TypedFilter};
    use crate::types::statics::{StateBasedAction, StaticMode};
    let parsed = parse(
        "When this creature enters, empower Jace 1.\nPlaneswalkers you control aren't put into their owners' graveyards for having 0 loyalty.\nPlaneswalkers you control have \"[+2]: This planeswalker deals 1 damage to each opponent and you gain 1 life.\"",
        "Sanctum Lurker",
        &[],
        &["Creature"],
        &["Horror"],
    );
    let exemption = parsed
        .statics
        .iter()
        .find(|def| {
            def.mode
                == StaticMode::StateBasedActionDoesntApply {
                    action: StateBasedAction::ZeroLoyalty,
                }
        })
        .expect("the zero-loyalty exemption");
    assert_eq!(
        exemption.affected,
        Some(TargetFilter::Typed(
            TypedFilter::new(crate::types::ability::TypeFilter::Planeswalker)
                .controller(ControllerRef::You)
        ))
    );
    assert_eq!(parsed.statics.len(), 2, "{:#?}", parsed.statics);

    let single = crate::parser::oracle_static::parse_static_line(
        "Each planeswalker you control isn't put into its owner's graveyard for having 0 loyalty.",
    )
    .expect("singular form");
    assert_eq!(
        single.mode,
        StaticMode::StateBasedActionDoesntApply {
            action: StateBasedAction::ZeroLoyalty,
        }
    );
    // A different reason clause is not this exemption.
    assert!(crate::parser::oracle_static::parse_static_line(
        "Planeswalkers you control aren't put into their owners' graveyards for having 0 toughness.",
    )
    .is_none_or(|def| !matches!(def.mode, StaticMode::StateBasedActionDoesntApply { .. })));
}

/// CR 122.1 + CR 614.6 + CR 611.2b: Suncleanser's two riders install a counter
/// prohibition on the creature or player the mode chose, for as long as the
/// source remains on the battlefield; a named kind narrows the prohibition.
#[test]
fn counter_prohibition_riders_bind_to_the_chosen_target() {
    use crate::types::ability::{
        CounterReplacementSubject, Duration, QuantityModification, ReplacementPlayerScope,
    };
    use crate::types::counter::CounterMatch;
    use crate::types::replacements::ReplacementEvent;
    let parsed = parse(
        "When this creature enters, choose one —\n• Remove all counters from target creature. It can't have counters put on it for as long as this creature remains on the battlefield.\n• Target opponent loses all counters. That player can't get counters for as long as this creature remains on the battlefield.",
        "Suncleanser",
        &[],
        &["Creature"],
        &["Human", "Cleric"],
    );
    let modal = parsed.triggers[0].execute.as_ref().expect("the ETB effect");
    let riders: Vec<_> = modal
        .mode_abilities
        .iter()
        .map(|mode| mode.sub_ability.as_ref().expect("the rider"))
        .collect();
    assert_eq!(riders.len(), 2);
    for rider in &riders {
        assert_eq!(rider.duration, Some(Duration::WhileHostOnBattlefield));
    }
    let Effect::AddTargetReplacement {
        replacement,
        target,
    } = &*riders[0].effect
    else {
        panic!("object rider: {:?}", riders[0].effect);
    };
    assert_eq!(replacement.event, ReplacementEvent::AddCounter);
    assert_eq!(replacement.valid_card, Some(TargetFilter::SelfRef));
    assert_eq!(
        replacement.quantity_modification,
        Some(QuantityModification::Prevent)
    );
    assert_eq!(replacement.counter_match, None);
    assert_eq!(*target, TargetFilter::Any);
    let Effect::AddTargetReplacement {
        replacement,
        target,
    } = &*riders[1].effect
    else {
        panic!("player rider: {:?}", riders[1].effect);
    };
    assert_eq!(replacement.event, ReplacementEvent::AddCounter);
    assert_eq!(replacement.valid_card, None);
    assert_eq!(
        replacement.valid_player,
        Some(ReplacementPlayerScope::InstallTarget)
    );
    assert_eq!(
        replacement.counter_replacement_subject,
        CounterReplacementSubject::PlayerRecipient
    );
    assert_eq!(*target, TargetFilter::Any);

    // A named kind narrows the prohibition to that kind.
    let parsed = parse(
        "When this creature enters, tap target creature. That creature can't have +1/+1 counters put on it.",
        "Probe",
        &[],
        &["Creature"],
        &[],
    );
    let rider = parsed.triggers[0]
        .execute
        .as_ref()
        .and_then(|tap| tap.sub_ability.as_ref())
        .expect("the rider");
    let Effect::AddTargetReplacement { replacement, .. } = &*rider.effect else {
        panic!("typed rider: {:?}", rider.effect);
    };
    assert!(matches!(
        replacement.counter_match,
        Some(CounterMatch::OfType(_))
    ));
}

/// CR 702.110b + CR 400.7: "the exploited creature" names the creature the
/// exploit trigger's event sacrificed — a past-tense power gate reads its last
/// known information (Henry Wu), and a possessive toughness reads the same
/// object (Profaner of the Dead).
#[test]
fn exploited_creature_references_bind_to_the_sacrificed_creature() {
    use crate::types::ability::{
        AbilityCondition, Comparator, FilterProp, ObjectScope, PtStat, QuantityExpr, QuantityRef,
    };
    let henry = parse(
        "Whenever a creature you control exploits a non-Human creature, draw a card. If the exploited creature had power 3 or greater, create a Treasure token.",
        "Henry Wu, InGen Geneticist",
        &[],
        &["Creature"],
        &["Human", "Scientist"],
    );
    let draw = henry.triggers[0].execute.as_ref().expect("the draw");
    let treasure = draw.sub_ability.as_ref().expect("the Treasure rider");
    assert!(
        matches!(&*treasure.effect, Effect::Token { .. }),
        "{:?}",
        treasure.effect
    );
    let Some(AbilityCondition::TargetMatchesFilter {
        use_lki, subject, ..
    }) = &treasure.condition
    else {
        panic!("power gate: {:?}", treasure.condition);
    };
    assert!(*use_lki);
    assert_eq!(*subject, ObjectScope::Target);

    let profaner = parse(
        "When this creature exploits a creature, return to their owners' hands all creatures your opponents control with toughness less than the exploited creature's toughness.",
        "Profaner of the Dead",
        &[],
        &["Creature"],
        &["Naga", "Wizard"],
    );
    let bounce = profaner.triggers[0].execute.as_ref().expect("the bounce");
    let Effect::BounceAll {
        target: TargetFilter::Typed(filter),
        ..
    } = &*bounce.effect
    else {
        panic!("mass bounce: {:?}", bounce.effect);
    };
    let expected = QuantityExpr::Offset {
        inner: Box::new(QuantityExpr::Ref {
            qty: QuantityRef::Toughness {
                scope: ObjectScope::CostPaidObject,
            },
        }),
        offset: -1,
    };
    assert!(
        filter.properties.iter().any(|prop| matches!(
            prop,
            FilterProp::PtComparison {
                stat: PtStat::Toughness,
                comparator: Comparator::LE,
                value,
                ..
            } if *value == expected
        )),
        "{filter:?}"
    );
}

/// CR 601.2b + CR 107.3i: a "for each … as you cast this spell" population is
/// counted as the spell is cast into its X; the extra -1/-1 reads X (Lethal
/// Exploit).
#[test]
fn announce_locked_for_each_pump_counts_at_cast_into_x() {
    use crate::types::ability::{FilterProp, PtValue, QuantityExpr, QuantityRef};
    let parsed = parse(
        "Target creature gets -2/-2 until end of turn. It gets an additional -1/-1 until end of turn for each modified creature you controlled as you cast this spell. (Equipment, Auras you control, and counters are modifications.)",
        "Lethal Exploit",
        &[],
        &["Instant"],
        &[],
    );
    let root = &parsed.abilities[0];
    let extra = root.sub_ability.as_ref().expect("the additional -1/-1");
    let x = QuantityExpr::Ref {
        qty: QuantityRef::Variable {
            name: "X".to_string(),
        },
    };
    let minus_x = PtValue::Quantity(QuantityExpr::Multiply {
        factor: -1,
        inner: Box::new(x),
    });
    let Effect::Pump {
        power, toughness, ..
    } = &*extra.effect
    else {
        panic!("additional pump: {:?}", extra.effect);
    };
    assert_eq!(*power, minus_x);
    assert_eq!(*toughness, minus_x);
    let Some(QuantityExpr::Ref {
        qty: QuantityRef::ObjectCount {
            filter: TargetFilter::Typed(filter),
        },
    }) = &extra.announced_x
    else {
        panic!("announce-time count: {:?}", extra.announced_x);
    };
    assert!(
        filter.properties.contains(&FilterProp::Modified),
        "{filter:?}"
    );
    assert_eq!(
        filter.controller,
        Some(crate::types::ability::ControllerRef::You)
    );
}

/// CR 701.21a + CR 608.2c: the verbless "a land of their choice" conjunct is a
/// further sacrifice by the same player (Structural Collapse, To the
/// Slaughter's delirium mode).
#[test]
fn sacrifice_conjunct_is_a_further_sacrifice_by_the_same_player() {
    use crate::types::ability::{ControllerRef, TypeFilter};
    let collapse = parse(
        "Target player sacrifices an artifact and a land of their choice. Structural Collapse deals 2 damage to that player.",
        "Structural Collapse",
        &[],
        &["Sorcery"],
        &[],
    );
    let first = &collapse.abilities[0];
    let second = first.sub_ability.as_ref().expect("the land sacrifice");
    let Effect::Sacrifice {
        target: TargetFilter::Typed(land),
        ..
    } = &*second.effect
    else {
        panic!("land sacrifice: {:?}", second.effect);
    };
    assert_eq!(land.type_filters, vec![TypeFilter::Land]);
    assert_eq!(land.controller, Some(ControllerRef::ParentTargetController));
    let damage = second.sub_ability.as_ref().expect("the damage");
    assert!(
        matches!(&*damage.effect, Effect::DealDamage { .. }),
        "{:?}",
        damage.effect
    );

    let slaughter = parse(
        "Target player sacrifices a creature or planeswalker of their choice.\nDelirium — If there are four or more card types among cards in your graveyard, instead that player sacrifices a creature and a planeswalker of their choice.",
        "To the Slaughter",
        &[],
        &["Instant"],
        &[],
    );
    let rendered = format!("{:?}", slaughter.abilities);
    assert!(!rendered.contains("Unimplemented"), "{rendered}");
}

/// CR 122.1 + CR 608.2c: "and each other creature you control that shares a
/// creature type with it" is a mass recipient of the same counter, "other"
/// meaning other than the attacker.
#[test]
fn counter_mass_recipient_after_a_single_counter_placement() {
    let parsed = parse(
        "Whenever equipped creature attacks, put a +1/+1 counter on that creature and each other creature you control that shares a creature type with it.\nEquip {1}",
        "Holy Frazzle-Cannon",
        &[crate::types::keywords::Keyword::Equip(
            crate::types::mana::ManaCost::generic(1),
        )],
        &["Artifact"],
        &["Equipment"],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    let sub = execute.sub_ability.as_ref().expect("the kin");
    let Effect::PutCounterAll {
        target: TargetFilter::Typed(kin),
        ..
    } = &*sub.effect
    else {
        panic!("kin: {:?}", sub.effect);
    };
    let rendered = format!("{kin:?}");
    assert!(rendered.contains("SharesQuality"), "{rendered}");
    assert!(rendered.contains("DistinctFrom"), "{rendered}");
    assert!(!rendered.contains("Another"), "{rendered}");
    assert!(!rendered.contains("ParentTarget"), "{rendered}");
}

/// CR 608.2c + CR 115.1: "that creature's power" in a mass filter after
/// "Choose target creature you control" reads the announced target.
#[test]
fn that_creatures_power_in_a_filter_reads_the_sole_declared_target() {
    let parsed = parse(
        "Choose target creature you control. Destroy all creatures with power less than that creature's power.",
        "Mandate of Abaddon",
        &[],
        &["Sorcery"],
        &[],
    );
    let sub = parsed.abilities[0]
        .sub_ability
        .as_ref()
        .expect("destroy all");
    let rendered = format!("{:?}", sub.effect);
    assert!(rendered.contains("DestroyAll"), "{rendered}");
    assert!(rendered.contains("ReadsAnnounced"), "{rendered}");
    assert!(!rendered.contains("CostPaidObject"), "{rendered}");
}

/// CR 401.4: "put one of those cards on top of your library and the rest on
/// the bottom [of your library] in any order / in a random order" keeps one
/// card on top and sends the remainder to the bottom.
#[test]
fn dig_keep_on_top_and_rest_on_the_bottom_in_any_order() {
    for (name, text, order) in [
        (
            "Cream of the Crop",
            "Whenever a creature you control enters, you may look at the top X cards of your library, where X is that creature's power. If you do, put one of those cards on top of your library and the rest on the bottom of your library in any order.",
            crate::types::ability::DigRestOrder::PlayerChoice,
        ),
        (
            "Nael, Avizoa Aeronaut",
            "Flying\nDomain — Whenever Nael deals combat damage to a player, look at the top X cards of your library, where X is the number of basic land types among lands you control. Put up to one of them on top of your library and the rest on the bottom in a random order. Then if there are five basic land types among lands you control, draw a card.",
            crate::types::ability::DigRestOrder::Random,
        ),
    ] {
        let parsed = parse(text, name, &[], &["Creature"], &[]);
        let execute = parsed.triggers[0].execute.as_ref().expect("execute");
        let Effect::Dig {
            destination,
            keep_count,
            rest_destination,
            rest_order,
            ..
        } = &*execute.effect
        else {
            panic!("{name}: {:?}", execute.effect);
        };
        assert_eq!(*destination, Some(crate::types::zones::Zone::Library), "{name}");
        assert_eq!(*keep_count, Some(1), "{name}");
        assert_eq!(*rest_destination, Some(crate::types::zones::Zone::Library), "{name}");
        assert_eq!(*rest_order, order, "{name}");
    }
}

/// CR 608.2k + CR 701.8a: an untargeted "destroy that creature" in an
/// enters trigger names the creature that entered.
#[test]
fn enters_trigger_destroy_that_creature_names_the_entering_creature() {
    let parsed = parse(
        "When a nonblack creature enters, sacrifice this enchantment. If you do, destroy that creature.",
        "Grave Peril",
        &[],
        &["Enchantment"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    let destroy = execute.sub_ability.as_ref().expect("destroy");
    assert!(
        matches!(
            &*destroy.effect,
            Effect::Destroy {
                target: TargetFilter::TriggeringSource,
                ..
            }
        ),
        "{:?}",
        destroy.effect
    );
}

/// CR 122.1 + CR 608.2k: after "put a +1/+1 counter on it" names the
/// trigger's object, the gate "if it has three or more +1/+1 counters on it"
/// reads that object, while a counter on the source keeps the source reading.
#[test]
fn counter_threshold_gate_follows_the_counter_recipient() {
    use crate::types::ability::{AbilityCondition, ObjectScope, QuantityExpr, QuantityRef};
    let scope_of = |text: &str, name: &str, types: &[&str]| {
        let parsed = parse(text, name, &[], types, &[]);
        let execute = parsed.triggers[0]
            .execute
            .as_ref()
            .expect("execute")
            .clone();
        let sub = execute.sub_ability.expect("gated sub-ability");
        match sub.condition {
            Some(AbilityCondition::QuantityCheck {
                lhs:
                    QuantityExpr::Ref {
                        qty: QuantityRef::CountersOn { scope, .. },
                    },
                ..
            }) => scope,
            other => panic!("{name}: {other:?}"),
        }
    };
    assert_eq!(
        scope_of(
            "Enchant creature\nWhenever enchanted creature attacks, put a +1/+1 counter on it. Then if it has three or more +1/+1 counters on it, sacrifice this Aura.",
            "Ordeal of Nylea",
            &["Enchantment"],
        ),
        ObjectScope::EventSource
    );
    assert_eq!(
        scope_of(
            "Whenever a creature you control deals combat damage to a player, put a quest counter on this enchantment. Then if it has four or more quest counters on it, draw a card.",
            "Waterbender Ascension",
            &["Enchantment"],
        ),
        ObjectScope::Source
    );
}

/// CR 608.2c + CR 108.3: "that player's graveyard" after a card taken from an
/// opponent's graveyard is the card owner's graveyard; after a player target
/// it stays that player's (Go Blank).
#[test]
fn that_players_graveyard_after_a_graveyard_card_is_its_owners() {
    let exile_target = |text: &str, name: &str| {
        let parsed = parse(text, name, &[], &["Sorcery"], &[]);
        let mut node = parsed.abilities[0].sub_ability.as_deref();
        while let Some(link) = node {
            if let Effect::ChangeZoneAll { target, .. } = &*link.effect {
                return target.clone();
            }
            node = link.sub_ability.as_deref();
        }
        panic!("{name}: no mass exile in {:?}", parsed.abilities[0]);
    };
    assert_eq!(
        exile_target(
            "Put target creature card from an opponent's graveyard onto the battlefield tapped under your control, then exile that player's graveyard.",
            "Nurgle's Conscription",
        ),
        TargetFilter::ParentTargetOwner
    );
    assert_eq!(
        exile_target(
            "Target player discards two cards. Then exile that player's graveyard.",
            "Go Blank",
        ),
        TargetFilter::ParentTarget
    );
}

/// CR 122.1 + CR 608.2k: "then put a number of +1/+1 counters equal to that
/// creature's power on this creature" puts the counters on the source and
/// reads the returned creature's power.
#[test]
fn counters_equal_to_the_returned_creatures_power_go_on_this_creature() {
    use crate::types::ability::{ObjectScope, QuantityExpr, QuantityRef};
    let parsed = parse(
        "Vigilance\nAt the beginning of your end step, you may return another creature you control to its owner's hand, then put a number of +1/+1 counters equal to that creature's power on this creature.",
        "First Responder",
        &[crate::types::keywords::Keyword::Vigilance],
        &["Creature"],
        &["Ogre", "Citizen"],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    let put = execute.sub_ability.as_ref().expect("counter placement");
    let Effect::PutCounter { target, count, .. } = &*put.effect else {
        panic!("{:?}", put.effect);
    };
    assert_eq!(*target, TargetFilter::SelfRef);
    assert!(
        matches!(
            count,
            QuantityExpr::Ref {
                qty: QuantityRef::Power {
                    scope: ObjectScope::CostPaidObject | ObjectScope::Target,
                    ..
                }
            }
        ),
        "{count:?}"
    );
}

/// CR 201.5 + CR 611.3a: an attached static's gate that names the Equipment
/// itself reads the Equipment's counters; a bound "it" still reads the host.
#[test]
fn attached_gate_naming_this_equipment_reads_its_own_counters() {
    use crate::types::ability::StaticCondition;
    let parsed = parse(
        "At the beginning of combat on your turn, put a charge counter on this Equipment.\nEquipped creature gets +1/+1 for each counter on this Equipment.\nAs long as this Equipment has four or more counters on it, equipped creature has double strike.\nEquip—Pay {3} or remove a counter from this Equipment.",
        "Gavel of the Righteous",
        &[],
        &["Artifact"],
        &["Equipment"],
    );
    let gate = parsed
        .statics
        .iter()
        .find_map(|def| def.condition.clone())
        .expect("double strike gate");
    assert!(
        matches!(gate, StaticCondition::HasCounters { minimum: 4, .. }),
        "{gate:?}"
    );
    let host = crate::parser::oracle_static::parse_static_line(
        "Enchanted creature doesn't untap during its controller's untap step as long as it has a +1/+1 counter on it.",
    )
    .expect("host gate");
    assert!(
        matches!(
            host.condition,
            Some(StaticCondition::RecipientHasCounters { .. })
        ),
        "{host:?}"
    );
}

/// CR 115.1c: "choose a creature card at random from target opponent's
/// graveyard" announces the opponent as the ability's target; the random choice
/// reads that player's graveyard and the next instruction moves the card.
#[test]
fn choose_from_target_opponents_zone_declares_the_opponent() {
    use crate::types::ability::{ControllerRef, TypedFilter, ZoneOwner};
    let parsed = parse(
        "Flying, vigilance\n{T}: Choose a creature card at random from target opponent's graveyard. Put that card onto the battlefield under your control.",
        "Tariel, Reckoner of Souls",
        &[
            crate::types::keywords::Keyword::Flying,
            crate::types::keywords::Keyword::Vigilance,
        ],
        &["Creature"],
        &["Angel"],
    );
    let ability = &parsed.abilities[0];
    let Effect::TargetOnly { target } = &*ability.effect else {
        panic!("{:?}", ability.effect);
    };
    assert_eq!(
        *target,
        TargetFilter::Typed(TypedFilter::default().controller(ControllerRef::Opponent))
    );
    let choose = ability.sub_ability.as_ref().expect("zone choice");
    assert!(
        matches!(
            &*choose.effect,
            Effect::ChooseFromZone {
                zone_owner: ZoneOwner::TargetedPlayer,
                ..
            }
        ),
        "{:?}",
        choose.effect
    );
    let put = choose
        .sub_ability
        .as_ref()
        .expect("put onto the battlefield");
    assert!(
        matches!(&*put.effect, Effect::ChangeZone { .. }),
        "{:?}",
        put.effect
    );
}

/// CR 608.2c + CR 701.8a: "Each player chooses a creature they control. Destroy
/// the rest." Each player picks into the shared set; the destruction hits every
/// creature outside it. "Destroy all other <X>" names its own population.
#[test]
fn each_player_chooses_then_destroy_the_rest_spares_the_chosen() {
    use crate::types::ability::{FilterProp, PerPlayerScope, ZoneOwner};
    let parsed = parse(
        "Each player chooses a creature they control. Destroy the rest.",
        "Divine Reckoning",
        &[],
        &["Sorcery"],
        &[],
    );
    let ability = &parsed.abilities[0];
    assert!(
        matches!(
            &*ability.effect,
            Effect::ChooseFromZone {
                zone_owner: ZoneOwner::Each(PerPlayerScope::AllPlayers),
                count: 1,
                ..
            }
        ),
        "{:?}",
        ability.effect
    );
    assert!(ability.player_scope.is_none(), "{:?}", ability.player_scope);
    let destroy = ability.sub_ability.as_ref().expect("destroy the rest");
    let Effect::DestroyAll {
        target: TargetFilter::Typed(typed),
        ..
    } = &*destroy.effect
    else {
        panic!("{:?}", destroy.effect);
    };
    assert_eq!(
        typed.type_filters,
        vec![crate::types::ability::TypeFilter::Creature]
    );
    assert!(typed
        .properties
        .iter()
        .any(|prop| matches!(prop, FilterProp::Not { .. })));
}

/// CR 120.1 + CR 120.3e: "Each creature deals damage to itself equal to its
/// power." Every creature is the source of its own damage and its own recipient.
#[test]
fn each_creature_deals_damage_to_itself_equal_to_its_power() {
    use crate::types::ability::{EachDamageRecipient, ObjectScope, QuantityExpr, QuantityRef};
    let parsed = parse(
        "Each creature deals damage to itself equal to its power.",
        "Wave of Reckoning",
        &[],
        &["Sorcery"],
        &[],
    );
    let Effect::EachSourceDealsDamage {
        sources,
        amount,
        recipient,
    } = &*parsed.abilities[0].effect
    else {
        panic!("{:?}", parsed.abilities[0].effect);
    };
    assert!(matches!(sources, TargetFilter::Typed(_)), "{sources:?}");
    assert_eq!(*recipient, EachDamageRecipient::EachSelf);
    assert!(
        matches!(
            amount,
            QuantityExpr::Ref {
                qty: QuantityRef::Power {
                    scope: ObjectScope::BatchSource,
                    ..
                }
            }
        ),
        "{amount:?}"
    );
    // The Akroan War's chapter III restricts the sources to tapped creatures.
    let saga = parse(
        "Each tapped creature deals damage to itself equal to its power.",
        "The Akroan War",
        &[],
        &["Sorcery"],
        &[],
    );
    let Effect::EachSourceDealsDamage {
        sources: TargetFilter::Typed(tapped),
        recipient: EachDamageRecipient::EachSelf,
        ..
    } = &*saga.abilities[0].effect
    else {
        panic!("{:?}", saga.abilities[0].effect);
    };
    assert!(
        tapped
            .properties
            .contains(&crate::types::ability::FilterProp::Tapped),
        "{tapped:?}"
    );
}

/// CR 608.2c + CR 122.1: "goad each creature that had a double strike counter put
/// on it this way" goads the tracked set of the counter placement, not every
/// creature (Spectacular Showdown); the bare "a counter" form stays the same.
#[test]
fn goad_each_creature_that_had_a_named_counter_put_on_it_this_way() {
    let parsed = parse(
        "Put a double strike counter on target creature, then goad each creature that had a double strike counter put on it this way.",
        "Spectacular Showdown",
        &[],
        &["Sorcery"],
        &[],
    );
    let sub = parsed.abilities[0].sub_ability.as_ref().expect("goad sub");
    let Effect::GoadAll { target } = &*sub.effect else {
        panic!("{:?}", sub.effect);
    };
    assert!(
        matches!(target, TargetFilter::TrackedSetFiltered { .. }),
        "{target:?}"
    );
}

/// CR 608.2c: after a look/reveal puts one card onto the battlefield, the next
/// bare "it" is that card (forwarded as `ParentTarget`), never the spell or the
/// trigger's attacker (Aethermage's Touch, Winota, Joiner of Forces).
#[test]
fn it_after_a_dig_onto_the_battlefield_is_the_card_put_there() {
    fn grant_target(def: &crate::types::ability::AbilityDefinition) -> TargetFilter {
        let sub = def.sub_ability.as_ref().expect("grant sub");
        let Effect::GenericEffect {
            static_abilities, ..
        } = &*sub.effect
        else {
            panic!("{:?}", sub.effect);
        };
        let affected = static_abilities[0].affected.clone().expect("affected");
        assert!(
            def.forward_result,
            "the dig forwards the card it put: {affected:?}"
        );
        affected
    }
    let touch = parse(
        "Reveal the top four cards of your library. You may put a creature card from among them onto the battlefield. It gains \"At the beginning of your end step, return this creature to its owner's hand.\" Then put the rest of the cards revealed this way on the bottom of your library in any order.",
        "Aethermage's Touch",
        &[],
        &["Instant"],
        &[],
    );
    assert_eq!(
        grant_target(&touch.abilities[0]),
        TargetFilter::ParentTarget
    );
    let winota = parse(
        "Whenever a non-Human creature you control attacks, look at the top six cards of your library. You may put a Human creature card from among them onto the battlefield tapped and attacking. It gains indestructible until end of turn. Put the rest of the cards on the bottom of your library in a random order.",
        "Winota, Joiner of Forces",
        &[],
        &["Creature"],
        &["Human", "Warrior"],
    );
    let execute = winota.triggers[0].execute.as_ref().expect("execute");
    assert_eq!(grant_target(execute), TargetFilter::ParentTarget);
}

/// CR 400.1 + CR 406.1: a single return target located in exile ("target exiled
/// card with flashback you own") moves from exile to hand, keeping the flashback
/// and owner requirements.
#[test]
fn return_target_exiled_card_moves_from_exile() {
    let parsed = parse(
        "Return target exiled card with flashback you own to your hand.",
        "Runic Repetition",
        &[],
        &["Sorcery"],
        &[],
    );
    let Effect::ChangeZone {
        origin,
        destination,
        target: TargetFilter::Typed(card),
        ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("{:?}", parsed.abilities[0].effect);
    };
    assert_eq!(
        (*origin, *destination),
        (
            Some(crate::types::zones::Zone::Exile),
            crate::types::zones::Zone::Hand
        )
    );
    assert_eq!(card.properties.len(), 3, "{card:?}");
}

/// CR 118.3 + CR 701.26b: "Untap <count> tapped creatures you control" is one
/// chosen-object untap leg per creature named, beside the other costs of the
/// line — one for "a", two for "two", fifteen for "fifteen" (Halo Fountain).
#[test]
fn untap_n_tapped_creatures_cost_is_one_untap_leg_per_creature() {
    use crate::types::ability::{AbilityCost, FilterProp, TapStateChange};
    let parsed = parse(
        "{W}, {T}, Untap a tapped creature you control: Create a 1/1 green and white Citizen creature token.\n{W}{W}, {T}, Untap two tapped creatures you control: Draw a card.\n{W}{W}{W}{W}{W}, {T}, Untap fifteen tapped creatures you control: You win the game.",
        "Halo Fountain",
        &[],
        &["Artifact"],
        &[],
    );
    let untap_legs = |index: usize| {
        let Some(AbilityCost::Composite { costs }) = &parsed.abilities[index].cost else {
            panic!("{:?}", parsed.abilities[index].cost);
        };
        costs
            .iter()
            .filter(|cost| {
                let AbilityCost::EffectCost { effect, .. } = cost else {
                    return false;
                };
                matches!(
                    effect.as_ref(),
                    Effect::SetTapState {
                        state: TapStateChange::Untap,
                        target: TargetFilter::Typed(creature),
                        ..
                    } if creature.properties.contains(&FilterProp::Tapped)
                ) && cost.chosen_object_effect_filter().is_some()
            })
            .count()
    };
    assert_eq!([untap_legs(0), untap_legs(1), untap_legs(2)], [1, 2, 15]);
}

/// CR 601.2c + CR 702.33d: in "If this spell was kicked, it deals … to target
/// …", "it" is the spell and the clause declares its own target — even when
/// the amount reads the earlier target (Orim's Thunder) and when no earlier
/// instruction targets at all (Unstable Footing).
#[test]
fn kicked_damage_clause_keeps_the_target_it_declares() {
    use crate::types::ability::TypeFilter;
    let kicked_damage_target = |oracle: &str, name: &str| {
        let parsed = parse(oracle, name, &[], &["Instant"], &[]);
        let sub = parsed.abilities[0]
            .sub_ability
            .as_ref()
            .unwrap_or_else(|| panic!("{parsed:#?}"));
        let Effect::DealDamage { target, .. } = &*sub.effect else {
            panic!("{:?}", sub.effect);
        };
        target.clone()
    };
    let orim = kicked_damage_target(
        "Kicker {R} (You may pay an additional {R} as you cast this spell.)\nDestroy target artifact or enchantment. If this spell was kicked, it deals damage equal to that permanent's mana value to target creature.",
        "Orim's Thunder",
    );
    let TargetFilter::Typed(creature) = &orim else {
        panic!("{orim:?}");
    };
    assert_eq!(creature.type_filters, vec![TypeFilter::Creature]);
    let footing = kicked_damage_target(
        "Kicker {R} (You may pay an additional {R} as you cast this spell.)\nDamage can't be prevented this turn. If this spell was kicked, it deals 5 damage to target player or planeswalker.",
        "Unstable Footing",
    );
    assert!(
        !matches!(footing, TargetFilter::ParentTarget),
        "{footing:?}"
    );
}

#[test]
fn doubling_counters_on_the_creatures_that_got_one_this_way_reads_the_tracked_set() {
    let parsed = parse(
        "Put a +1/+1 counter on target creature you control, then double the number of +1/+1 counters on each creature that had a +1/+1 counter put on it this way.",
        "Fangs of Kalonia",
        &[],
        &["Sorcery"],
        &[],
    );
    let def = &parsed.abilities[0];
    let sub = def.sub_ability.as_ref().expect("doubling sub");
    let Effect::MultiplyCounter { target, .. } = &*sub.effect else {
        panic!("{:?}", sub.effect);
    };
    assert!(
        matches!(target, TargetFilter::TrackedSetFiltered { .. }),
        "{target:?} / parent {:?}",
        def
    );
}

#[test]
fn cast_from_among_cards_revealed_this_way_is_the_peeked_set() {
    let parsed = parse(
        "Whenever you cast a spell from your hand, reveal the top X cards of your library, where X is that spell's mana value. You may cast a spell with mana value X or less from among cards revealed this way without paying its mana cost. Put the rest on the bottom of your library in a random order.",
        "Sunbird's Invocation",
        &[],
        &["Enchantment"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    let cast = execute.sub_ability.as_ref().expect("cast sub");
    let Effect::CastFromZone {
        target,
        driver,
        constraint,
        ..
    } = &*cast.effect
    else {
        panic!("{:?}", cast.effect);
    };
    assert!(
        matches!(target, TargetFilter::ExiledBySource)
            && matches!(
                driver,
                crate::types::ability::CastFromZoneDriver::DuringResolution
            ),
        "{:?}",
        cast
    );
    let bound = format!("{constraint:?}");
    assert!(
        bound.contains("ManaValue") && bound.contains("EventSource"),
        "X is the cast spell's mana value: {bound}"
    );
}

/// CR 608.2c: "Its owner shuffles it into their library, then investigates."
/// (Blink) — the elided subject of "investigates" is the owner who moved the
/// card, not the ability's controller.
#[test]
fn then_continuation_after_an_owner_move_runs_for_that_owner() {
    let def = crate::parser::oracle_effect::parse_effect_chain(
        "Choose target creature. Its owner shuffles it into their library, then investigates.",
        crate::types::ability::AbilityKind::Spell,
    );
    let mut node = Some(&def);
    let mut scope = None;
    while let Some(current) = node {
        if matches!(current.effect.as_ref(), Effect::Investigate) {
            scope = Some(current.player_scope.clone());
        }
        node = current.sub_ability.as_deref();
    }
    let published = format!("{scope:?}");
    assert!(
        published.contains("TrackedSetPossessor")
            && published.contains("Owner")
            && published.contains("OwnerLibraryShuffleSubject"),
        "the shuffle's owners investigate: {def:#?}"
    );
}

/// CR 611.2c: "That spell has undaunted." after a cast-from-exile grant gives
/// the keyword to the spell cast through it (a player grant of
/// `CastWithKeyword` keyed to the exiled card), never to the trigger's source.
#[test]
fn that_spell_has_keyword_rides_the_exile_cast_grant() {
    let def = crate::parser::oracle_effect::parse_effect_chain(
        "Look at the top four cards of your library. You may exile a creature card from among them. Put the rest on the bottom of your library in any order. For as long as that card remains exiled, you may cast it. That spell has undaunted.",
        crate::types::ability::AbilityKind::Spell,
    );
    let text = format!("{def:?}");
    assert!(
        text.contains("CastWithKeyword")
            && text.contains("Undaunted")
            && !text.contains("TriggeringSource"),
        "{def:#?}"
    );
}

/// CR 115.1a + CR 109.1: "target creatures and/or other planeswalkers" is a
/// union of both classes; the planeswalker leg excludes the source.
#[test]
fn and_or_other_type_leg_joins_the_target_union() {
    use crate::types::ability::{FilterProp, TypeFilter};
    let def = crate::parser::oracle_effect::parse_effect_chain(
        "Destroy up to three target creatures and/or other planeswalkers.",
        crate::types::ability::AbilityKind::Spell,
    );
    let Effect::Destroy { target, .. } = def.effect.as_ref() else {
        panic!("{def:#?}");
    };
    let TargetFilter::Or { filters } = target else {
        panic!("{target:#?}");
    };
    let legs: Vec<_> = filters
        .iter()
        .map(|leg| match leg {
            TargetFilter::Typed(typed) => (
                typed.type_filters.clone(),
                typed.properties.contains(&FilterProp::Another),
            ),
            other => panic!("{other:#?}"),
        })
        .collect();
    assert_eq!(
        legs,
        vec![
            (vec![TypeFilter::Creature], false),
            (vec![TypeFilter::Planeswalker], true)
        ]
    );
}

/// CR 603.2c + CR 608.2d: "become a copy of an artifact or creature card from
/// among those cards" in a batched trigger picks one of the trigger's cards as
/// the copy resolves — a batch-member filter chosen at resolution, not a
/// stack target over the battlefield.
#[test]
fn copy_from_among_those_cards_is_a_resolution_choice_of_the_batch() {
    use crate::types::ability::{FilterProp, TargetChoiceTiming};
    let parsed = parse(
        "Whenever one or more cards leave your graveyard, put a +1/+1 counter on this creature, then you may have this creature become a copy of an artifact or creature card from among those cards until end of turn.",
        "Spirit of Resilience",
        &[],
        &["Creature"],
        &["Spirit", "Warrior"],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let copy = execute.sub_ability.as_deref().expect("copy");
    let Effect::BecomeCopy { target, .. } = copy.effect.as_ref() else {
        panic!("{copy:#?}");
    };
    assert!(
        crate::types::ability::filter_contains_filter_prop(target, &|prop| matches!(
            prop,
            FilterProp::TriggerBatchMember
        )),
        "{target:#?}"
    );
    assert_eq!(copy.target_choice_timing, TargetChoiceTiming::Resolution);
}

/// CR 607.2a + CR 608.2c: "if there are four or more cards exiled with this
/// artifact, choose one of them at random" picks from the artifact's linked
/// exile pile, whoever owns those cards — not from every card its controller
/// owns in exile.
#[test]
fn one_of_them_after_linked_exile_count_reads_the_linked_pile() {
    use crate::types::ability::{CardSelectionMode, ZoneChoiceCandidateSource, ZoneOwner};
    let parsed = parse(
        "Imprint — Whenever a player casts an instant or sorcery spell from their hand, exile it instead of putting it into a graveyard as it resolves.\nAt the beginning of your upkeep, if there are four or more cards exiled with this artifact, choose one of them at random. You may cast it without paying its mana cost.",
        "River Song's Diary",
        &[],
        &["Artifact"],
        &["Book"],
    );
    let upkeep = parsed.triggers[1].execute.as_deref().expect("execute");
    let Effect::ChooseFromZone {
        zone_owner,
        filter,
        candidate_source,
        selection,
        ..
    } = upkeep.effect.as_ref()
    else {
        panic!("{upkeep:#?}");
    };
    assert_eq!(*zone_owner, ZoneOwner::AllOwners);
    assert_eq!(filter.as_ref(), Some(&TargetFilter::ExiledBySource));
    assert_eq!(*candidate_source, ZoneChoiceCandidateSource::Direct);
    assert_eq!(*selection, CardSelectionMode::Random);
}

/// CR 102.1 + CR 601.2: "Whenever another player casts a spell from anywhere
/// other than their hand" scopes the caster to every player but you.
#[test]
fn another_player_casts_scopes_the_caster_to_not_you() {
    let parsed = parse(
        "Whenever another player casts a spell from anywhere other than their hand, draw a card.",
        "Aerial Extortionist",
        &[],
        &["Creature"],
        &["Bird", "Soldier"],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(
        trigger.valid_target,
        Some(TargetFilter::Not {
            filter: Box::new(TargetFilter::Controller)
        }),
        "{trigger:#?}"
    );
}

/// CR 903.3: "from another legendary source that's not a commander" excludes a
/// commander from the SOURCE filter of the copied ability.
#[test]
fn ability_source_not_a_commander_restricts_the_source() {
    let parsed = parse(
        "{1}, {T}: Copy target activated or triggered ability you control from another legendary source that's not a commander. You may choose new targets for the copy. (Mana abilities can't be targeted.)",
        "The Peregrine Dynamo",
        &[],
        &["Artifact", "Creature"],
        &["Construct"],
    );
    let debug = format!("{:?}", parsed.abilities[0].effect);
    assert!(
        debug.contains("AbilitySourceMatches")
            && debug.contains("IsCommander")
            && debug.contains("Legendary"),
        "{debug}"
    );
}

/// CR 608.2d: "that player may A or B" — the subject's may covers the whole
/// choice, and that player (not the controller) chooses the option.
#[test]
fn that_player_may_a_or_b_is_one_optional_choice_by_that_player() {
    use crate::types::ability::PlayerFilter;
    let parsed = parse(
        "At the beginning of each player's upkeep, that player may put a doom counter on this artifact or remove a doom counter from it. Then if it has three or more doom counters on it, sacrifice this artifact. When you do, it deals 6 damage to each creature.",
        "Lavabrink Floodgates",
        &[],
        &["Artifact"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    assert!(execute.optional, "{execute:#?}");
    let Effect::ChooseOneOf {
        chooser, branches, ..
    } = execute.effect.as_ref()
    else {
        panic!("{execute:#?}");
    };
    assert_eq!(*chooser, PlayerFilter::ScopedPlayer);
    assert!(
        branches.iter().all(|branch| !branch.optional),
        "{branches:#?}"
    );
}

/// CR 115.1 + CR 118.1 + CR 608.2c: "you may pay an amount of {E} equal to
/// target nonland permanent's mana value. When you do, destroy that permanent."
/// The payment's amount announces the target, and the reflexive destroy names it.
#[test]
fn energy_amount_equal_to_a_targets_mana_value_announces_the_destroyed_target() {
    let t = "When this creature dies, you may pay an amount of {E} equal to target nonland permanent's mana value. When you do, destroy that permanent.";
    let parsed = crate::parser::parse_oracle_text(
        t,
        "Behemoth of Vault 0",
        &[],
        &["Creature".to_string()],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    let Effect::PayCost {
        cost: crate::types::ability::AbilityCost::PayEnergy { amount },
        ..
    } = execute.effect.as_ref()
    else {
        panic!("{execute:#?}");
    };
    assert!(
        matches!(
            amount,
            QuantityExpr::Ref {
                qty: QuantityRef::TargetObjectManaValue { .. }
            }
        ),
        "{amount:?}"
    );
    let sub = execute.sub_ability.as_deref().expect("reflexive destroy");
    assert!(matches!(
        sub.effect.as_ref(),
        Effect::Destroy {
            target: TargetFilter::ParentTarget,
            ..
        }
    ));
}

/// CR 109.2 + CR 400.1: in "target spell, nonland permanent, or card in a
/// graveyard" (Endless Detour) the zone belongs to the bare "card" leg only:
/// the spell is on the stack, the permanent on the battlefield, and the card
/// may be any card in a graveyard, lands included. Bare type legs borrow the
/// trailing noun instead, and share its zone.
#[test]
fn a_trailing_card_in_a_graveyard_keeps_its_zone_to_itself() {
    use crate::types::ability::{FilterProp, TypeFilter, TypedFilter};
    use crate::types::zones::Zone;
    let card_in_graveyard = TargetFilter::Typed(TypedFilter {
        type_filters: vec![TypeFilter::Card],
        properties: vec![FilterProp::InZone {
            zone: Zone::Graveyard,
        }],
        ..Default::default()
    });
    let nonland_permanent = TargetFilter::Typed(TypedFilter {
        type_filters: vec![
            TypeFilter::Permanent,
            TypeFilter::Non(Box::new(TypeFilter::Land)),
        ],
        ..Default::default()
    });
    for (text, expected) in [
        (
            "target spell, nonland permanent, or card in a graveyard",
            vec![
                TargetFilter::StackSpell,
                nonland_permanent.clone(),
                card_in_graveyard.clone(),
            ],
        ),
        (
            "target nonland permanent or card in a graveyard",
            vec![nonland_permanent.clone(), card_in_graveyard.clone()],
        ),
        (
            "target spell or card in a graveyard",
            vec![TargetFilter::StackSpell, card_in_graveyard.clone()],
        ),
    ] {
        let (filter, rest) = crate::parser::oracle_target::parse_target(text);
        assert_eq!(rest, "", "{text}");
        assert_eq!(filter, TargetFilter::Or { filters: expected }, "{text}");
    }
    // Bare type legs borrow the trailing noun, so they keep its zone (Rob the
    // Hoard): every leg is a card in your graveyard.
    let (filter, _) = crate::parser::oracle_target::parse_target(
        "target artifact, enchantment, or legendary card from your graveyard",
    );
    let TargetFilter::Or { filters } = filter else {
        panic!("expected Or: {filter:?}");
    };
    assert_eq!(filters.len(), 3);
    for leg in &filters {
        assert!(
            matches!(leg, TargetFilter::Typed(typed) if typed.properties.contains(&FilterProp::InZone {
                zone: Zone::Graveyard,
            })),
            "{leg:?}"
        );
    }
}

/// CR 107.3a + CR 601.2b: "Kicker {X}. X can't be 0." (Thieving Skydiver) is a
/// floor on the X announced with the kicker. The permanent spell has no spell
/// ability, so the floor is one of the card's announcement bounds.
#[test]
fn x_cant_be_zero_beside_a_kicker_x_is_an_announcement_floor() {
    use crate::types::ability::{CastingRestriction, Comparator};
    let r = parse(
        "Kicker {X}. X can't be 0. (You may pay an additional {X} as you cast this spell.)\nFlying\nWhen this creature enters, if it was kicked, gain control of target artifact with mana value X or less. If that artifact is an Equipment, attach it to this creature.",
        "Thieving Skydiver",
        &[
            crate::types::keywords::Keyword::Flying,
            crate::types::keywords::Keyword::Kicker(crate::types::mana::ManaCost::Cost {
                shards: vec![crate::types::mana::ManaCostShard::X],
                generic: 0,
            }),
        ],
        &["Creature"],
        &["Human", "Rogue"],
    );
    assert_eq!(
        r.casting_restrictions,
        vec![CastingRestriction::AnnouncedXBound {
            comparator: Comparator::GE,
            bound: QuantityExpr::Fixed { value: 1 },
        }]
    );
    assert!(r.additional_cost.is_some());
}

/// CR 601.2f: a top-of-library cast permission's "by <cost> in addition to
/// paying their other costs" rider is an additional cost on the permission (Into
/// the Pit), while the "rather than pay its mana cost" rider stays an
/// alternative one (Bolas's Citadel).
#[test]
fn top_of_library_permission_carries_an_additional_or_alternative_cost() {
    use crate::types::ability::{AbilityCost, SacrificeRequirement, TypeFilter};
    use crate::types::statics::{CastCostMode, StaticMode};
    let extra = |oracle: &str, name: &str| {
        let r = parse(oracle, name, &[], &["Enchantment"], &[]);
        r.statics
            .iter()
            .find_map(|s| match &s.mode {
                StaticMode::TopOfLibraryCastPermission { extra_cost, .. } => {
                    Some(extra_cost.clone())
                }
                _ => None,
            })
            .expect("the permission is read")
    };
    let pit = extra(
        "You may look at the top card of your library any time.\nYou may cast spells from the top of your library by sacrificing a nonland permanent in addition to paying their other costs.",
        "Into the Pit",
    )
    .expect("the sacrifice is a cost of the permission");
    assert_eq!(pit.mode, CastCostMode::Additional);
    let AbilityCost::Sacrifice(sacrifice) = &pit.cost else {
        panic!("expected a sacrifice, got {:?}", pit.cost);
    };
    assert_eq!(sacrifice.requirement, SacrificeRequirement::count(1));
    let TargetFilter::Typed(typed) = &sacrifice.target else {
        panic!(
            "expected a typed permanent filter, got {:?}",
            sacrifice.target
        );
    };
    assert!(typed.type_filters.contains(&TypeFilter::Permanent));
    assert!(typed
        .type_filters
        .contains(&TypeFilter::Non(Box::new(TypeFilter::Land))));

    let citadel = extra(
        "You may look at the top card of your library any time.\nYou may play lands and cast spells from the top of your library. If you cast a spell this way, pay life equal to its mana value rather than pay its mana cost.\n{T}, Sacrifice ten nonland permanents: Each opponent loses 10 life.",
        "Bolas's Citadel",
    )
    .expect("the life payment is a cost of the permission");
    assert_eq!(citadel.mode, CastCostMode::Alternative);
    assert!(matches!(citadel.cost, AbilityCost::PayLife { .. }));
}

/// CR 115.7d + CR 115.1: "choose new targets for any number of other spells
/// and/or abilities" (Boltbender) offers the retarget for every matching stack
/// object and targets none of them, while "choose new targets for target spell
/// or ability" still targets the one object it changes.
#[test]
fn choose_new_targets_for_any_number_of_stack_objects_targets_none() {
    use crate::types::ability::EffectScope;
    use crate::types::game_state_kinds::RetargetScope;
    let card = parse(
        "When this creature is turned face up, you may choose new targets for any number of other spells and/or abilities.",
        "Boltbender",
        &[],
        &["Creature"],
        &["Goblin", "Wizard"],
    );
    let execute = card.triggers[0].execute.as_deref().expect("execute");
    let Effect::ChangeTargets {
        target,
        subjects,
        scope,
        forced_to,
        new_target,
        pick: crate::types::ability::RetargetPick::Chosen,
    } = &*execute.effect
    else {
        panic!("expected a retarget, got {:?}", execute.effect);
    };
    assert_eq!(*subjects, EffectScope::All);
    assert_eq!(*scope, RetargetScope::All);
    assert!(forced_to.is_none() && new_target.is_none());
    assert_eq!(
        *target,
        TargetFilter::Or {
            filters: vec![
                TargetFilter::StackSpell,
                TargetFilter::StackAbility {
                    controller: None,
                    tag: None,
                    kind: None,
                },
            ],
        }
    );
    assert!(
        execute.effect.target_filter().is_none(),
        "nothing is targeted"
    );

    let single = parse(
        "You may choose new targets for target spell or ability.",
        "Redirect Test",
        &[],
        &["Instant"],
        &[],
    );
    let Effect::ChangeTargets { subjects, .. } = &*single.abilities[0].effect else {
        panic!("expected a retarget, got {:?}", single.abilities[0].effect);
    };
    assert_eq!(*subjects, EffectScope::Single);
    assert!(single.abilities[0].effect.target_filter().is_some());
}

/// CR 701.8a + CR 609.1: Cobra Trap's alternative cost is gated on a noncreature
/// permanent its caster controlled having been destroyed this turn by a spell or
/// ability an opponent controlled; the cause clause is optional in the grammar.
#[test]
fn trap_alternative_cost_reads_a_destroyed_this_turn_condition() {
    use crate::parser::oracle_condition::parse_restriction_condition;
    use crate::types::ability::{
        Comparator, ControllerRef, ParsedCondition, SpellCastingOptionKind, TypeFilter,
    };

    let def = parse(
        "If a noncreature permanent under your control was destroyed this turn by a spell or ability an opponent controlled, you may pay {G} rather than pay this spell's mana cost.\nCreate four 1/1 green Snake creature tokens.",
        "Cobra Trap",
        &[],
        &["Instant"],
        &["Trap"],
    );
    let option = def
        .casting_options
        .iter()
        .find(|option| option.kind == SpellCastingOptionKind::AlternativeCost)
        .expect("the trap's alternative cost is a casting option");
    let Some(ParsedCondition::QuantityComparison {
        lhs:
            QuantityExpr::Ref {
                qty: QuantityRef::DestroyedThisTurn { filter, caused_by },
            },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    }) = &option.condition
    else {
        panic!(
            "expected a destroyed-this-turn condition, got {:?}",
            option.condition
        );
    };
    assert_eq!(*caused_by, Some(ControllerRef::Opponent));
    let TargetFilter::Typed(filter) = filter else {
        panic!("expected a typed permanent filter, got {filter:?}");
    };
    assert_eq!(filter.controller, Some(ControllerRef::You));
    assert!(filter.type_filters.contains(&TypeFilter::Permanent));
    assert!(filter
        .type_filters
        .contains(&TypeFilter::Non(Box::new(TypeFilter::Creature))));
    assert!(def
        .abilities
        .iter()
        .all(|ability| !matches!(ability.effect.as_ref(), Effect::PayCost { .. })));

    // Without a cause clause any destruction counts, a state-based one included.
    let Some(ParsedCondition::QuantityComparison {
        lhs:
            QuantityExpr::Ref {
                qty: QuantityRef::DestroyedThisTurn { caused_by, .. },
            },
        ..
    }) = parse_restriction_condition("a creature you control was destroyed this turn")
    else {
        panic!("the cause clause is optional");
    };
    assert_eq!(caused_by, None);
}

/// CR 608.2c + CR 120.1: after "Put that card onto the battlefield, then shuffle
/// the rest into your library", "that creature" and "it" name the revealed card:
/// the Demon gate tests it, it deals the damage, and "its power" is its own.
#[test]
fn revealed_permanent_is_the_subject_of_the_gated_damage() {
    use crate::types::ability::{AbilityCondition, DamageSource, ObjectScope, PlayerFilter};

    let def = parse(
        "Menace\nRuinous Ascension — When this creature deals combat damage to a player, sacrifice it. If you do, reveal cards from the top of your library until you reveal a creature card. Put that card onto the battlefield, then shuffle the rest into your library. If that creature is a Demon, it deals damage equal to its power to each opponent.",
        "Aspiring Champion",
        &[crate::types::keywords::Keyword::Menace],
        &["Creature"],
        &["Astartes", "Warrior"],
    );
    let mut node = def.triggers[0]
        .execute
        .as_deref()
        .expect("the trigger has an execute chain");
    let damage = loop {
        if matches!(&*node.effect, Effect::DamageEachPlayer { .. }) {
            break node;
        }
        node = node
            .sub_ability
            .as_deref()
            .expect("the chain reaches the damage clause");
    };
    let Effect::DamageEachPlayer {
        amount: QuantityExpr::Ref {
            qty: QuantityRef::Power { scope, .. },
        },
        player_filter: PlayerFilter::Opponent,
        damage_source,
    } = &*damage.effect
    else {
        panic!("expected damage to each opponent, got {:?}", damage.effect);
    };
    assert_eq!(*scope, ObjectScope::Demonstrative);
    assert_eq!(
        *damage_source,
        Some(DamageSource::Referent { object: None })
    );
    let Some(AbilityCondition::TargetMatchesFilter { subject, .. }) = &damage.condition else {
        panic!("expected the Demon gate, got {:?}", damage.condition);
    };
    assert_eq!(*subject, ObjectScope::Demonstrative);
}

/// CR 115.9a + CR 608.2c: "target spell or ability with one or more targets"
/// keeps both kinds and the target-count requirement, and the later "that spell
/// or ability" is the chosen object.
#[test]
fn chosen_stack_object_with_one_or_more_targets_is_the_retarget_subject() {
    use crate::types::ability::{Comparator, FilterProp};

    let def = parse(
        "Choose target spell or ability with one or more targets. Roll a d20 and add the greatest power among creatures you control.\n1—14 | You may choose new targets for that spell or ability.\n15+ | You may choose new targets for that spell or ability. Then copy it. You may choose new targets for the copy.",
        "Wyll's Reversal",
        &[],
        &["Instant"],
        &[],
    );
    let ability = &def.abilities[0];
    let Effect::TargetOnly {
        target: TargetFilter::Or { filters },
    } = &*ability.effect
    else {
        panic!(
            "expected a spell-or-ability target, got {:?}",
            ability.effect
        );
    };
    assert_eq!(filters.len(), 2);
    let requirement = FilterProp::ChosenTargetCount {
        comparator: Comparator::GE,
        count: 1,
    };
    for leg in filters {
        let TargetFilter::And { filters: parts } = leg else {
            panic!("expected each leg to carry the target-count requirement, got {leg:?}");
        };
        assert!(
            parts.iter().any(|part| matches!(
                part,
                TargetFilter::Typed(tf) if tf.properties.contains(&requirement)
            )),
            "missing requirement in {leg:?}"
        );
    }
    let roll = ability.sub_ability.as_deref().expect("the d20 roll");
    let Effect::RollDie { results, .. } = &*roll.effect else {
        panic!("expected the d20 roll, got {:?}", roll.effect);
    };
    for branch in results {
        let Effect::ChangeTargets { target, .. } = &*branch.effect.effect else {
            panic!("expected a retarget, got {:?}", branch.effect.effect);
        };
        assert_eq!(*target, TargetFilter::ParentTarget);
    }
}

/// CR 122.1 + CR 122.5 + CR 608.2d: "a counter of each kind not on <the
/// destination>" and "one or more counters" are counter-move selections.
#[test]
fn counter_moves_of_each_kind_and_one_or_more_are_selections() {
    use crate::types::ability::{CounterKindScope, CounterMoveSelection};

    let def = parse(
        "{T}: Move a counter of each kind not on Goldberry from another target permanent you control onto Goldberry.\n{U}, {T}: Move one or more counters from Goldberry onto another target permanent you control. If you do, draw a card.",
        "Goldberry, River-Daughter",
        &[],
        &["Creature"],
        &["Nymph"],
    );
    let Effect::MoveCounters {
        source,
        counter_type: None,
        count: None,
        selection,
        target: TargetFilter::SelfRef,
        ..
    } = &*def.abilities[0].effect
    else {
        panic!(
            "expected a move onto Goldberry, got {:?}",
            def.abilities[0].effect
        );
    };
    assert_eq!(
        *selection,
        CounterMoveSelection::OneOfEachKind {
            kinds: CounterKindScope::AbsentFromDestination,
        }
    );
    assert!(
        matches!(source, TargetFilter::Typed(_)),
        "the source is the targeted permanent: {source:?}"
    );

    let second = &def.abilities[1];
    let Effect::MoveCounters {
        source: TargetFilter::SelfRef,
        selection,
        target: TargetFilter::Typed(_),
        ..
    } = &*second.effect
    else {
        panic!("expected a move off Goldberry, got {:?}", second.effect);
    };
    assert_eq!(*selection, CounterMoveSelection::StackTargetOneOrMore);
    let draw = second
        .sub_ability
        .as_deref()
        .expect("\"If you do, draw a card\" follows");
    assert!(matches!(&*draw.effect, Effect::Draw { .. }), "{draw:?}");
}

/// CR 727.1 + CR 727.5: Karn Liberated's −14 restarts the game, exempting the
/// non-Aura permanent cards exiled with Karn; "those cards" afterwards are the
/// exempt cards, put onto the battlefield under Karn's controller.
#[test]
fn restart_the_game_carries_its_exempt_cards() {
    use crate::types::zones::Zone;

    let def = parse(
        "[+4]: Target player exiles a card from their hand.\n[−3]: Exile target permanent.\n[−14]: Restart the game, leaving in exile all non-Aura permanent cards exiled with Karn. Then put those cards onto the battlefield under your control.",
        "Karn Liberated",
        &[],
        &["Legendary", "Planeswalker"],
        &["Karn"],
    );
    let restart = &def.abilities[2];
    let Effect::RestartGame {
        exempt: Some(exempt),
    } = &*restart.effect
    else {
        panic!("expected a restart, got {:?}", restart.effect);
    };
    let text = format!("{exempt:?}");
    assert!(
        text.contains("ExiledBySource") || text.contains("ExiledWithSource"),
        "the exempt cards are the ones exiled with Karn: {text}"
    );
    assert!(text.contains("Aura"), "Auras are not exempt: {text}");
    let then = restart.sub_ability.as_ref().expect("then put those cards");
    assert!(
        matches!(
            &*then.effect,
            Effect::ChangeZoneAll {
                destination: Zone::Battlefield,
                target: TargetFilter::TrackedSet { .. },
                ..
            }
        ),
        "those cards come onto the battlefield: {:?}",
        then.effect
    );
}

/// CR 608.2d: "a <A> card and/or a <B> card from among them" keeps up to one
/// card for each description — two cards when both are there — not one card
/// matching either (In the Presence of Ages).
#[test]
fn dig_keep_of_a_card_and_or_another_card_keeps_one_of_each() {
    use crate::types::ability::ChooseFromZoneConstraint;

    let def = parse(
        "Reveal the top four cards of your library. You may put a creature card and/or a land card from among them into your hand. Put the rest into your graveyard.",
        "In the Presence of Ages",
        &[],
        &["Instant"],
        &[],
    );
    let Effect::Dig {
        keep_count,
        up_to,
        filter,
        constraint,
        ..
    } = &*def.abilities[0].effect
    else {
        panic!("expected a dig, got {:?}", def.abilities[0].effect);
    };
    assert_eq!(*keep_count, Some(2), "one card for each description");
    assert!(*up_to, "and/or: either or both may go unchosen");
    assert!(matches!(filter, TargetFilter::Or { filters } if filters.len() == 2));
    assert!(
        matches!(
            constraint,
            Some(ChooseFromZoneConstraint::MatchEachFilter { filters }) if filters.len() == 2
        ),
        "each kept card fills a different description: {constraint:?}"
    );
}

/// Green Sun's Twilight: "the top X plus one cards"; the chosen creature and/or
/// land card go to the hand, or, with X 5 or more, all of them onto the
/// battlefield or all into the hand (the controller's choice).
#[test]
fn green_suns_twilight_reveals_x_plus_one_and_chooses_the_kept_zone() {
    use crate::types::ability::{AbilityCondition, ChooseFromZoneConstraint};
    use crate::types::zones::Zone;

    let def = parse(
        "Reveal the top X plus one cards of your library. Choose a creature card and/or a land card from among them. Put those cards into your hand and the rest on the bottom of your library in a random order. If X is 5 or more, instead put the chosen cards onto the battlefield or into your hand and the rest on the bottom of your library in a random order.",
        "Green Sun's Twilight",
        &[],
        &["Sorcery"],
        &[],
    );
    let dig = &def.abilities[0];
    let Effect::Dig {
        count,
        keep_count,
        up_to,
        constraint,
        destination,
        rest_destination,
        rest_order,
        reveal,
        ..
    } = &*dig.effect
    else {
        panic!("expected a dig, got {:?}", dig.effect);
    };
    let count_text = format!("{count:?}");
    assert!(count_text.contains("Offset"), "X plus one: {count_text}");
    assert!(*reveal);
    assert_eq!(*keep_count, Some(2));
    assert!(!*up_to, "choosing is mandatory");
    assert!(matches!(
        constraint,
        Some(ChooseFromZoneConstraint::MatchEachFilter { .. })
    ));
    assert_eq!(
        *destination, None,
        "the chosen cards wait for the next instruction"
    );
    assert_eq!(*rest_destination, Some(Zone::Library));
    assert_eq!(format!("{rest_order:?}"), "Random");
    let to_hand = dig
        .sub_ability
        .as_ref()
        .expect("put those cards into your hand");
    assert!(
        matches!(
            &*to_hand.effect,
            Effect::ChangeZoneAll {
                destination: Zone::Hand,
                target: TargetFilter::TrackedSet { .. },
                ..
            }
        ),
        "{:?}",
        to_hand.effect
    );
    let instead = to_hand
        .sub_ability
        .as_ref()
        .expect("the X 5 or more branch");
    assert!(
        matches!(
            instead.condition,
            Some(AbilityCondition::ConditionInstead { .. })
        ),
        "{:?}",
        instead.condition
    );
    let Effect::ChooseOneOf { branches, .. } = &*instead.effect else {
        panic!("expected a zone choice, got {:?}", instead.effect);
    };
    let zones: Vec<_> = branches
        .iter()
        .map(|branch| match &*branch.effect {
            Effect::ChangeZoneAll {
                origin,
                destination,
                ..
            } => {
                assert_eq!(
                    *origin,
                    Some(Zone::Library),
                    "the chosen cards are still there"
                );
                *destination
            }
            other => panic!("expected a move, got {other:?}"),
        })
        .collect();
    assert_eq!(zones, [Zone::Battlefield, Zone::Hand]);
    assert!(
        instead.sub_ability.is_none(),
        "the rest keep the look's placement: {:?}",
        instead.sub_ability
    );
}

/// CR 608.2d + CR 701.17a: "a creature card and/or a land card from among them"
/// after a mill picks one milled card per description, then moves the chosen
/// cards; the pick is optional ("You may").
#[test]
fn mill_then_a_card_and_or_another_card_chooses_one_of_each_milled() {
    use crate::types::ability::{ChooseFromZoneConstraint, ZoneChoiceCandidateSource};
    use crate::types::zones::Zone;
    let parsed = parse(
        "Whenever this creature enters or attacks, mill five cards. You may put a creature card and/or a land card from among them into your hand.",
        "Sludge Titan",
        &[],
        &["Creature"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_ref().expect("execute");
    assert!(
        matches!(&*execute.effect, Effect::Mill { .. }),
        "{:?}",
        execute.effect
    );
    let choice = execute.sub_ability.as_ref().expect("the pick");
    let Effect::ChooseFromZone {
        count,
        zone,
        candidate_source,
        up_to,
        constraint,
        ..
    } = &*choice.effect
    else {
        panic!(
            "expected a choice among the milled cards, got {:?}",
            choice.effect
        );
    };
    assert_eq!(*count, 2);
    assert_eq!(*zone, Zone::Graveyard);
    assert_eq!(*candidate_source, ZoneChoiceCandidateSource::Tracked);
    assert!(*up_to, "you may");
    assert!(matches!(
        constraint,
        Some(ChooseFromZoneConstraint::MatchEachFilter { filters }) if filters.len() == 2
    ));
    let put = choice.sub_ability.as_ref().expect("put the chosen cards");
    assert!(
        matches!(
            &*put.effect,
            Effect::ChangeZoneAll {
                origin: Some(Zone::Graveyard),
                destination: Zone::Hand,
                target: TargetFilter::TrackedSet { .. },
                ..
            }
        ),
        "{:?}",
        put.effect
    );
}

/// CR 614.15 + CR 608.2c: "You may put that card onto the battlefield instead
/// of putting it into your hand if <condition>" names the delivery it replaces
/// before its trailing condition; it overrides the search's hand delivery.
#[test]
fn caravan_vigil_may_put_the_found_land_onto_the_battlefield_instead() {
    use crate::types::zones::Zone;
    let parsed = parse(
        "Search your library for a basic land card, reveal it, put it into your hand, then shuffle.\nMorbid — You may put that card onto the battlefield instead of putting it into your hand if a creature died this turn.",
        "Caravan Vigil",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    assert_eq!(
        parsed.abilities.len(),
        1,
        "the override joins the search: {json}"
    );
    let search = &parsed.abilities[0];
    assert!(matches!(&*search.effect, Effect::SearchLibrary { .. }));
    let to_hand = search.sub_ability.as_ref().expect("put it into your hand");
    assert!(
        matches!(
            &*to_hand.effect,
            Effect::ChangeZone {
                destination: Zone::Hand,
                ..
            }
        ),
        "{:?}",
        to_hand.effect
    );
    let instead = to_hand
        .sub_ability
        .iter()
        .chain(
            to_hand
                .sub_ability
                .as_ref()
                .and_then(|s| s.sub_ability.as_ref()),
        )
        .find(|node| {
            node.condition
                .as_ref()
                .is_some_and(crate::types::ability::AbilityCondition::is_instead_override)
        })
        .unwrap_or_else(|| panic!("the morbid override: {json}"));
    // CR 614.15 + CR 608.2d: "you may … instead of putting it into your hand"
    // is a choice between the two destinations, not a skippable move.
    assert!(!instead.optional, "declining still delivers the card");
    let Effect::ChooseOneOf { branches, .. } = &*instead.effect else {
        panic!("expected a choice of destination, got {:?}", instead.effect);
    };
    let zones: Vec<_> = branches
        .iter()
        .map(|branch| match &*branch.effect {
            Effect::ChangeZone { destination, .. } => *destination,
            other => panic!("expected a move, got {other:?}"),
        })
        .collect();
    assert_eq!(zones, [Zone::Battlefield, Zone::Hand]);
    assert!(
        matches!(
            instead.sub_ability.as_deref().map(|s| &*s.effect),
            Some(Effect::Shuffle { .. })
        ),
        "the shuffle follows either destination: {:?}",
        instead.sub_ability
    );
}

/// CR 702.122b + CR 702.122c + CR 603.4: Adrestia's attack trigger is gated on
/// an Assassin having crewed it this turn: an intervening-if over the crew
/// ledger, read against the crewer as it was when it was tapped, so the whole
/// trigger (the draw and the type change) is behind it.
#[test]
fn adrestia_attack_trigger_is_gated_on_an_assassin_crewer() {
    use crate::types::ability::{
        Comparator, CrewRelation, QuantityExpr, QuantityRef, TriggerCondition,
    };
    let parsed = parse(
        "Islandwalk (This creature can't be blocked as long as defending player controls an Island.)\nWhenever Adrestia attacks, if an Assassin crewed it this turn, draw a card. Adrestia becomes an Assassin in addition to its other types until end of turn.\nCrew 1",
        "Adrestia",
        &[],
        &["Legendary", "Artifact"],
        &["Vehicle"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let [trigger] = parsed.triggers.as_slice() else {
        panic!("one trigger: {json}");
    };
    let Some(TriggerCondition::QuantityComparison {
        lhs:
            QuantityExpr::Ref {
                qty:
                    QuantityRef::CrewHistoryCount {
                        relation: CrewRelation::CrewedSource,
                        filter: Some(filter),
                    },
            },
        comparator: Comparator::GE,
        rhs: QuantityExpr::Fixed { value: 1 },
    }) = &trigger.condition
    else {
        panic!("crewed-by-an-Assassin gate: {json}");
    };
    assert!(
        serde_json::to_string(filter).unwrap().contains("Assassin"),
        "{json}"
    );
    let execute = trigger.execute.as_ref().expect("execute");
    assert!(matches!(&*execute.effect, Effect::Draw { .. }), "{json}");
    assert!(json.contains("Assassin"), "{json}");
    assert!(
        execute.sub_ability.is_some(),
        "the type change follows: {json}"
    );
}

/// CR 205.2a + CR 608.2k + CR 614.1a: Gale's trigger casts up to one target
/// card of the other type: an instant or sorcery card in your graveyard that
/// shares no card type with the triggering spell. The spell cast this way is
/// exiled instead of going to your graveyard.
#[test]
fn gale_casts_a_card_of_the_other_type_from_the_graveyard() {
    use crate::types::ability::{FilterProp, SharedQuality, SharedQualityRelation, TypeFilter};
    let parsed = parse(
        "Whenever you cast an instant or sorcery spell from your hand, you may cast up to one target card of the other type from your graveyard. If a spell cast from your graveyard this way would be put into your graveyard, exile it instead.\nChoose a Background (You can have a Background as a second commander.)",
        "Gale, Waterdeep Prodigy",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Wizard"],
    );
    let json = serde_json::to_string(&parsed.triggers).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let [trigger] = parsed.triggers.as_slice() else {
        panic!("one trigger: {json}");
    };
    let execute = trigger.execute.as_ref().expect("execute");
    let Effect::CastFromZone {
        target: TargetFilter::Typed(typed),
        driver,
        ..
    } = &*execute.effect
    else {
        panic!("a cast from the graveyard: {json}");
    };
    // CR 608.2g: the chosen card is cast as the trigger resolves.
    assert_eq!(
        *driver,
        crate::types::ability::CastFromZoneDriver::DuringResolution,
        "{json}"
    );
    assert_eq!(
        typed.type_filters,
        vec![TypeFilter::AnyOf(vec![
            TypeFilter::Instant,
            TypeFilter::Sorcery
        ])],
        "{json}"
    );
    assert!(
        typed.properties.contains(&FilterProp::SharesQuality {
            quality: SharedQuality::CardType,
            reference: Some(Box::new(TargetFilter::TriggeringSource)),
            relation: SharedQualityRelation::DoesNotShare,
        }),
        "{json}"
    );
    assert!(
        typed.properties.contains(&FilterProp::InZone {
            zone: crate::types::zones::Zone::Graveyard
        }),
        "{json}"
    );
    assert!(
        json.contains("\"multi_target\""),
        "up to one target: {json}"
    );
    let rider = execute
        .sub_ability
        .as_ref()
        .unwrap_or_else(|| panic!("the exile rider: {json}"));
    assert!(
        matches!(
            &*rider.effect,
            Effect::ChangeZone {
                destination: crate::types::zones::Zone::Exile,
                target: TargetFilter::ParentTarget,
                ..
            }
        ),
        "{json}"
    );
}

/// CR 614.15 + CR 608.2c + CR 608.2d: Back for Seconds' bargained rider moves
/// ONE of the returned cards (mana value 4 or less, the player's pick) to the
/// battlefield instead of the hand; the other cards keep their delivery.
#[test]
fn back_for_seconds_bargained_rider_picks_one_returned_card() {
    use crate::types::ability::{
        AbilityCondition, ChooseFromZoneConstraint, FilterProp, ZoneChoiceCandidateSource,
    };
    use crate::types::zones::Zone;
    let parsed = parse(
        "Bargain (You may sacrifice an artifact, enchantment, or token as you cast this spell.)\nReturn up to two target creature cards from your graveyard to your hand. If this spell was bargained, you may put one of those cards with mana value 4 or less onto the battlefield instead of putting it into your hand.",
        "Back for Seconds",
        &[crate::types::keywords::Keyword::Bargain],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let [spell] = parsed.abilities.as_slice() else {
        panic!("one ability: {json}");
    };
    assert!(matches!(
        &*spell.effect,
        Effect::ChangeZone {
            destination: Zone::Hand,
            ..
        }
    ));
    let instead = spell.sub_ability.as_ref().expect("the bargained rider");
    assert_eq!(
        instead.condition,
        Some(AbilityCondition::AdditionalCostPaidInstead),
        "{json}"
    );
    assert!(
        !instead.optional,
        "declining the pick still returns the cards"
    );
    let Effect::ChooseFromZone {
        count: 1,
        zone: Zone::Graveyard,
        candidate_source: ZoneChoiceCandidateSource::ParentTargets,
        up_to: true,
        constraint: Some(ChooseFromZoneConstraint::MatchEachFilter { filters }),
        ..
    } = &*instead.effect
    else {
        panic!("a pick among the targets: {json}");
    };
    let [TargetFilter::Typed(description)] = filters.as_slice() else {
        panic!("one description: {json}");
    };
    assert!(
        description
            .properties
            .iter()
            .any(|prop| matches!(prop, FilterProp::Cmc { .. })),
        "{json}"
    );
    let to_battlefield = instead.sub_ability.as_ref().expect("the pick's move");
    let rest = to_battlefield
        .sub_ability
        .as_ref()
        .expect("the rest's move");
    for (node, zone) in [(to_battlefield, Zone::Battlefield), (rest, Zone::Hand)] {
        assert!(
            matches!(
                &*node.effect,
                Effect::ChangeZone {
                    origin: Some(Zone::Graveyard),
                    destination,
                    target: TargetFilter::ParentTarget,
                    ..
                } if *destination == zone
            ),
            "{json}"
        );
    }
}

/// CR 603.10a + CR 614.1c + CR 107.1a: Ochre Jelly's split gate compares the
/// look-back count of +1/+1 counters, and the delayed copy enters with half of
/// that same count, rounded down.
#[test]
fn ochre_jelly_split_reads_the_counters_it_had() {
    use crate::types::ability::{
        Comparator, DelayedTriggerCondition, ObjectScope, QuantityRef, RoundingMode,
        TriggerCondition,
    };
    use crate::types::counter::CounterType;
    let text = "Trample\nThis creature enters with X +1/+1 counters on it.\nSplit — When this creature dies, if it had two or more +1/+1 counters on it, create a token that's a copy of it at the beginning of the next end step. The token enters with half that many +1/+1 counters on it, rounded down.";
    let parsed = parse(
        text,
        "Ochre Jelly",
        &[crate::types::keywords::Keyword::Trample],
        &["Creature"],
        &["Ooze"],
    );
    let counters = QuantityRef::CountersOn {
        scope: ObjectScope::EventSource,
        counter_type: Some(CounterType::Plus1Plus1),
    };
    assert_eq!(parsed.triggers.len(), 1);
    let trigger = &parsed.triggers[0];
    assert_eq!(
        trigger.condition,
        Some(TriggerCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: counters.clone()
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 2 },
        })
    );
    let execute = trigger.execute.as_deref().expect("body");
    let Effect::CreateDelayedTrigger {
        condition, effect, ..
    } = &*execute.effect
    else {
        panic!("a delayed copy, got {:?}", execute.effect);
    };
    assert!(matches!(
        condition,
        DelayedTriggerCondition::AtNextPhase { .. }
    ));
    let Effect::CopyTokenOf {
        target,
        enter_with_counters,
        ..
    } = &*effect.effect
    else {
        panic!(
            "the delayed payload copies the jelly, got {:?}",
            effect.effect
        );
    };
    assert_eq!(*target, TargetFilter::ParentTarget);
    assert_eq!(
        *enter_with_counters,
        vec![(
            CounterType::Plus1Plus1,
            QuantityExpr::DivideRounded {
                inner: Box::new(QuantityExpr::Ref { qty: counters }),
                divisor: 2,
                rounding: RoundingMode::Down,
            },
        )]
    );
}

/// CR 603.10a + CR 122.1: the past-tense counter gate takes a threshold over
/// any counter kind; "one or more" stays the plain look-back gate.
#[test]
fn had_counters_gate_reads_an_n_or_more_threshold() {
    use crate::types::ability::{Comparator, ObjectScope, QuantityRef, TriggerCondition};
    let gate = |text: &str| {
        parse(text, "Probe", &[], &["Creature"], &[]).triggers[0]
            .condition
            .clone()
    };
    assert_eq!(
        gate("When this creature dies, if it had three or more counters on it, draw a card."),
        Some(TriggerCondition::QuantityComparison {
            lhs: QuantityExpr::Ref {
                qty: QuantityRef::CountersOn {
                    scope: ObjectScope::EventSource,
                    counter_type: None,
                },
            },
            comparator: Comparator::GE,
            rhs: QuantityExpr::Fixed { value: 3 },
        })
    );
    assert_eq!(
        gate("When this creature dies, if it had one or more counters on it, draw a card."),
        Some(TriggerCondition::HadCounters { counter_type: None })
    );
}

/// CR 111.3 + CR 202.1 + CR 702.16g: a named token defined by its reminder
/// keeps the reminder's mana cost and reads "protection from black and from
/// red" as two protection abilities.
#[test]
fn nivea_reminder_token_keeps_its_mana_cost() {
    use crate::types::ability::PtValue;
    use crate::types::card_type::Supertype;
    use crate::types::keywords::{Keyword, ProtectionTarget};
    use crate::types::mana::{ManaColor, ManaCost, ManaCostShard};
    let parsed = parse(
        "Whenever a creature you control becomes blocked, you may untap it and remove it from \
         combat.\n{5}{W}{W}{W}, Sacrifice Nivea: Create an Akroma, Angel of Wrath token. (She's \
         a {5}{W}{W}{W} legendary 6/6 Angel creature with flying, first strike, vigilance, \
         trample, haste, and protection from black and from red.)",
        "Nivea, Beloved Battlemage",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
    );
    let Effect::Token {
        name,
        mana_cost,
        power,
        toughness,
        types,
        supertypes,
        keywords,
        ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("expected a token: {:?}", parsed.abilities[0].effect);
    };
    assert_eq!(name, "Akroma, Angel of Wrath");
    assert_eq!(
        mana_cost,
        &Some(ManaCost::Cost {
            shards: vec![ManaCostShard::White; 3],
            generic: 5,
        })
    );
    assert_eq!((power, toughness), (&PtValue::Fixed(6), &PtValue::Fixed(6)));
    assert_eq!(types, &["Creature".to_string(), "Angel".to_string()]);
    assert_eq!(supertypes, &[Supertype::Legendary]);
    assert_eq!(
        keywords,
        &[
            Keyword::Flying,
            Keyword::FirstStrike,
            Keyword::Vigilance,
            Keyword::Trample,
            Keyword::Haste,
            Keyword::Protection(ProtectionTarget::Color(ManaColor::Black)),
            Keyword::Protection(ProtectionTarget::Color(ManaColor::Red)),
        ]
    );
}

/// A `{0}` reminder keeps the colorless form with no mana cost.
#[test]
fn reminder_token_zero_cost_keeps_the_colorless_form() {
    let lotus = parse(
        "Create a Black Lotus token. (It's a {0} artifact with \"{T}, Sacrifice this token: \
         Add three mana of any one color.\")",
        "Probe",
        &[],
        &["Sorcery"],
        &[],
    );
    let Effect::Token {
        name, mana_cost, ..
    } = &*lotus.abilities[0].effect
    else {
        panic!("expected a token: {:?}", lotus.abilities[0].effect);
    };
    assert_eq!((name.as_str(), mana_cost), ("Black Lotus", &None));
}

/// CR 603.1: a trigger-shaped line is never a static ability, so a token's
/// quoted "Whenever this token blocks, it gets +2/+2 until end of turn." keeps
/// its trigger condition (Greensleeves' Giant Badger) instead of becoming a
/// permanent +2/+2.
#[test]
fn quoted_token_trigger_is_not_read_as_a_static_pump() {
    use crate::parser::oracle_static::parse_static_line_multi;
    use crate::types::ability::ContinuousModification;
    use crate::types::triggers::TriggerMode;
    assert!(
        parse_static_line_multi("Whenever ~ blocks, it gets +2/+2 until end of turn.").is_empty()
    );
    let parsed = parse(
        "[+2]: Create a Giant Badger token. (It's a {1}{G}{G} 2/2 Badger creature with \
         \"Whenever this token blocks, it gets +2/+2 until end of turn.\")",
        "Greensleeves",
        &[],
        &["Planeswalker"],
        &[],
    );
    let Effect::Token {
        static_abilities, ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("expected a token: {:?}", parsed.abilities[0].effect);
    };
    let [grant] = static_abilities.as_slice() else {
        panic!("expected one grant: {static_abilities:?}");
    };
    let [ContinuousModification::GrantTrigger { trigger }] = grant.modifications.as_slice() else {
        panic!("expected a granted trigger: {grant:?}");
    };
    assert_eq!(trigger.mode, TriggerMode::Blocks);
}

/// CR 111.3 + CR 202.1 + CR 603.1: Thomil's Lord of the Pit token keeps the
/// reminder's {4}{B}{B}{B} cost and its quoted upkeep trigger.
#[test]
fn thomil_lord_of_the_pit_token_keeps_cost_and_upkeep_trigger() {
    use crate::types::ability::ContinuousModification;
    use crate::types::mana::{ManaCost, ManaCostShard};
    use crate::types::triggers::TriggerMode;
    let parsed = parse(
        "[−5]: Create a Lord of the Pit token. (It's a {4}{B}{B}{B} 7/7 Demon creature with \
         flying, trample, and \"At the beginning of your upkeep, sacrifice another creature. If \
         you can't, this token deals 7 damage to you.\")",
        "Thomil, the Destroyer",
        &[],
        &["Planeswalker"],
        &[],
    );
    let Effect::Token {
        name,
        mana_cost,
        static_abilities,
        ..
    } = &*parsed.abilities[0].effect
    else {
        panic!("expected a token: {:?}", parsed.abilities[0].effect);
    };
    assert_eq!(name, "Lord of the Pit");
    assert_eq!(
        mana_cost,
        &Some(ManaCost::Cost {
            shards: vec![ManaCostShard::Black; 3],
            generic: 4,
        })
    );
    let [grant] = static_abilities.as_slice() else {
        panic!("expected one grant: {static_abilities:?}");
    };
    let [ContinuousModification::GrantTrigger { trigger }] = grant.modifications.as_slice() else {
        panic!("expected a granted trigger: {grant:?}");
    };
    assert_eq!(trigger.mode, TriggerMode::Phase);
}

/// CR 201.2a + CR 608.2k: in a spell-cast trigger, "target card with the same
/// name as that spell" keeps the name relation to the triggering spell.
#[test]
fn harness_the_storm_target_keeps_the_same_name_relation() {
    use crate::types::ability::{FilterProp, SharedQuality, SharedQualityRelation, TargetFilter};
    let parsed = parse(
        "Whenever you cast an instant or sorcery spell from your hand, you may cast target card \
         with the same name as that spell from your graveyard. (You still pay its costs.)",
        "Harness the Storm",
        &[],
        &["Enchantment"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let Effect::CastFromZone { target, .. } = &*execute.effect else {
        panic!("expected CastFromZone: {:?}", execute.effect);
    };
    let TargetFilter::Typed(typed) = target else {
        panic!("expected a typed target: {target:?}");
    };
    assert!(
        typed.properties.contains(&FilterProp::SharesQuality {
            quality: SharedQuality::Name,
            reference: Some(Box::new(TargetFilter::TriggeringSource)),
            relation: SharedQualityRelation::Shares,
        }),
        "{typed:?}"
    );
}

/// CR 201.2a + CR 608.2k: Bloodbond March's mass return keeps the name
/// relation to the creature spell that was cast.
#[test]
fn bloodbond_march_returns_only_cards_named_like_that_spell() {
    use crate::types::ability::{FilterProp, SharedQuality, SharedQualityRelation, TargetFilter};
    let parsed = parse(
        "Whenever a player casts a creature spell, each player returns all cards with the same \
         name as that spell from their graveyard to the battlefield.",
        "Bloodbond March",
        &[],
        &["Enchantment"],
        &[],
    );
    let execute = parsed.triggers[0].execute.as_deref().expect("execute");
    let Effect::ChangeZoneAll { target, .. } = &*execute.effect else {
        panic!("expected ChangeZoneAll: {:?}", execute.effect);
    };
    let TargetFilter::Typed(typed) = target else {
        panic!("expected a typed target: {target:?}");
    };
    assert!(
        typed.properties.contains(&FilterProp::SharesQuality {
            quality: SharedQuality::Name,
            reference: Some(Box::new(TargetFilter::TriggeringSource)),
            relation: SharedQualityRelation::Shares,
        }),
        "{typed:?}"
    );
}

/// CR 120.2a + CR 603.4: Marchesa's upkeep trigger keeps its intervening-if
/// on the controller's combat-damage window.
#[test]
fn marchesa_upkeep_condition_reads_the_combat_damage_window() {
    use crate::types::ability::{
        Comparator, PlayerScope, QuantityExpr, QuantityRef, TriggerCondition,
    };
    let parsed = parse(
        "At the beginning of your upkeep, if you haven't been dealt combat damage since your \
         last turn, you draw a card and you lose 1 life.",
        "Marchesa, Resolute Monarch",
        &[],
        &["Creature"],
        &["Human", "Noble"],
    );
    let trigger = &parsed.triggers[0];
    let expected = QuantityExpr::Ref {
        qty: QuantityRef::CombatDamageTakenSinceLastTurn {
            player: PlayerScope::Controller,
        },
    };
    match trigger.condition.as_ref() {
        Some(TriggerCondition::QuantityComparison {
            lhs,
            comparator,
            rhs,
        }) => {
            assert_eq!(lhs, &expected);
            assert_eq!(*comparator, Comparator::EQ);
            assert_eq!(rhs, &QuantityExpr::Fixed { value: 0 });
        }
        other => panic!("expected the combat-damage window: {other:?}"),
    }
    let execute = trigger.execute.as_deref().expect("execute");
    assert!(
        !matches!(&*execute.effect, Effect::Unimplemented { .. }),
        "{:?}",
        execute.effect
    );
}

/// CR 702.72c + CR 607.2a: "When a Faerie is championed with this creature"
/// watches a Faerie leave the battlefield into the source's exile pile.
#[test]
fn mistbind_clique_championed_trigger_watches_the_champion_exile() {
    use crate::types::ability::{FilterProp, TargetFilter};
    use crate::types::keywords::Keyword;
    use crate::types::triggers::TriggerMode;
    use crate::types::zones::Zone;
    let parsed = parse(
        "Flash\nFlying\nChampion a Faerie (When this enters, sacrifice it unless you exile \
         another Faerie you control. When this leaves the battlefield, that card returns to \
         the battlefield.)\nWhen a Faerie is championed with this creature, tap all lands \
         target player controls.",
        "Mistbind Clique",
        &[
            Keyword::Flash,
            Keyword::Flying,
            Keyword::Champion("Faerie".to_string()),
        ],
        &["Creature"],
        &["Faerie", "Wizard"],
    );
    let trigger = parsed
        .triggers
        .iter()
        .find(|t| t.destination == Some(Zone::Exile))
        .unwrap_or_else(|| panic!("{:?}", parsed.triggers));
    assert_eq!(trigger.mode, TriggerMode::ChangesZone);
    assert_eq!(trigger.origin, Some(Zone::Battlefield));
    match trigger.valid_card.as_ref() {
        Some(TargetFilter::Typed(typed)) => {
            assert!(
                typed.properties.contains(&FilterProp::ExiledWithSource),
                "{typed:?}"
            );
        }
        other => panic!("expected a typed Faerie: {other:?}"),
    }
}

/// CR 601.2f via CR 602.2b + CR 611.3a: Tezzeret, Betrayer of Flesh — the
/// turn's first activated ability of an artifact, mana abilities included,
/// costs {2} less: a once-per-turn discount scoped to artifacts, with no
/// target gate and no turn condition.
#[test]
fn tezzeret_betrayer_of_flesh_discounts_the_first_artifact_ability() {
    use crate::types::statics::{CastFrequency, StaticMode};
    let parsed = parse(
        "The first activated ability of an artifact you activate each turn costs {2} less to activate.\n+1: Draw two cards. Then discard two cards unless you discard an artifact card.\n\u{2212}2: Target artifact becomes an artifact creature. If it isn't a Vehicle, it has base power and toughness 4/4.\n\u{2212}6: You get an emblem with \"Whenever an artifact you control becomes tapped, draw a card.\"",
        "Tezzeret, Betrayer of Flesh",
        &[],
        &["Planeswalker"],
        &["Tezzeret"],
    );
    let discount = parsed
        .statics
        .iter()
        .find(|def| matches!(def.mode, StaticMode::ReduceAbilityCost { .. }))
        .unwrap_or_else(|| panic!("{:#?}", parsed.statics));
    let StaticMode::ReduceAbilityCost {
        amount,
        frequency,
        targets,
        keyword,
        ..
    } = &discount.mode
    else {
        unreachable!()
    };
    assert_eq!(*amount, 2);
    assert_eq!(keyword, "activated");
    assert_eq!(*frequency, Some(CastFrequency::OncePerTurn));
    assert!(targets.is_none(), "{:?}", discount.mode);
    assert!(discount.condition.is_none(), "{discount:?}");
    match discount.affected.as_ref() {
        Some(TargetFilter::Typed(typed)) => {
            assert!(format!("{typed:?}").contains("Artifact"), "{typed:?}");
        }
        other => panic!("expected an artifact scope: {other:?}"),
    }
    assert_eq!(parsed.abilities.len(), 3, "{:#?}", parsed.abilities);
    assert!(
        parsed
            .abilities
            .iter()
            .all(|a| !matches!(*a.effect, Effect::Unimplemented { .. })),
        "{:#?}",
        parsed.abilities
    );
}

/// CR 607.2e + CR 122.6: the note is game-inert and its linked reader, "with the
/// noted number and kind of counters on it", puts `EnterWithNotedCounters` in
/// front of the delayed return, which keeps its "tapped" rider and the Aura
/// return beneath it.
#[test]
fn tawnos_coffin_returns_the_exiled_creature_with_the_noted_counters() {
    let parsed = parse(
        "You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.",
        "Tawnos's Coffin",
        &[],
        &["Artifact"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).expect("serializes");
    assert!(!json.contains("Unimplemented"), "{json}");
    let mut node = parsed.abilities.first();
    let mut delayed = None;
    while let Some(def) = node {
        if let Effect::CreateDelayedTrigger { effect, .. } = def.effect.as_ref() {
            delayed = Some(effect.as_ref());
        }
        node = def.sub_ability.as_deref();
    }
    let payload = delayed.unwrap_or_else(|| panic!("{json}"));
    assert!(
        matches!(
            payload.effect.as_ref(),
            Effect::EnterWithNotedCounters {
                target: TargetFilter::ParentTarget,
                noted: None,
            }
        ),
        "{payload:#?}"
    );
    let moved = payload
        .sub_ability
        .as_deref()
        .unwrap_or_else(|| panic!("{payload:#?}"));
    let Effect::ChangeZone {
        destination,
        target,
        enter_tapped,
        ..
    } = moved.effect.as_ref()
    else {
        panic!("{moved:#?}")
    };
    assert_eq!(*destination, crate::types::zones::Zone::Battlefield);
    assert_eq!(*target, TargetFilter::ParentTarget);
    assert!(enter_tapped.is_tapped(), "{moved:#?}");
    // CR 608.2c + CR 400.7j: "the other exiled cards" reads like Flickerform's
    // "the other cards exiled this way": the Exiled-caused members still there.
    let others = moved
        .sub_ability
        .as_deref()
        .unwrap_or_else(|| panic!("the Aura return follows: {moved:#?}"));
    assert!(
        matches!(
            others.effect.as_ref(),
            Effect::ChangeZone {
                origin: Some(crate::types::zones::Zone::Exile),
                target: TargetFilter::TrackedSetFiltered {
                    caused_by: Some(crate::types::ability::ThisWayCause::Exiled),
                    ..
                },
                ..
            }
        ),
        "{others:#?}"
    );
}

/// Control: a return without the rider keeps its plain shape.
#[test]
fn a_return_without_the_noted_counters_rider_is_not_wrapped() {
    let parsed = parse(
        "Return target creature card from your graveyard to the battlefield tapped.",
        "Test Returner",
        &[],
        &["Sorcery"],
        &[],
    );
    let json = serde_json::to_string(&parsed.abilities).expect("serializes");
    assert!(json.contains("ChangeZone"), "{json}");
    assert!(!json.contains("EnterWithNotedCounters"), "{json}");
}

/// CR 601.2b + CR 115.10a: Spoils of War — "X is the number of artifact and/or creature
/// cards in an opponent's graveyard as you cast this spell." defines the X the next
/// sentence reads, counted in the graveyard of the opponent named on announcement.
#[test]
fn leading_x_definition_counts_the_announced_opponents_graveyard() {
    use crate::types::ability::{CountScope, ZoneRef};
    let parsed = parse(
        "X is the number of artifact and/or creature cards in an opponent's graveyard as you cast this spell.\nDistribute X +1/+1 counters among any number of target creatures.",
        "Spoils of War",
        &[],
        &["Sorcery"],
        &[],
    );
    assert_eq!(parsed.abilities.len(), 1, "{parsed:#?}");
    let spell = &parsed.abilities[0];
    assert!(
        matches!(&*spell.effect, Effect::PutCounter { .. }),
        "{spell:#?}"
    );
    assert!(spell.sub_ability.is_none(), "{spell:#?}");
    assert!(spell.distribute.is_some(), "{spell:#?}");
    let Some(QuantityExpr::Ref {
        qty:
            QuantityRef::ZoneCardCount {
                zone,
                card_types,
                scope,
                ..
            },
    }) = &spell.announced_x
    else {
        panic!("announce-time X: {:?}", spell.announced_x);
    };
    assert_eq!(*zone, ZoneRef::Graveyard);
    assert_eq!(*scope, CountScope::AnnouncedOpponent);
    assert_eq!(card_types.len(), 2, "{card_types:?}");
}

/// CR 601.2b: without "as you cast this spell" the count is not fixed on announcement, so
/// the opening sentence keeps its honest gap rather than becoming the spell's X.
#[test]
fn leading_x_definition_needs_the_announcement_lock() {
    let parsed = parse(
        "X is the number of cards in an opponent's graveyard.\nYou draw X cards.",
        "Quiet Tally",
        &[],
        &["Sorcery"],
        &[],
    );
    let spell = &parsed.abilities[0];
    assert!(
        spell.effect.unimplemented_description().is_some(),
        "{spell:#?}"
    );
    assert!(spell.announced_x.is_none(), "{spell:#?}");
}

/// CR 601.2b + CR 602.2b: Bargaining Table — "X is the number of cards in an opponent's
/// hand" prices the activation from the opponent named on announcement.
#[test]
fn defined_activation_x_reads_the_announced_opponents_hand() {
    use crate::types::ability::AbilityCost;
    let parsed = parse(
        "{X}, {T}: Draw a card. X is the number of cards in an opponent's hand.",
        "Bargaining Table",
        &[],
        &["Artifact"],
        &[],
    );
    let ability = &parsed.abilities[0];
    let mut reads = false;
    let Some(AbilityCost::Composite { costs }) = &ability.cost else {
        panic!("cost: {:?}", ability.cost);
    };
    for cost in costs {
        if let AbilityCost::ManaDynamic { quantity, .. } = cost {
            reads |= quantity.reads_announced_opponent();
        }
    }
    assert!(reads, "{ability:#?}");
    assert!(ability.sub_ability.is_none(), "{ability:#?}");
}
