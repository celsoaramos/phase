//! Faixa C cobertura (mec42): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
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

// --- Mimeoplasm, Revered One ---------------------------------------------------

const MIMEOPLASM: &str = "As Mimeoplasm enters, exile up to X creature cards from your graveyard. It enters with three +1/+1 counters on it for each creature card exiled this way.\n{2}: Mimeoplasm becomes a copy of target creature card exiled with it, except it's 0/0 and has this ability.";

struct MimeoBoard {
    runner: GameRunner,
    mimeoplasm: ObjectId,
    hydra: ObjectId,
    bear: ObjectId,
    rat: ObjectId,
}

/// Mimeoplasm in hand with {X}{B}{G}{U} payable for X up to 4, and three
/// creature cards in the graveyard. These tests play its enters replacement;
/// its "{2}: becomes a copy of target creature card exiled with it" ability is
/// not covered (the card stays blocked on it).
fn mimeo_board() -> MimeoBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for color in [
        ManaColor::Black,
        ManaColor::Green,
        ManaColor::Blue,
        ManaColor::White,
        ManaColor::White,
        ManaColor::White,
        ManaColor::White,
    ] {
        sc.add_basic_land(P0, color);
    }
    let mimeoplasm = sc
        .add_creature_to_hand_from_oracle(P0, "Mimeoplasm, Revered One", 0, 0, MIMEOPLASM)
        .with_subtypes(vec!["Ooze"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::X,
                ManaCostShard::Black,
                ManaCostShard::Green,
                ManaCostShard::Blue,
            ],
            generic: 0,
        })
        .id();
    let hydra = sc
        .add_creature_to_graveyard(P0, "Old Hydra", 4, 4)
        .from_oracle_text("Trample")
        .id();
    let bear = sc.add_creature_to_graveyard(P0, "Grave Bear", 2, 2).id();
    let rat = sc.add_creature_to_graveyard(P0, "Grave Rat", 1, 1).id();
    MimeoBoard {
        runner: sc.build(),
        mimeoplasm,
        hydra,
        bear,
        rat,
    }
}

/// CR 614.1c + CR 107.3m: cast for X = 2, Mimeoplasm exiles two of the three
/// creature cards as it enters and enters with three +1/+1 counters for each.
#[test]
fn mimeoplasm_exiles_up_to_x_and_enters_with_three_counters_each() {
    let MimeoBoard {
        mut runner,
        mimeoplasm,
        hydra,
        bear,
        rat,
    } = mimeo_board();
    let outcome = runner
        .cast(mimeoplasm)
        .x(2)
        .effect_zone(&[hydra, bear])
        .resolve();
    assert_eq!(outcome.zone_of(mimeoplasm), Zone::Battlefield);
    assert_eq!(outcome.zone_of(hydra), Zone::Exile);
    assert_eq!(outcome.zone_of(bear), Zone::Exile);
    assert_eq!(outcome.zone_of(rat), Zone::Graveyard);
    assert_eq!(plus_counters(&runner, mimeoplasm), 6);
}

/// Control: cast for X = 0 nothing is exiled, it enters with no counters, and
/// the 0/0 dies (CR 704.5f).
#[test]
fn mimeoplasm_for_x_zero_exiles_nothing_and_dies() {
    let MimeoBoard {
        mut runner,
        mimeoplasm,
        hydra,
        ..
    } = mimeo_board();
    let outcome = runner.cast(mimeoplasm).x(0).resolve();
    assert_eq!(outcome.zone_of(hydra), Zone::Graveyard);
    assert_eq!(outcome.zone_of(mimeoplasm), Zone::Graveyard);
}

// --- Thief of Blood ------------------------------------------------------------

const THIEF_OF_BLOOD: &str = "Flying\nAs this creature enters, remove all counters from all permanents. This creature enters with a +1/+1 counter on it for each counter removed this way.";

/// Three players; P1 has a creature with two +1/+1 counters and P2 an artifact
/// with three charge counters when `countered`. Returns the Thief's counters,
/// and the counters left on the other permanents.
fn thief_enters(countered: bool) -> (u32, u32) {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let thief = sc
        .add_creature_to_hand_from_oracle(P0, "Thief of Blood", 1, 1, THIEF_OF_BLOOD)
        .with_subtypes(vec!["Vampire"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 4,
        })
        .id();
    let bear = sc.add_creature(P1, "Countered Bear", 2, 2).id();
    let relic = sc.add_artifact_from_oracle(p2, "Charged Relic", "").id();
    if countered {
        sc.with_counter(bear, CounterType::Plus1Plus1, 2);
        sc.with_counter(relic, CounterType::Generic("charge".to_string()), 3);
    }
    let mut runner = sc.build();
    runner.cast(thief).resolve();
    let left: u32 = [bear, relic]
        .iter()
        .map(|id| runner.state().objects[id].counters.values().sum::<u32>())
        .sum();
    (plus_counters(&runner, thief), left)
}

/// CR 614.1c + CR 122.1: the Thief takes every counter on every permanent
/// as it enters — two +1/+1 and three charge counters make five +1/+1.
#[test]
fn thief_of_blood_removes_all_counters_and_enters_with_that_many() {
    assert_eq!(thief_enters(true), (5, 0));
}

