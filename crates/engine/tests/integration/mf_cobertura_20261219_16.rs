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
    println!(
        "GAPS {:?}",
        gaps_with_subtypes(&name, &kwr, &tyr, &[], &oracle)
    );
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
    assert_eq!(
        (bear, land, bolt),
        (Zone::Hand, Zone::Graveyard, Zone::Graveyard)
    );
}

#[test]
fn creeping_renaissance_choosing_land_leaves_the_creature() {
    let (_, bear, land, bolt) = creeping_renaissance("Land");
    assert_eq!(
        (bear, land, bolt),
        (Zone::Graveyard, Zone::Hand, Zone::Graveyard)
    );
}

// ---------------------------------------------------------------------------
// Kor Chant / Kor Dirge — "All damage that would be dealt this turn to target
// creature you control by a source of your choice is dealt to another target
// creature instead." (CR 611.2a + CR 614.9 + CR 609.7a)
// ---------------------------------------------------------------------------

const KOR_CHANT: &str = "All damage that would be dealt this turn to target creature you control by a source of your choice is dealt to another target creature instead.";

#[test]
fn kor_chant_and_kor_dirge_have_no_coverage_gaps() {
    for name in ["Kor Chant", "Kor Dirge"] {
        let gaps = gaps_with_subtypes(name, &[], &["Instant"], &[], KOR_CHANT);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

/// P0 conjura Kor Chant: alvo = seu Grizzly Bears (2/2), destino = a Wall of
/// Stone (0/8) de P1, e escolhe `pick_giant ? Hill Giant : Gray Ogre` (ambos
/// de P1) como fonte. Depois o urso luta com o Hill Giant (3/3).
/// Devolve (zona do urso, dano na muralha, dano no gigante).
fn kor_chant_then_fight(pick_giant: bool) -> (Zone, u32, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chant = scenario
        .add_spell_to_hand_from_oracle(P0, "Kor Chant", true, KOR_CHANT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let fight = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Prey Upon",
            false,
            "Target creature you control fights target creature you don't control.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let bears = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let giant = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let ogre = scenario.add_creature(P1, "Gray Ogre", 2, 2).id();
    let wall = scenario.add_creature(P1, "Wall of Stone", 0, 8).id();
    let mut runner = scenario.build();
    let cast = runner.cast(chant).target_objects(&[bears, wall]).resolve();
    let WaitingFor::DamageSourceChoice { options, .. } = cast.final_waiting_for() else {
        panic!(
            "Kor Chant must ask for its source, got {:?}",
            cast.final_waiting_for()
        );
    };
    assert!(
        options.contains(&giant) && options.contains(&ogre),
        "{options:?}"
    );
    let source = if pick_giant { giant } else { ogre };
    runner
        .act(GameAction::ChooseDamageSource { source })
        .expect("choose the source");
    answer_stack(&mut runner);
    runner.cast(fight).target_objects(&[bears, giant]).resolve();
    answer_stack(&mut runner);
    let s = runner.state();
    (
        s.objects[&bears].zone,
        s.objects[&wall].damage_marked,
        s.objects[&giant].damage_marked,
    )
}

fn answer_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && !runner.state().stack.is_empty()
        {
            runner.act(GameAction::PassPriority).expect("pass");
        } else {
            break;
        }
    }
}

#[test]
fn kor_chant_redirects_the_chosen_source_damage() {
    // O gigante bate 3 no urso: vai para a muralha; o urso vive e bate 2.
    assert_eq!(kor_chant_then_fight(true), (Zone::Battlefield, 3, 2));
}

#[test]
fn kor_chant_leaves_other_sources_alone() {
    // Fonte escolhida = o ogro: o dano do gigante fica no urso, que morre.
    assert_eq!(kor_chant_then_fight(false), (Zone::Graveyard, 0, 2));
}

// ---------------------------------------------------------------------------
// Monastery Raid — "If this spell's freerunning cost was paid, exile the top X
// cards of your library instead." (CR 702.173a + CR 608.2c)
// ---------------------------------------------------------------------------

const MONASTERY_RAID: &str = "Freerunning {X}{R} (You may cast this spell for its freerunning cost if you dealt combat damage to a player this turn with an Assassin or commander.)\nExile the top two cards of your library. If this spell's freerunning cost was paid, exile the top X cards of your library instead. You may play the exiled cards until the end of your next turn.";

#[test]
fn monastery_raid_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Monastery Raid",
        &["Freerunning"],
        &["Sorcery"],
        &[],
        MONASTERY_RAID,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Monastery Raid ({2}{R}). `freerunning`: com a permissão do
/// turno, paga {X}{R} com X = 4. Devolve quantas cartas do grimório foram
/// exiladas.
fn monastery_raid_exiled(freerunning: bool) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["L1", "L2", "L3", "L4", "L5", "L6", "L7"]);
    let raid = scenario
        .add_spell_to_hand(P0, "Monastery Raid", false)
        .from_oracle_text_with_keywords(&["freerunning:{X}{R}"], MONASTERY_RAID)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    if freerunning {
        runner
            .state_mut()
            .assassin_or_commander_dealt_combat_damage_this_turn
            .insert(P0);
    }
    fund(&mut runner, ManaType::Red, 5);
    let card_id = runner.state().objects[&raid].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: raid,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast");
    for _ in 0..40 {
        if runner.state().objects[&raid].zone == Zone::Graveyard && runner.state().stack.is_empty()
        {
            break;
        }
        if let WaitingFor::CastingVariantChoice { options, .. } = &runner.state().waiting_for {
            let index = options
                .iter()
                .position(|o| format!("{o:?}").contains("Freerunning") == freerunning)
                .expect("the wanted casting variant");
            runner
                .act(GameAction::ChooseCastingVariant { index })
                .expect("choose the casting variant");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::ChooseX { value: 4 }))
            .cloned();
        let next = match pick {
            Some(a) => a,
            None if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) => {
                GameAction::PassPriority
            }
            None => actions.first().cloned().expect("a legal answer"),
        };
        runner.act(next).expect("answer");
    }
    assert_eq!(runner.state().objects[&raid].zone, Zone::Graveyard);
    runner
        .state()
        .exile
        .iter()
        .filter(|id| runner.state().objects[*id].name.starts_with('L'))
        .count()
}

#[test]
fn monastery_raid_freerunning_exiles_x_cards() {
    assert_eq!(monastery_raid_exiled(true), 4);
}

#[test]
fn monastery_raid_normal_cast_exiles_two() {
    assert_eq!(monastery_raid_exiled(false), 2);
}
