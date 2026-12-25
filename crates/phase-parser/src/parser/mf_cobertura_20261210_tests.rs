//! Cartas que o motor marcava como "não joga por inteiro" (varredura dos decks
//! do MagicFinder, 10/12/2026). Texto impresso conferido no card-data do motor.

use super::test_helpers::parse;
use crate::types::ability::TurnWindow;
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
                target: TargetFilter::ParentTarget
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
                target: TargetFilter::ParentTarget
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