/// Control: with no counters on the battlefield it enters with none.
#[test]
fn thief_of_blood_without_counters_enters_with_none() {
    assert_eq!(thief_enters(false), (0, 0));
}

#[test]
fn thief_of_blood_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Thief of Blood",
            &["Flying"],
            &["Creature"],
            &["Vampire"],
            THIEF_OF_BLOOD
        ),
        Vec::<String>::new()
    );
}

// --- Arsenal Thresher -----------------------------------------------------------

const ARSENAL_THRESHER: &str = "As this creature enters, you may reveal any number of other artifact cards from your hand. This creature enters with a +1/+1 counter on it for each card revealed this way.";

/// Arsenal Thresher in hand with {2}{W/B}{U} payable, two artifact cards and a
/// sorcery card beside it. Reveals the first `reveal` artifact cards (zero
/// declines the "you may") and returns the Thresher's +1/+1 counters.
fn thresher_enters(reveal: usize) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Blue,
        ManaColor::Blue,
    ] {
        sc.add_basic_land(P0, color);
    }
    let thresher = sc
        .add_creature_to_hand_from_oracle(P0, "Arsenal Thresher", 2, 2, ARSENAL_THRESHER)
        .as_artifact_creature()
        .with_subtypes(vec!["Construct"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::WhiteBlack, ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let relic = sc
        .add_artifact_to_hand_from_oracle(P0, "Hand Relic", "")
        .id();
    let idol = sc
        .add_artifact_to_hand_from_oracle(P0, "Hand Idol", "")
        .id();
    sc.add_spell_to_hand_from_oracle(P0, "Hand Sorcery", false, "Draw a card.");
    let mut runner = sc.build();
    if reveal == 0 {
        runner.cast(thresher).decline_optional().resolve();
    } else {
        runner.cast(thresher).accept_optional().resolve();
        // CR 614.12a: the reveal is chosen as it enters.
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::RevealChoice { .. }
        ));
        let revealed = [relic, idol][..reveal].to_vec();
        runner
            .act(GameAction::SelectCards { cards: revealed })
            .expect("reveal choice accepted");
    }
    assert_eq!(runner.state().objects[&thresher].zone, Zone::Battlefield);
    assert_eq!(
        runner.state().objects[&relic].zone,
        Zone::Hand,
        "revealed, not moved"
    );
    plus_counters(&runner, thresher)
}

/// CR 614.1c + CR 614.12a + CR 701.20a: revealing both artifact cards as it
/// enters makes it enter with two +1/+1 counters; revealing one, with one.
#[test]
fn arsenal_thresher_enters_with_a_counter_per_revealed_artifact() {
    assert_eq!(thresher_enters(2), 2);
    assert_eq!(thresher_enters(1), 1);
}

/// Control: declining the reveal leaves it without counters.
#[test]
fn arsenal_thresher_declining_the_reveal_enters_without_counters() {
    assert_eq!(thresher_enters(0), 0);
}

#[test]
fn arsenal_thresher_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Arsenal Thresher",
            &[],
            &["Artifact", "Creature"],
            &["Construct"],
            ARSENAL_THRESHER
        ),
        Vec::<String>::new()
    );
}

// --- Djinn of Infinite Deceits --------------------------------------------------

const DJINN: &str = "Flying\n{T}: Exchange control of two target nonlegendary creatures. You can't activate this ability during combat.";

/// The Djinn and a bear for P0, a wolf for P1, at `phase` with P0 holding
/// priority.
fn djinn_board(phase: Phase) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(phase);
    let djinn = sc
        .add_creature_from_oracle(P0, "Djinn of Infinite Deceits", 2, 7, DJINN)
        .with_subtypes(vec!["Djinn"])
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let wolf = sc.add_creature(P1, "Wolf", 3, 3).id();
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    (runner, djinn, bear, wolf)
}

fn djinn_activation_offered(runner: &GameRunner, djinn: ObjectId) -> bool {
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|action| {
            matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == djinn)
        })
}

/// CR 701.12a: outside combat the Djinn exchanges control of the two targets.
#[test]
fn djinn_of_infinite_deceits_exchanges_control_outside_combat() {
    let (mut runner, djinn, bear, wolf) = djinn_board(Phase::PreCombatMain);
    assert!(djinn_activation_offered(&runner, djinn));
    runner
        .activate(djinn, 0)
        .target_objects(&[bear, wolf])
        .resolve();
    assert_eq!(runner.state().objects[&bear].controller, P1);
    assert_eq!(runner.state().objects[&wolf].controller, P0);
}

/// CR 602.5 + CR 506.1: during combat the ability can't be activated.
#[test]
fn djinn_of_infinite_deceits_cant_be_activated_during_combat() {
    for phase in [
        Phase::BeginCombat,
        Phase::DeclareAttackers,
        Phase::EndCombat,
    ] {
        let (runner, djinn, _, _) = djinn_board(phase);
        assert!(!djinn_activation_offered(&runner, djinn), "{phase:?}");
    }
}

#[test]
fn djinn_of_infinite_deceits_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Djinn of Infinite Deceits",
            &["Flying"],
            &["Creature"],
            &["Djinn"],
            DJINN
        ),
        Vec::<String>::new()
    );
}
