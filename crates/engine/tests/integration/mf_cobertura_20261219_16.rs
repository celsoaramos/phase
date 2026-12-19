//! Cartas da fila de cobertura do motor (rodada das 16h UTC de 19/12/2026).
//! Cada correção tem um teste que JOGA a carta e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

/// Sonda local da rodada (ignorada no CI): lê `MF_PROBE` (JSON com
/// `[{name, oracle, keywords, types, subtypes}]`) e imprime as lacunas de
/// cada carta no parser desta branch.
#[test]
#[ignore]
fn probe_gaps_from_file() {
    let Ok(path) = std::env::var("MF_PROBE") else {
        return;
    };
    let text = std::fs::read_to_string(path).expect("probe file");
    let cards: Vec<serde_json::Value> = serde_json::from_str(&text).expect("probe json");
    let strs = |v: &serde_json::Value| -> Vec<String> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    for c in &cards {
        let name = c["name"].as_str().unwrap_or("");
        let oracle = c["oracle"].as_str().unwrap_or("");
        let kw = strs(&c["keywords"]);
        let ty = strs(&c["types"]);
        let st = strs(&c["subtypes"]);
        let kw: Vec<&str> = kw.iter().map(String::as_str).collect();
        let ty: Vec<&str> = ty.iter().map(String::as_str).collect();
        let st: Vec<&str> = st.iter().map(String::as_str).collect();
        let gaps = gaps_with_subtypes(name, &kw, &ty, &st, oracle);
        println!("PROBE\t{name}\t{}", gaps.join(" | "));
    }
}

/// Sonda local: imprime o AST de `MF_ORACLE` (ignorada no CI).
#[test]
#[ignore]
fn probe_ast_from_env() {
    let Ok(oracle) = std::env::var("MF_ORACLE") else {
        return;
    };
    let name = std::env::var("MF_NAME").unwrap_or_else(|_| "Probe".to_string());
    let types: Vec<String> = std::env::var("MF_TYPES")
        .unwrap_or_else(|_| "Sorcery".to_string())
        .split(',')
        .map(str::to_string)
        .collect();
    let kw: Vec<String> = std::env::var("MF_KW")
        .unwrap_or_default()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect();
    let parsed = engine::parser::parse_oracle_text(&oracle, &name, &kw, &types, &[]);
    println!("{:#?}", parsed.abilities);
    println!("{:#?}", parsed.triggers);
    let kwr: Vec<&str> = kw.iter().map(String::as_str).collect();
    let tyr: Vec<&str> = types.iter().map(String::as_str).collect();
    println!("GAPS {:?}", gaps_with_subtypes(&name, &kwr, &tyr, &[], &oracle));
}

fn fund(runner: &mut GameRunner, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

fn zombies_of(runner: &GameRunner) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let o = &runner.state().objects[*id];
            o.controller == P0 && o.name == "Zombie"
        })
        .count()
}

// ---------------------------------------------------------------------------
// From Under the Floorboards — "If this spell's madness cost was paid, instead
// create X of those tokens and you gain X life." (CR 702.35a + CR 608.2c)
// A condição de madness só era lida em ETB de permanente: a mágica caía em
// `instead_condition`.
// ---------------------------------------------------------------------------

const FROM_UNDER_THE_FLOORBOARDS: &str = "Madness {X}{B}{B} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nCreate three tapped 2/2 black Zombie creature tokens and you gain 3 life. If this spell's madness cost was paid, instead create X of those tokens and you gain X life.";

#[test]
fn from_under_the_floorboards_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "From Under the Floorboards",
        &["Madness"],
        &["Sorcery"],
        &[],
        FROM_UNDER_THE_FLOORBOARDS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura From Under the Floorboards ({3}{B}{B}). `madness`: descarta e
