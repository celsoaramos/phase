//! Faixa C cobertura (mec43): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Coverage gaps of the face assembled from the Oracle text.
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
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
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

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

// --- Dr. McCoy, Surly Surgeon --------------------------------------------------

const DR_MCCOY: &str = "When Dr. McCoy enters, put a +1/+1 counter on another target creature you control.\nIf another creature you control with a +1/+1 counter on it would be destroyed, instead remove all +1/+1 counters from it and all damage already dealt to it is healed.";

const DOOM_BLADE: &str = "Destroy target creature.";

struct McCoyBoard {
    runner: GameRunner,
    doom: ObjectId,
    mccoy: ObjectId,
    /// P0's 2/2 with two +1/+1 counters and one damage marked.
    patient: ObjectId,
    /// P0's 2/2 without counters.
    plain: ObjectId,
    /// P1's 2/2 with a +1/+1 counter.
    rival: ObjectId,
}

/// P0 controls Dr. McCoy (with a +1/+1 counter of its own when
/// `mccoy_countered`), a countered patient and a plain creature, and holds a
/// "Destroy target creature." instant with mana; P1 controls a countered
/// creature.
fn mccoy_board(mccoy_countered: bool) -> McCoyBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Black);
    let mccoy = sc
        .add_creature_from_oracle(P0, "Dr. McCoy, Surly Surgeon", 2, 2, DR_MCCOY)
        .id();
    let patient = sc
        .add_creature(P0, "Patient", 2, 2)
        .with_damage_marked(1)
        .id();
    let plain = sc.add_creature(P0, "Plain Bear", 2, 2).id();
    let rival = sc.add_creature(P1, "Rival Bear", 2, 2).id();
    sc.with_counter(patient, CounterType::Plus1Plus1, 2);
    sc.with_counter(rival, CounterType::Plus1Plus1, 1);
    if mccoy_countered {
        sc.with_counter(mccoy, CounterType::Plus1Plus1, 1);
    }
    let doom = sc
        .add_spell_to_hand_from_oracle(P0, "Doom Blade", true, DOOM_BLADE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    McCoyBoard {
        runner,
        doom,
        mccoy,
        patient,
        plain,
        rival,
    }
}

fn doom(board: &mut McCoyBoard, target: ObjectId) {
    board
        .runner
        .cast(board.doom)
        .target_objects(&[target])
        .resolve();
    engine::game::layers::flush_layers(board.runner.state_mut());
}

/// CR 614.1a + CR 701.8a + CR 120.6: destroying P0's countered creature is
/// replaced — it stays on the battlefield, loses every +1/+1 counter and its
/// marked damage.
#[test]
fn dr_mccoy_replaces_destruction_of_a_countered_creature() {
    let mut board = mccoy_board(false);
    let patient = board.patient;
    doom(&mut board, patient);
    let obj = &board.runner.state().objects[&patient];
    assert_eq!(obj.zone, Zone::Battlefield, "destruction was replaced");
    assert_eq!(plus_counters(&board.runner, patient), 0);
    assert_eq!(obj.damage_marked, 0, "all damage already dealt is healed");
    assert_eq!(obj.power, Some(2));
}

/// Controls: a creature without a +1/+1 counter, an opponent's countered
/// creature, and Dr. McCoy itself ("another") are all destroyed.
#[test]
fn dr_mccoy_does_not_save_uncountered_opposing_or_itself() {
    let mut board = mccoy_board(false);
    let plain = board.plain;
    doom(&mut board, plain);
    assert_eq!(board.runner.state().objects[&plain].zone, Zone::Graveyard);

    let mut board = mccoy_board(false);
    let rival = board.rival;
    doom(&mut board, rival);
    assert_eq!(board.runner.state().objects[&rival].zone, Zone::Graveyard);

    let mut board = mccoy_board(true);
    let mccoy = board.mccoy;
    doom(&mut board, mccoy);
    assert_eq!(board.runner.state().objects[&mccoy].zone, Zone::Graveyard);
}

/// CR 704.5g + CR 614.1a: lethal damage destroys the creature as a state-based
/// action, and that destruction is replaced too: the 4/4 patient (2/2 with two
/// counters) marked with four damage survives as a 2/2 with no damage.
#[test]
fn dr_mccoy_replaces_destruction_by_lethal_damage() {
    let mut board = mccoy_board(false);
    let patient = board.patient;
    board
        .runner
        .state_mut()
        .objects
        .get_mut(&patient)
        .unwrap()
        .damage_marked = 4;
    engine::game::sba::check_state_based_actions(board.runner.state_mut(), &mut Vec::new());
    engine::game::layers::flush_layers(board.runner.state_mut());
    let obj = &board.runner.state().objects[&patient];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert_eq!(obj.damage_marked, 0);
    assert_eq!(plus_counters(&board.runner, patient), 0);
}

#[test]
fn dr_mccoy_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Dr. McCoy, Surly Surgeon",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Doctor"],
        DR_MCCOY,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}
