//! MagicFinder coverage routine, 31/12/2026 16 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Answers every non-priority prompt with the first legal action.
fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn is_creature(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .card_types
        .core_types
        .contains(&CoreType::Creature)
}

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    let kw: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let ty: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &kw, &ty, &[]);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = kw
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
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

// ---------------------------------------------------------------------------
// "It perpetually becomes an artifact creature."
// ---------------------------------------------------------------------------

const TURBOCHARGED_ESCAPE: &str = "Destroy all non-Vehicle creatures. Then choose a Vehicle you control. It perpetually becomes an artifact creature.";

/// P0 casts Turbocharged Escape with one Vehicle, a plain artifact and a
/// creature; P1 has a creature and a Vehicle.
#[test]
fn turbocharged_escape_makes_the_chosen_vehicle_a_creature_for_good() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let mine = s
        .add_creature(P0, "My Vehicle", 4, 3)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .id();
    let rock = s
        .add_artifact_from_oracle(P0, "My Rock", "{T}: Add {C}.")
        .id();
    let bear = s.add_creature(P0, "My Bear", 2, 2).id();
    let theirs = s.add_creature(P1, "Their Bear", 2, 2).id();
    let their_vehicle = s
        .add_creature(P1, "Their Vehicle", 3, 3)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Turbocharged Escape", false, TURBOCHARGED_ESCAPE)
        .id();
    let mut runner = s.build();
    assert!(!is_creature(&runner, mine));
    runner.cast(spell).free_cast().resolve();
    answer_prompts(&mut runner);

    assert_eq!(runner.state().objects[&bear].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&mine].zone, Zone::Battlefield);
    assert!(
        is_creature(&runner, mine),
        "the chosen Vehicle is a creature"
    );
    assert!(runner.state().objects[&mine]
        .card_types
        .core_types
        .contains(&CoreType::Artifact));
    assert!(runner.state().objects[&mine]
        .card_types
        .subtypes
        .iter()
        .any(|t| t == "Vehicle"));
    let obj = &runner.state().objects[&mine];
    assert_eq!((obj.power, obj.toughness), (Some(4), Some(3)));
    // Control: the plain artifact and the opponent's Vehicle are untouched.
    assert!(!is_creature(&runner, rock));
    assert!(!is_creature(&runner, their_vehicle));
}

/// The change follows the card out of play: bounced to hand it is still an
/// artifact creature card.
#[test]
fn turbocharged_escape_change_survives_leaving_the_battlefield() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let mine = s
        .add_creature(P0, "My Vehicle", 4, 3)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Turbocharged Escape", false, TURBOCHARGED_ESCAPE)
        .id();
    let bounce = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Bounce",
            true,
            "Return target nonland permanent to its owner's hand.",
        )
        .id();
    let mut runner = s.build();
    runner.cast(spell).free_cast().resolve();
    answer_prompts(&mut runner);
    runner
        .cast(bounce)
        .free_cast()
        .target_objects(&[mine])
        .resolve();
    let card = runner
        .state()
        .objects
        .values()
        .find(|o| o.name == "My Vehicle" && o.zone == Zone::Hand)
        .map(|o| o.id)
        .expect("the Vehicle is back in hand");
    assert!(is_creature(&runner, card));
}

// ---------------------------------------------------------------------------
// "It perpetually gains trample and gets +X/+X, where X is ~'s power."
// ---------------------------------------------------------------------------

const DINA: &str = "Lifelink\nWhenever you gain life, Dina perpetually gets +1/+1.\nWhen Dina dies, choose a creature card in your hand. It perpetually gains trample and gets +X/+X, where X is Dina's power.";

/// Dina (1/1 with `counters` +1/+1 counters) dies; P0 holds a 2/2 creature
/// card and a sorcery. Returns (creature card, sorcery card).
fn dina_dies_with_counters(counters: u32) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let dina = s
        .add_creature_from_oracle(P0, "Dina, Flesh Sower", 1, 1, DINA)
        .id();
    let bear = s
        .add_creature_to_hand_from_oracle(P0, "Hand Bear", 2, 2, "")
        .id();
    let sorcery = s
        .add_spell_to_hand_from_oracle(P0, "Hand Sorcery", false, "Draw a card.")
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .id();
    let mut runner = s.build();
    if counters > 0 {
        runner
            .state_mut()
            .objects
            .get_mut(&dina)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, counters);
    }
    runner
        .cast(kill)
        .free_cast()
        .target_objects(&[dina])
        .resolve();
    answer_prompts(&mut runner);
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.pass_both_players();
        answer_prompts(&mut runner);
    }
    assert_eq!(runner.state().objects[&dina].zone, Zone::Graveyard);
    (runner, bear, sorcery)
}