/// conjura pela loucura com X = 5 (7 manas pretas); senão, do jeito normal.
/// Devolve (fichas Zombie, vida de P0).
fn floorboards_outcome(madness: bool) -> (usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "From Under the Floorboards",
            false,
            FROM_UNDER_THE_FLOORBOARDS,
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 3,
        })
        .id();
    let discard = scenario
        .add_spell_to_hand_from_oracle(P0, "Discard Spell", false, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let life0 = runner.state().players[0].life;
    fund(&mut runner, ManaType::Black, if madness { 7 } else { 5 });
    if madness {
        runner.cast(discard).commit();
    } else {
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: Vec::new(),
                payment_mode: Default::default(),
            })
            .expect("hard-cast");
    }
    for _ in 0..60 {
        let settled = runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && runner.state().objects[&spell].zone == Zone::Graveyard;
        if settled {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .or_else(|| {
                actions
                    .iter()
                    .find(|a| matches!(a, GameAction::ChooseX { value: 5 }))
            })
            .cloned();
        let next = match pick {
            Some(action) => action,
            None if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) => {
                GameAction::PassPriority
            }
            None => actions.first().cloned().expect("a legal answer"),
        };
        runner.act(next).expect("answer the prompt");
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    (zombies_of(&runner), runner.state().players[0].life - life0)
}

#[test]
fn from_under_the_floorboards_madness_creates_x_tokens_and_gains_x() {
    assert_eq!(floorboards_outcome(true), (5, 5));
}

#[test]
fn from_under_the_floorboards_hard_cast_creates_three() {
    assert_eq!(floorboards_outcome(false), (3, 3));
}

/// Controle: o "instead" da loucura com guarda própria (Welcome to the Fold)
/// ou com divisão (Avacyn's Judgment) jogaria errado, então segue lacuna.
#[test]
fn madness_instead_with_guard_or_division_stays_a_gap() {
    let welcome = "Madness {X}{U}{U} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nGain control of target creature if its toughness is 2 or less. If this spell's madness cost was paid, instead gain control of that creature if its toughness is X or less.";
    let avacyn = "Madness {X}{R} (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)\nAvacyn's Judgment deals 2 damage divided as you choose among any number of targets. If this spell's madness cost was paid, it deals X damage divided as you choose among those permanents and/or players instead.";
    for (name, oracle) in [
        ("Welcome to the Fold", welcome),
        ("Avacyn's Judgment", avacyn),
    ] {
        let gaps = gaps_with_subtypes(name, &["Madness"], &["Sorcery"], &[], oracle);
        assert!(!gaps.is_empty(), "{name} must keep a gap");
    }
}

// ---------------------------------------------------------------------------
// Creeping Renaissance — "Choose a permanent type. Return all cards of the
// chosen type from your graveyard to your hand." (CR 110.4) A escolha de
// "permanent type" não era lida e a carta não perguntava nada.
// ---------------------------------------------------------------------------

const CREEPING_RENAISSANCE: &str = "Choose a permanent type. Return all cards of the chosen type from your graveyard to your hand.\nFlashback {5}{G}{G} (You may cast this card from your graveyard for its flashback cost. Then exile it.)";

#[test]
fn creeping_renaissance_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Creeping Renaissance",
        &["Flashback"],
        &["Sorcery"],
        &[],
        CREEPING_RENAISSANCE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Creeping Renaissance com um urso, um terreno e uma mágica no
/// cemitério, e escolhe `choice`. Devolve (opções oferecidas, zona do urso,
/// zona do terreno, zona da mágica).
fn creeping_renaissance(choice: &str) -> (Vec<String>, Zone, Zone, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Creeping Renaissance", false, CREEPING_RENAISSANCE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let bear = scenario
        .add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2)
        .id();
    let land = scenario.add_land_to_graveyard(P0, "Forest").id();
    let bolt = scenario
        .add_spell_to_graveyard(P0, "Lightning Bolt", true)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast");
    let mut offered = Vec::new();
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                offered = options.clone();
                runner
                    .act(GameAction::ChooseOption {
                        choice: choice.to_string(),
                    })
                    .expect("choose a permanent type");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let z = |id: ObjectId| runner.state().objects[&id].zone;
    (offered, z(bear), z(land), z(bolt))
}

#[test]
fn creeping_renaissance_returns_only_the_chosen_permanent_type() {
    let (offered, bear, land, bolt) = creeping_renaissance("Creature");
    assert!(offered.iter().any(|o| o == "Battle"), "{offered:?}");
    assert!(!offered.iter().any(|o| o == "Instant"), "{offered:?}");
    assert_eq!((bear, land, bolt), (Zone::Hand, Zone::Graveyard, Zone::Graveyard));
}

#[test]
fn creeping_renaissance_choosing_land_leaves_the_creature() {
    let (_, bear, land, bolt) = creeping_renaissance("Land");
    assert_eq!((bear, land, bolt), (Zone::Graveyard, Zone::Hand, Zone::Graveyard));
}
