//! MagicFinder coverage routine, 01/01/2027 11 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
//!
//! - "<subject> perpetually gets +N/+M and gains <keywords>": the self subject
//!   ("Wyll perpetually gets +3/+3 and gains trample") now reads the keyword
//!   rider, and the rider accepts a list that ends on a parameterized keyword
//!   ("reach, trample, and ward {2}", Wilson, Majestic Bear).

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

    runner.cast(bounce).free_cast().target_objects(&[wyll]).resolve();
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

    runner.activate(source, 0).target_objects(&[target]).resolve();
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

    runner.cast(bounce).free_cast().target_objects(&[target]).resolve();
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

#[test]
fn coverage_of_the_round() {
    assert_eq!(
        gaps("Wyll of the Fey Pact", &[], &["Creature", "Human", "Warlock"], WYLL_OF_THE_FEY_PACT),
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

#[test]
#[ignore]
fn zz_probe_gaps() {
    let Ok(path) = std::env::var("PROBE_JSON") else { return };
    let text = std::fs::read_to_string(path).unwrap();
    for line in text.lines() {
        let mut parts = line.split('\t');
        let (name, kw, ty, oracle) = (
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap(),
            parts.next().unwrap().replace("\\n", "\n"),
        );
        let kw: Vec<&str> = kw.split('|').filter(|s| !s.is_empty()).collect();
        let ty: Vec<&str> = ty.split('|').filter(|s| !s.is_empty()).collect();
        println!("PROBE\t{name}\t{:?}", gaps(name, &kw, &ty, &oracle));
    }
}