#[test]
fn dina_grows_the_chosen_creature_card_by_her_last_power() {
    // Dina died as a 3/3 (two counters): the card in hand gets +3/+3.
    let (runner, bear, sorcery) = dina_dies_with_counters(2);
    let obj = &runner.state().objects[&bear];
    assert_eq!(obj.zone, Zone::Hand);
    assert_eq!((obj.base_power, obj.base_toughness), (Some(5), Some(5)));
    assert!(obj.base_keywords.contains(&Keyword::Trample));
    // Control: the sorcery is not a creature card and is not touched.
    assert!(!runner.state().objects[&sorcery]
        .base_keywords
        .contains(&Keyword::Trample));
}

#[test]
fn dina_bonus_tracks_her_power_not_a_fixed_number() {
    // Control: a plain 1/1 Dina gives +1/+1.
    let (runner, bear, _) = dina_dies_with_counters(0);
    let obj = &runner.state().objects[&bear];
    assert_eq!((obj.base_power, obj.base_toughness), (Some(3), Some(3)));
    assert!(obj.base_keywords.contains(&Keyword::Trample));
}

const PEP: &str = "Trample, Haste\nWhenever a creature you control deals combat damage to a player, exile the top card of that player's library. It perpetually becomes an artifact if it's a nonland permanent card. Until end of turn, you may play the exiled card.\n{T}, Sacrifice an artifact: Add three mana of any one color.";

#[test]
fn coverage_of_the_round() {
    assert_eq!(
        gaps(
            "Turbocharged Escape",
            &[],
            &["Sorcery"],
            TURBOCHARGED_ESCAPE
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Dina, Flesh Sower", &["Lifelink"], &["Creature"], DINA),
        Vec::<String>::new()
    );
    // Control: Ace Flockbringer's "conjure a duplicate of it" still conjures
    // Ace itself instead of the cast spell, so its "the duplicate perpetually
    // gains flying" stays a gap rather than making the card look supported.
    assert!(!gaps(
        "Ace Flockbringer",
        &["Flying"],
        &["Creature"],
        ACE_FLOCKBRINGER
    )
    .is_empty());
    assert_eq!(
        gaps(
            "Prototype X-8",
            &[],
            &["Artifact", "Creature"],
            PROTOTYPE_X8
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Dalkovan Outrider", &[], &["Creature"], DALKOVAN_OUTRIDER),
        Vec::<String>::new()
    );
    // Control: Pep's "it" (the exiled top card) has no chosen referent in its
    // chain, so the clause stays a gap instead of retyping the wrong object.
    assert!(!gaps(
        "Pep, Raucous Raider",
        &["Trample", "Haste"],
        &["Creature"],
        PEP
    )
    .is_empty());
}

// ---------------------------------------------------------------------------
// "The duplicate perpetually becomes a Robot artifact in addition to its
// other types."
// ---------------------------------------------------------------------------

const ACE_FLOCKBRINGER: &str = "Flying\nWhenever you cast a creature spell without flying, conjure a duplicate of it into your hand. The duplicate perpetually gains flying. This ability triggers only once each turn.";

const PROTOTYPE_X8: &str = "This spell costs {2} less to cast for each creature card in your graveyard.\nWhenever another creature you control enters, if you cast it, sacrifice it. If you do, conjure a duplicate of it onto the battlefield. The duplicate perpetually becomes a Robot artifact in addition to its other types.";

fn robot_artifact(runner: &GameRunner, id: ObjectId) -> bool {
    let obj = &runner.state().objects[&id];
    obj.card_types.core_types.contains(&CoreType::Artifact)
        && obj.card_types.subtypes.iter().any(|t| t == "Robot")
}

#[test]
fn prototype_x8_turns_a_cast_creature_into_a_robot_artifact_duplicate() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Prototype X-8", 8, 8, PROTOTYPE_X8)
        .as_artifact_creature();
    let bear = s
        .add_creature_to_hand_from_oracle(P0, "Probe Bear", 2, 2, "")
        .with_subtypes(vec!["Bear"])
        .id();
    let mut runner = s.build();
    runner.cast(bear).free_cast().resolve();
    answer_prompts(&mut runner);
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.pass_both_players();
        answer_prompts(&mut runner);
    }
    let duplicates: Vec<ObjectId> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.name == "Probe Bear" && o.zone == Zone::Battlefield)
        .map(|o| o.id)
        .collect();
    assert_eq!(duplicates.len(), 1, "one duplicate on the battlefield");
    let dup = duplicates[0];
    assert_ne!(dup, bear);
    assert!(robot_artifact(&runner, dup));
    assert!(is_creature(&runner, dup));
    assert!(
        runner.state().objects[&dup]
            .card_types
            .subtypes
            .iter()
            .any(|t| t == "Bear"),
        "keeps its other types"
    );
}

