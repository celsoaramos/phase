//! ENSAIO, NÃO INTEGRADO (fora do branches.json): os testes de jogo falham
//! porque o motor não anuncia alvo para "conjure a duplicate of target …"
//! (`Effect::target_filter` devolve `None` para `Conjure`), e a cópia nunca é
//! conjurada. A leitura de "the duplicate perpetually …" passa no parser.
//!
//! MagicFinder coverage routine, 02/01/2027 11 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
//!
//! - "The duplicate perpetually gets +N/+M and gains <list>" / "The duplicate
//!   perpetually gains <list>" right after a conjure, where the list mixes
//!   keywords, "prismatic" and a quoted ability (the Viconia cycle). "The
//!   duplicate" is the card the conjure just made (`LastCreated`), never the
//!   card it was made from.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const VICONIA_STRENGTH: &str = "When this creature specializes, conjure a duplicate of target creature card exiled with this creature into your hand. The duplicate perpetually gets +2/+2 and gains prismatic.\n{1}: Exile target card from a graveyard.";
const VICONIA_VIOLENCE: &str = "When this creature specializes, conjure a duplicate of target creature card exiled with this creature into your hand. The duplicate perpetually gets +1/+0 and gains haste and prismatic.\n{1}: Exile target card from a graveyard.";
const VICONIA_BLOOD: &str = "When this creature specializes, conjure a duplicate of target creature card exiled with this creature into your hand. The duplicate perpetually gains prismatic and \"When this creature enters, each opponent loses 2 life and you gain 2 life.\"\n{1}: Exile target card from a graveyard.";
const VICONIA_REBIRTH: &str = "When this creature specializes, conjure a duplicate of target creature card exiled with this creature into your hand. The duplicate perpetually gains prismatic. If it has mana value 3 or less, you may put it onto the battlefield.\n{1}: Exile target card from a graveyard.";
const ACE_FLOCKBRINGER: &str = "Flying\nWhenever you cast a creature spell without flying, conjure a duplicate of it into your hand. The duplicate perpetually gains flying. This ability triggers only once each turn.";

/// The stand-in exiles with its first ability and conjures with its second:
/// the specialize trigger of the real card runs the same conjure clause, so
/// the second ability carries that clause word for word.
fn stand_in(payoff: &str) -> String {
    format!(
        "{{0}}: Exile target card from a graveyard.\n{{0}}: Conjure a duplicate of target creature card exiled with this creature into your hand. {payoff}"
    )
}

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

/// Exiles the opponent's dead {U} 2/2 with the stand-in, then conjures its
/// duplicate. Returns the runner, the exiled original and the duplicate.
fn conjure_duplicate(payoff: &str) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let viconia = s
        .add_creature_from_oracle(P0, "Viconia Stand-in", 2, 2, &stand_in(payoff))
        .id();
    let dead = s
        .add_creature_to_graveyard(P1, "Blue Drake", 2, 2)
        .with_mana_cost(blue_cost())
        .id();
    let mut runner = s.build();
    runner.activate(viconia, 0).target_objects(&[dead]).resolve();
    assert_eq!(runner.state().objects[&dead].zone, Zone::Exile);
    let before: Vec<ObjectId> = runner.state().objects.keys().copied().collect();
    runner.activate(viconia, 1).target_objects(&[dead]).resolve();
    let duplicate = runner
        .state()
        .objects
        .iter()
        .find(|(id, obj)| !before.contains(id) && obj.zone == Zone::Hand && obj.owner == P0)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| {
            let st = runner.state();
            let dump: Vec<String> = st.objects.iter().map(|(id, o)| format!("{id:?} {} {:?} {:?}", o.name, o.zone, o.owner)).collect();
            panic!("no duplicate; objects: {dump:#?}; exile_links {:?}", st.exile_links)
        });
    (runner, dead, duplicate)
}

