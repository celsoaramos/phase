//! MagicFinder coverage routine, 01/01/2027 16 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
//!
//! - "Choose target spell. If it's a creature spell, it perpetually gets
//!   -2/-0." (Undersimplify): a bare "it" after a declared stack-spell target
//!   reads "<type> spell" as a test of that spell (CR 608.2c).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const UNDERSIMPLIFY: &str = "Choose target spell. If it's a creature spell, it perpetually gets -2/-0. Counter that spell unless its controller pays {2}.";

/// P0 casts `victim` (a creature 3/3 or a sorcery); P1 answers with
/// Undersimplify at it. Returns the runner at the unless-payment question and
/// the spell.
fn undersimplify_at(creature: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = if creature {
        scenario
            .add_creature_to_hand(P0, "Hill Giant", 3, 3)
            .with_mana_cost(ManaCost::generic(2))
            .id()
    } else {
        scenario
            .add_spell_to_hand_from_oracle(P0, "Divination", false, "Draw two cards.")
            .with_mana_cost(ManaCost::generic(2))
            .id()
    };
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Undersimplify", true, UNDERSIMPLIFY)
        .id();
    let mut runner = scenario.build();
    runner.cast(victim).commit();
    let on_stack = runner.state().stack.back().expect("victim spell").id;
    engine::game::engine::apply_as_current_for_simulation(
        runner.state_mut(),
        GameAction::PassPriority,
    )
    .expect("P0 passes");
    runner
        .cast(spell)
        .free_cast()
        .target_object(on_stack)
        .commit();
    runner.resolve_top();
    (runner, on_stack)
}

fn asks_p0_to_pay(runner: &GameRunner) -> bool {
    matches!(&runner.state().waiting_for, WaitingFor::UnlessPayment { player, .. } if *player == P0)
}

/// The creature spell perpetually loses two power; paying {2} lets it resolve
/// as a 1/3, and the -2/-0 stays with the card.
#[test]
fn undersimplify_shrinks_a_creature_spell_perpetually() {
    let (mut runner, giant) = undersimplify_at(true);
    assert!(asks_p0_to_pay(&runner), "{:?}", runner.state().waiting_for);
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("pay {2}");
    runner.resolve_top();
    let obj = &runner.state().objects[&giant];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert_eq!((obj.power, obj.toughness), (Some(1), Some(3)));
}

/// Declined: the creature spell is countered and goes to the graveyard still
/// carrying -2/-0 (perpetual, CR-less Alchemy).
#[test]
fn undersimplify_countered_creature_keeps_the_penalty() {
    let (mut runner, giant) = undersimplify_at(true);
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    let obj = &runner.state().objects[&giant];
    assert_eq!(obj.zone, Zone::Graveyard);
    assert_eq!(obj.base_power, Some(1));
}

/// Control: a non-creature spell is only countered; nothing perpetual is
/// applied (the "if it's a creature spell" test is read, not skipped).
#[test]
fn undersimplify_noncreature_spell_is_only_countered() {
    let (mut runner, divination) = undersimplify_at(false);
    assert!(runner.state().objects[&divination].perpetual_mods.is_empty());
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    assert_eq!(runner.state().objects[&divination].zone, Zone::Graveyard);
    assert!(runner.state().objects[&divination].perpetual_mods.is_empty());
}

/// Probe: prints the coverage gaps of the faces listed in `MF_PROBE`
/// (a JSON array of `[name, [types], [keywords], oracle]`). No-op without it.
#[test]
fn mf_probe_gaps() {
    let Ok(path) = std::env::var("MF_PROBE") else {
        return;
    };
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<(String, Vec<String>, Vec<String>, String)> = serde_json::from_str(&text).unwrap();
    for (name, types, keywords, oracle) in rows {
        let kw: Vec<&str> = keywords.iter().map(String::as_str).collect();
        let ty: Vec<&str> = types.iter().map(String::as_str).collect();
        println!("== {name}: {:?}", gaps_with_keywords(&name, &kw, &ty, &oracle));
        if std::env::var("MF_DUMP").is_ok_and(|d| name.contains(&d)) {
            let face = face_with_keywords(&name, &kw, &ty, &oracle);
            println!("{:#?}\n{:#?}\n{:#?}", face.abilities, face.triggers, face.replacements);
        }
    }
}

fn gaps_with_keywords(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    engine::game::coverage::card_face_gaps(&face_with_keywords(name, keywords, types, oracle))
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

/// The queue cards this round fixed no longer carry a coverage gap.
#[test]
fn cards_fixed_this_round_have_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Undersimplify", &[], &["Instant"], UNDERSIMPLIFY),
        Vec::<String>::new()
    );
}