#[test]
fn prototype_x8_ignores_a_creature_put_onto_the_battlefield() {
    // Control: a creature returned without being cast stays itself.
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Prototype X-8", 8, 8, PROTOTYPE_X8)
        .as_artifact_creature();
    let bear = s.add_creature_to_graveyard(P0, "Probe Bear", 2, 2).id();
    let raise = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Raise",
            false,
            "Return target creature card from your graveyard to the battlefield.",
        )
        .id();
    let mut runner = s.build();
    runner
        .cast(raise)
        .free_cast()
        .target_objects(&[bear])
        .resolve();
    answer_prompts(&mut runner);
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.pass_both_players();
        answer_prompts(&mut runner);
    }
    let on_field: Vec<ObjectId> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.name == "Probe Bear" && o.zone == Zone::Battlefield)
        .map(|o| o.id)
        .collect();
    assert_eq!(on_field.len(), 1);
    assert!(!robot_artifact(&runner, on_field[0]));
}

// ---------------------------------------------------------------------------
// "The topmost creature card in your library perpetually gets +1/+1."
// ---------------------------------------------------------------------------

const DALKOVAN_OUTRIDER: &str = "Mobilize 2\nWhenever you sacrifice a permanent, the topmost creature card in your library perpetually gets +1/+1.";

/// P0 controls Dalkovan Outrider and a Fodder creature; the library is, from
/// the top: a land, creature A, creature B. `sacrifice` decides whether P0
/// sacrifices Fodder or only draws nothing. Returns the base P/T of A and B.
fn dalkovan(sacrifice: bool) -> ((Option<i32>, Option<i32>), (Option<i32>, Option<i32>)) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Dalkovan Outrider", 3, 4, DALKOVAN_OUTRIDER);
    s.add_creature(P0, "Fodder", 1, 1);
    // Added top-first in reverse: the last one added sits on top.
    let b = s.add_creature_to_library_top(P0, "Library B", 2, 2).id();
    let a = s.add_creature_to_library_top(P0, "Library A", 1, 1).id();
    s.add_land_to_library_top(P0, "Library Land");
    let oracle = if sacrifice {
        "Sacrifice a creature."
    } else {
        "You gain 1 life."
    };
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Probe", false, oracle)
        .id();
    let mut runner = s.build();
    assert_eq!(runner.state().players[0].library[0], {
        runner
            .state()
            .objects
            .values()
            .find(|o| o.name == "Library Land")
            .unwrap()
            .id
    });
    runner.cast(spell).free_cast().resolve();
    answer_prompts(&mut runner);
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.pass_both_players();
        answer_prompts(&mut runner);
    }
    let pt = |id: ObjectId| {
        let o = &runner.state().objects[&id];
        (o.base_power, o.base_toughness)
    };
    (pt(a), pt(b))
}

#[test]
fn dalkovan_outrider_grows_only_the_topmost_creature_card() {
    // The land on top is skipped; A grows, B (below A) does not.
    assert_eq!(dalkovan(true), ((Some(2), Some(2)), (Some(2), Some(2))));
}

#[test]
fn dalkovan_outrider_needs_a_sacrifice() {
    // Control: no sacrifice, no growth.
    assert_eq!(dalkovan(false), ((Some(1), Some(1)), (Some(2), Some(2))));
}