/// Viconia, Disciple of Strength: the duplicate is a 4/4 with prismatic; the
/// exiled original is untouched (control), and the same blue card without the
/// grant cannot be paid with green.
#[test]
fn viconia_strength_duplicate_gets_two_two_and_prismatic() {
    let (mut runner, original, duplicate) =
        conjure_duplicate("The duplicate perpetually gets +2/+2 and gains prismatic.");
    let dup = &runner.state().objects[&duplicate];
    assert_eq!((dup.base_power, dup.base_toughness), (Some(4), Some(4)));
    let orig = &runner.state().objects[&original];
    assert_eq!(orig.zone, Zone::Exile);
    assert_eq!(
        (orig.base_power, orig.base_toughness),
        (Some(2), Some(2)),
        "control: the card the duplicate was made from keeps its size"
    );

    green_mana(&mut runner);
    runner
        .cast(duplicate)
        .try_resolve()
        .expect("prismatic pays {U} with green");
    let dup = &runner.state().objects[&duplicate];
    assert_eq!(dup.zone, Zone::Battlefield);
    assert_eq!((dup.power, dup.toughness), (Some(4), Some(4)));
}

/// Control for prismatic: the same conjure with only the P/T bonus leaves a
/// {U} card that green mana cannot pay.
#[test]
fn a_duplicate_without_prismatic_still_needs_blue() {
    let (mut runner, _, duplicate) = conjure_duplicate("The duplicate perpetually gets +2/+2.");
    green_mana(&mut runner);
    assert!(
        runner.cast(duplicate).try_resolve().is_err(),
        "a {{U}} card without prismatic needs blue mana"
    );
    assert_eq!(runner.state().objects[&duplicate].zone, Zone::Hand);
}

/// Viconia, Disciple of Violence: +1/+0, haste and prismatic on the duplicate.
#[test]
fn viconia_violence_duplicate_gets_one_zero_haste_and_prismatic() {
    let (mut runner, original, duplicate) =
        conjure_duplicate("The duplicate perpetually gets +1/+0 and gains haste and prismatic.");
    let dup = &runner.state().objects[&duplicate];
    assert_eq!((dup.base_power, dup.base_toughness), (Some(3), Some(2)));
    assert!(dup.base_keywords.contains(&Keyword::Haste));
    assert!(!runner.state().objects[&original]
        .base_keywords
        .contains(&Keyword::Haste));

    green_mana(&mut runner);
    runner
        .cast(duplicate)
        .try_resolve()
        .expect("prismatic pays {U} with green");
    assert!(runner.state().objects[&duplicate].has_keyword(&Keyword::Haste));
}

/// Viconia, Disciple of Blood: the duplicate, cast with green, drains 2 when
/// it enters.
#[test]
fn viconia_blood_duplicate_drains_two_when_it_enters() {
    let (mut runner, _, duplicate) = conjure_duplicate(
        "The duplicate perpetually gains prismatic and \"When this creature enters, each opponent loses 2 life and you gain 2 life.\"",
    );
    let (me, them) = (runner.life(P0), runner.life(P1));
    green_mana(&mut runner);
    runner
        .cast(duplicate)
        .try_resolve()
        .expect("prismatic pays {U} with green");
    runner.resolve_top();
    assert_eq!(runner.state().objects[&duplicate].zone, Zone::Battlefield);
    assert_eq!(runner.life(P1), them - 2);
    assert_eq!(runner.life(P0), me + 2);
}

#[test]
fn coverage_of_the_round() {
    for (name, oracle) in [
        ("Viconia, Disciple of Strength", VICONIA_STRENGTH),
        ("Viconia, Disciple of Violence", VICONIA_VIOLENCE),
        ("Viconia, Disciple of Blood", VICONIA_BLOOD),
    ] {
        assert_eq!(
            gaps(name, &[], &["Legendary", "Creature", "Elf", "Cleric"], oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
    // Control: Ace Flockbringer's conjure still duplicates the wrong card, so
    // its keyword-only "the duplicate perpetually gains flying" stays a gap.
    assert_ne!(
        gaps("Ace Flockbringer", &["Flying"], &["Creature"], ACE_FLOCKBRINGER),
        Vec::<String>::new()
    );
    // Rebirth's prismatic now reads, but its "If it has mana value 3 or less,
    // you may put it onto the battlefield" still names the original card.
    let _ = VICONIA_REBIRTH;
}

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
