//! MagicFinder coverage routine, 01/01/2027 11 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
//!
//! - "<subject> perpetually gets +N/+M and gains <keywords>": the self subject
//!   ("Wyll perpetually gets +3/+3 and gains trample") now reads the keyword
//!   rider, and the rider accepts a list that ends on a parameterized keyword
//!   ("reach, trample, and ward {2}", Wilson, Majestic Bear).
//! - "It perpetually gains prismatic": Alchemy's word for "You may spend mana
//!   as though it were mana of any color to cast this spell." The grant
//!   installs that concession on the card, and the cast reads the spell's own
//!   concession from hand and the stack (CR 113.6e).

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const WYLL_OF_THE_FEY_PACT: &str = "When this creature specializes, you may sacrifice another creature or an artifact. If you do, Wyll perpetually gets +3/+3 and gains trample.";
const WILSON_MAJESTIC_BEAR: &str = "Reach, Trample, Ward {2}\n{1}{G}{G}, Exile this card from your graveyard: Target creature you control perpetually gets +1/+1 and gains reach, trample, and ward {2}. Activate only as a sorcery.";

const BOUNCE: &str = "Return target creature to its owner's hand.";

fn has_ward(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Ward(_)))
}

/// Wyll's specialize payoff, on a stand-in that activates the same clause:
/// "Wyll perpetually gets +3/+3 and gains trample." The bonus and the keyword
/// survive Wyll going back to hand (perpetual, not until end of turn).
#[test]
fn wyll_perpetually_gets_three_and_gains_trample() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let wyll = s
        .add_creature_from_oracle(
            P0,
            "Wyll of the Fey Pact",
            2,
            2,
            "{0}: Wyll perpetually gets +3/+3 and gains trample.",
        )
        .id();
    let other = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let bounce = s
        .add_spell_to_hand_from_oracle(P0, "Bounce", true, BOUNCE)
        .id();
    let mut runner = s.build();

    runner.activate(wyll, 0).resolve();
    let obj = &runner.state().objects[&wyll];
    assert_eq!((obj.power, obj.toughness), (Some(5), Some(5)));
    assert!(obj.has_keyword(&Keyword::Trample));
    // Control: the other creature is untouched.
    let bear = &runner.state().objects[&other];
    assert_eq!((bear.power, bear.toughness), (Some(2), Some(2)));
    assert!(!bear.has_keyword(&Keyword::Trample));

    runner
        .cast(bounce)
        .free_cast()
        .target_objects(&[wyll])
        .resolve();
    let obj = &runner.state().objects[&wyll];
    assert_eq!(obj.zone, Zone::Hand);
    assert_eq!((obj.base_power, obj.base_toughness), (Some(5), Some(5)));
    assert!(obj.base_keywords.contains(&Keyword::Trample));
}

/// Wilson's graveyard ability, on a stand-in with the same effect: the target
/// gets +1/+1 and reach, trample and ward {2}, and keeps them in hand.
#[test]
fn wilson_grants_reach_trample_and_ward_perpetually() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let source = s
        .add_creature_from_oracle(
            P0,
            "Wilson Stand-in",
            1,
            1,
            "{0}: Target creature you control perpetually gets +1/+1 and gains reach, trample, and ward {2}.",
        )
        .id();
    let target = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let other = s.add_creature(P0, "Runeclaw Bear", 2, 2).id();
    let bounce = s
        .add_spell_to_hand_from_oracle(P0, "Bounce", true, BOUNCE)
        .id();
    let mut runner = s.build();

    runner
        .activate(source, 0)
        .target_objects(&[target])
        .resolve();
    let obj = &runner.state().objects[&target];
    assert_eq!((obj.power, obj.toughness), (Some(3), Some(3)));
    assert!(obj.has_keyword(&Keyword::Reach));
    assert!(obj.has_keyword(&Keyword::Trample));
    assert!(has_ward(&runner, target), "ward {{2}} joins the rider");
    // Control: the creature that was not targeted gets nothing.
    let bear = &runner.state().objects[&other];
    assert_eq!((bear.power, bear.toughness), (Some(2), Some(2)));
    assert!(!bear.has_keyword(&Keyword::Reach));
    assert!(!has_ward(&runner, other));

    runner
        .cast(bounce)
        .free_cast()
        .target_objects(&[target])
        .resolve();
    let obj = &runner.state().objects[&target];
    assert_eq!(obj.zone, Zone::Hand);
    assert_eq!((obj.base_power, obj.base_toughness), (Some(3), Some(3)));
    assert!(obj
        .base_keywords
        .iter()
        .any(|k| matches!(k, Keyword::Ward(_))));
}

/// An unknown word in the rider keeps the whole clause a gap rather than
/// dropping it ("haste and prismatic").
#[test]
fn rider_with_an_unknown_keyword_stays_a_gap() {
    assert_ne!(
        gaps(
            "Rider Probe",
            &[],
            &["Creature"],
            "{0}: Target creature you control perpetually gets +1/+0 and gains haste and prismatic."
        ),
        Vec::<String>::new()
    );
}

const BIND_TO_SECRECY: &str = "Choose one —\n• Counter target noncreature spell.\n• Conjure a duplicate of target creature card in an opponent's graveyard into your hand. It perpetually gains prismatic.\nIf there are five or more mana values among cards in your graveyard, draft a card from Bind to Secrecy's spellbook.";
const GRAVE_CHOICE: &str = "Target opponent sacrifices a nontoken creature of their choice. If that creature had mana value 2 or less, conjure a duplicate of it into your hand. That duplicate perpetually gains prismatic.";
const FUTURIST_SPELLTHIEF: &str = "Flash\nWhen this creature enters, conjure a duplicate of target spell into your hand. That card perpetually gains prismatic.";

fn blue_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 0,
    }
}

fn green_mana(runner: &mut GameRunner) {
    runner
        .state_mut()
        .add_mana_to_pool(
            P0,
            ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]),
        )
        .expect("mana is added");
}

/// "It perpetually gains prismatic" on a stand-in with a free activation (the
/// scenario's cards carry no printed face to conjure a duplicate of): the blue
/// {U} creature returned to hand is cast with green mana, while the same blue
/// card without prismatic cannot be.
#[test]
fn prismatic_duplicate_is_cast_with_mana_of_any_color() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let agent = s
        .add_creature_from_oracle(
            P0,
            "Agent Stand-in",
            1,
            1,
            "{0}: Return target creature card from your graveyard to your hand. It perpetually gains prismatic.",
        )
        .id();
    let dead = s
        .add_creature_to_graveyard(P0, "Blue Drake", 2, 2)
        .with_mana_cost(blue_cost())
        .id();
    let plain = s
        .add_creature_to_hand(P0, "Plain Drake", 2, 2)
        .with_mana_cost(blue_cost())
        .id();
    let mut runner = s.build();
    runner.activate(agent, 0).target_objects(&[dead]).resolve();
    let duplicate = dead;
    assert_eq!(runner.state().objects[&duplicate].zone, Zone::Hand);

    // Control: the card without prismatic cannot be paid with green.
    green_mana(&mut runner);
    assert!(
        runner.cast(plain).try_resolve().is_err(),
        "a {{U}} card without prismatic needs blue mana"
    );
    assert_eq!(runner.state().objects[&plain].zone, Zone::Hand);

    runner
        .cast(duplicate)
        .try_resolve()
        .expect("prismatic pays {U} with green");
    assert_eq!(runner.state().objects[&duplicate].zone, Zone::Battlefield);
}

#[test]
fn coverage_of_the_round() {
    assert_eq!(
        gaps("Bind to Secrecy", &[], &["Instant"], BIND_TO_SECRECY),
        Vec::<String>::new(),
        "Bind to Secrecy"
    );
    // "That duplicate / that card" would bind the ORIGINAL object, not the
    // conjured duplicate: those stay gaps.
    for (name, keywords, types, oracle) in [
        ("Grave Choice", &[][..], &["Instant"][..], GRAVE_CHOICE),
        (
            "Futurist Spellthief",
            &["Flash"][..],
            &["Creature", "Moonfolk", "Wizard"][..],
            FUTURIST_SPELLTHIEF,
        ),
    ] {
        assert_ne!(
            gaps(name, keywords, types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
    assert_eq!(
        gaps(
            "Wyll of the Fey Pact",
            &[],
            &["Creature", "Human", "Warlock"],
            WYLL_OF_THE_FEY_PACT
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Wilson, Majestic Bear",
            &["Reach", "Trample", "Ward"],
            &["Creature", "Bear", "Warrior"],
            WILSON_MAJESTIC_BEAR
        ),
        Vec::<String>::new()
    );
}

/// A card face built the way the card database builds it.
fn face_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    }
}

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    engine::game::coverage::card_face_gaps(&face_with_keywords(name, keywords, types, oracle))
}
