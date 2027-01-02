//! MagicFinder coverage routine, 01/01/2027 21 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
//!
//! - "<self> and that <noun> [each] perpetually get +N/+M" (Leaf-Leap Guide,
//!   Darigaaz's Whelp): a compound subject of the source and a demonstrative
//!   lowers to two perpetual P/T edits with the same delta. Before, the whole
//!   clause was the `perpetual_modify_pt` gap and neither creature grew.
//! - "that Dragon card" right after a seek names the sought card (the set the
//!   seek publishes), like "that card" already did.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, AdditionalCost, AdditionalCostRepeatability};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn gaps_with_keywords(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::game::coverage::card_face_gaps(&engine::types::card::CardFace {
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
    })
}

/// Answer every pending prompt with the first legal action until priority.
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

fn pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.power, obj.toughness)
}

const LEAF_LEAP_GUIDE: &str = "Vigilance\nWhenever another creature you control enters, this creature and that creature perpetually get +1/+1.\n{1}, {T}: Return another target creature you control to its owner's hand.";

#[test]
fn leaf_leap_guide_parses_without_gaps() {
    let gaps = gaps_with_keywords(
        "Leaf-Leap Guide",
        &["Vigilance"],
        &["Creature"],
        LEAF_LEAP_GUIDE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// `caster` casts a 2/2 "Grizzly Bears" with Leaf-Leap Guide (1/1) on P0's
/// battlefield. Returns the runner, the Guide and the Bears.
fn leaf_leap_guide_with(
    caster: engine::types::player::PlayerId,
) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let guide = scenario
        .add_creature_from_oracle(P0, "Leaf-Leap Guide", 1, 1, LEAF_LEAP_GUIDE)
        .with_subtypes(vec!["Frog", "Scout"])
        .id();
    let bears = scenario
        .add_creature_to_hand(caster, "Grizzly Bears", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    scenario.add_basic_land(caster, ManaColor::Green);
    scenario.add_basic_land(caster, ManaColor::Green);
    let mut runner = scenario.build();
    if caster != P0 {
        runner.state_mut().active_player = caster;
        runner.state_mut().priority_player = caster;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    }
    runner.cast(bears).commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    (runner, guide, bears)
}

/// A creature entering under P0's control: both the Guide and the newcomer
/// perpetually get +1/+1, and it is a perpetual edit (recorded on the card).
#[test]
fn leaf_leap_guide_grows_itself_and_the_newcomer() {
    let (runner, guide, bears) = leaf_leap_guide_with(P0);
    assert_eq!(runner.state().objects[&bears].zone, Zone::Battlefield);
    assert_eq!(
        (pt(&runner, guide), pt(&runner, bears)),
        ((Some(2), Some(2)), (Some(3), Some(3))),
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().objects[&guide].perpetual_mods.len(), 1);
    assert_eq!(runner.state().objects[&bears].perpetual_mods.len(), 1);
}

/// Control: a creature entering under the opponent's control does not
/// trigger — neither creature changes.
#[test]
fn leaf_leap_guide_ignores_an_opponents_creature() {
    let (runner, guide, bears) = leaf_leap_guide_with(P1);
    assert_eq!(runner.state().objects[&bears].zone, Zone::Battlefield);
    assert_eq!(pt(&runner, guide), (Some(1), Some(1)));
    assert_eq!(pt(&runner, bears), (Some(2), Some(2)));
    assert!(runner.state().objects[&guide].perpetual_mods.is_empty());
}

const DARIGAAZS_WHELP: &str = "Kicker {1}{R}\nFlying\nWhenever you draw a Dragon card, it perpetually gets +1/+1.\nWhen this creature enters, if it was kicked, seek a Dragon card. This creature and that Dragon card each perpetually get +1/+1.";

/// The compound line itself parses clean; the draw trigger ("Whenever you
/// draw a Dragon card") is a separate gap that stays.
#[test]
fn darigaazs_whelp_compound_line_has_no_perpetual_gap() {
    let gaps = gaps_with_keywords(
        "Darigaaz's Whelp",
        &["Kicker:{1}{R}", "Flying"],
        &["Creature"],
        DARIGAAZS_WHELP,
    );
    assert!(
        !gaps.iter().any(|g| g.contains("perpetual_modify_pt")),
        "gaps: {gaps:?}"
    );
}

/// Casts Darigaaz's Whelp (2/1) kicked or not, with a Dragon creature card
/// (4/4) and a non-Dragon creature card in P0's library.
fn darigaazs_whelp(kicked: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let whelp = scenario
        .add_creature_to_hand_from_oracle(P0, "Darigaaz's Whelp", 2, 1, DARIGAAZS_WHELP)
        .with_subtypes(vec!["Dragon"])
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Black],
        })
        .with_additional_cost(AdditionalCost::Kicker {
            costs: vec![AbilityCost::Mana {
                cost: ManaCost::Cost {
                    generic: 1,
                    shards: vec![ManaCostShard::Red],
                },
            }],
            repeatability: AdditionalCostRepeatability::Once,
        })
        .id();
    let dragon = scenario
        .add_creature_to_library_top(P0, "Shivan Dragon", 4, 4)
        .with_subtypes(vec!["Dragon"])
        .with_mana_cost(ManaCost::generic(6))
        .id();
    let bear = scenario
        .add_creature_to_library_top(P0, "Grizzly Bears", 2, 2)
        .id();
    for color in [
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Red,
        ManaColor::Red,
    ] {
        scenario.add_basic_land(P0, color);
    }
    let mut runner = scenario.build();
    let card = runner.state().objects[&whelp].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: whelp,
            card_id: card,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    if let WaitingFor::OptionalCostChoice { .. } = &runner.state().waiting_for {
        runner
            .act(GameAction::DecideOptionalCost {
                index: if kicked { 0 } else { 1 },
            })
            .expect("kicker choice");
    }
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    (runner, whelp, dragon, bear)
}

/// Kicked: the Dragon card is sought into the hand, and both it and the Whelp
/// perpetually get +1/+1 (the Whelp becomes 3/2, the Dragon card 5/5).
#[test]
fn darigaazs_whelp_kicked_grows_itself_and_the_sought_dragon() {
    let (runner, whelp, dragon, bear) = darigaazs_whelp(true);
    assert_eq!(runner.state().objects[&whelp].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&dragon].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Library);
    assert_eq!(pt(&runner, whelp), (Some(3), Some(2)));
    assert_eq!(base_pt(&runner, dragon), (Some(5), Some(5)));
    assert!(runner.state().objects[&bear].perpetual_mods.is_empty());
}

/// Control: not kicked — no seek, nobody grows.
#[test]
fn darigaazs_whelp_unkicked_does_nothing() {
    let (runner, whelp, dragon, _bear) = darigaazs_whelp(false);
    assert_eq!(runner.state().objects[&whelp].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&dragon].zone, Zone::Library);
    assert_eq!(pt(&runner, whelp), (Some(2), Some(1)));
    assert_eq!(base_pt(&runner, dragon), (Some(4), Some(4)));
}

// --- Mass perpetual P/T over populations in several zones ---------------

fn base_pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.base_power, obj.base_toughness)
}

const LEGION_OF_CLAY: &str = "Creatures you control have trample.\nWhenever one or more nontoken artifacts you control enter, creatures you control perpetually get +1/+1.";

#[test]
fn mass_perpetual_cards_parse_without_gaps() {
    for (name, keywords, types, oracle) in [
        (
            "Legion of Clay",
            vec![],
            vec!["Enchantment"],
            LEGION_OF_CLAY,
        ),
        (
            "Lae'zel, Primal Warrior",
            vec!["Double strike"],
            vec!["Creature"],
            LAEZEL,
        ),
        ("Arming Gala", vec![], vec!["Enchantment"], ARMING_GALA),
        (
            "Stalwart Speartail",
            vec!["Enrage"],
            vec!["Creature"],
            STALWART_SPEARTAIL,
        ),
    ] {
        let gaps = gaps_with_keywords(name, &keywords, &types, oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

/// Legion of Clay on P0's side with a Bears for each player; P0 casts
/// `entering` (an artifact when `artifact`, a plain creature otherwise).
fn legion_of_clay(artifact: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Legion of Clay", LEGION_OF_CLAY);
    let mine = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let entering = if artifact {
        scenario
            .add_artifact_to_hand_from_oracle(P0, "Brass Trinket", "{T}: You gain 1 life.")
            .with_mana_cost(ManaCost::generic(1))
            .id()
    } else {
        scenario
            .add_creature_to_hand(P0, "Elvish Mystic", 1, 1)
            .with_mana_cost(ManaCost::generic(1))
            .id()
    };
    scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    runner.cast(entering).commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    (runner, mine, theirs, entering)
}

/// A nontoken artifact enters: every creature P0 controls perpetually gets
/// +1/+1; the opponent's creature does not.
#[test]
fn legion_of_clay_grows_only_your_creatures() {
    let (runner, mine, theirs, _) = legion_of_clay(true);
    assert_eq!(base_pt(&runner, mine), (Some(3), Some(3)));
    assert_eq!(runner.state().objects[&mine].perpetual_mods.len(), 1);
    assert_eq!(base_pt(&runner, theirs), (Some(3), Some(3)));
    assert!(runner.state().objects[&theirs].perpetual_mods.is_empty());
}

/// Control: a non-artifact creature enters — no trigger, nobody grows.
#[test]
fn legion_of_clay_ignores_a_non_artifact() {
    let (runner, mine, _theirs, entering) = legion_of_clay(false);
    assert_eq!(runner.state().objects[&entering].zone, Zone::Battlefield);
    assert_eq!(base_pt(&runner, mine), (Some(2), Some(2)));
    assert!(runner.state().objects[&mine].perpetual_mods.is_empty());
}

const LAEZEL: &str = "Double strike\nWhen this creature enters or specializes, other creatures you control and creature cards in your hand perpetually get +1/+1.";

/// Lae'zel enters: the other creature P0 controls and the creature card in
/// P0's hand grow; Lae'zel herself ("other"), the land card in hand, the
/// creature card in the library and the opponent's creature do not.
#[test]
fn laezel_grows_other_creatures_and_creature_cards_in_hand() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let laezel = scenario
        .add_creature_to_hand_from_oracle(P0, "Lae'zel, Primal Warrior", 3, 6, LAEZEL)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let bears = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let in_hand = scenario
        .add_creature_to_hand(P0, "Centaur Courser", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let land_in_hand = scenario.add_land_to_hand(P0, "Forest").id();
    let in_library = scenario
        .add_creature_to_library_top(P0, "Craw Wurm", 6, 4)
        .id();
    scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    runner.cast(laezel).commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    assert_eq!(runner.state().objects[&laezel].zone, Zone::Battlefield);
    assert_eq!(base_pt(&runner, bears), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, in_hand), (Some(4), Some(4)));
    assert_eq!(base_pt(&runner, laezel), (Some(3), Some(6)));
    assert_eq!(base_pt(&runner, theirs), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, in_library), (Some(6), Some(4)));
    assert!(runner.state().objects[&land_in_hand]
        .perpetual_mods
        .is_empty());
}

const ARMING_GALA: &str = "At the beginning of your end step, creatures you control and creature cards in your hand, library, and graveyard perpetually get +1/+1.";

/// P0's end step with Arming Gala: creatures on P0's battlefield and creature
/// cards in P0's hand, library and graveyard each grow; the opponent's
/// creature and the opponent's graveyard creature card do not. Before the
/// fix the trigger cut its effect at the zone list's comma.
#[test]
fn arming_gala_grows_creatures_in_four_zones_but_not_the_opponents() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Arming Gala", ARMING_GALA);
    let bf = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let hand = scenario
        .add_creature_to_hand(P0, "Centaur Courser", 3, 3)
        .id();
    let library = scenario
        .add_creature_to_library_top(P0, "Craw Wurm", 6, 4)
        .id();
    let graveyard = scenario
        .add_creature_to_graveyard(P0, "Runeclaw Bear", 2, 2)
        .id();
    let theirs = scenario.add_creature(P1, "Hill Giant", 3, 3).id();
    let their_grave = scenario
        .add_creature_to_graveyard(P1, "Gray Ogre", 2, 2)
        .id();
    let mut runner = scenario.build();
    // Control first: nothing has grown before the end step.
    assert_eq!(base_pt(&runner, bf), (Some(2), Some(2)));
    for _ in 0..4 {
        if runner.state().phase == Phase::End {
            break;
        }
        runner.advance_to_end_step();
        if let WaitingFor::DeclareAttackers { .. } = runner.state().waiting_for {
            runner
                .act(GameAction::DeclareAttackers {
                    attacks: vec![],
                    bands: vec![],
                })
                .expect("no attack");
        }
    }
    assert_eq!(runner.state().phase, Phase::End, "reach guard");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(base_pt(&runner, bf), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, hand), (Some(4), Some(4)));
    assert_eq!(base_pt(&runner, library), (Some(7), Some(5)));
    assert_eq!(base_pt(&runner, graveyard), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, theirs), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, their_grave), (Some(2), Some(2)));
}

const STALWART_SPEARTAIL: &str = "Enrage — Whenever this creature is dealt damage, other Dinosaurs you control and Dinosaur cards in your hand and library perpetually get +1/+1.\nWhenever this creature attacks, it deals 1 damage to each creature and each planeswalker.";

/// Speartail is dealt damage: the other Dinosaur P0 controls and the Dinosaur
/// cards in P0's hand and library grow; the non-Dinosaur creature, the
/// Dinosaur in the graveyard (not named) and Speartail itself do not.
#[test]
fn stalwart_speartail_enrage_grows_other_dinosaurs() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let speartail = scenario
        .add_creature_from_oracle(P0, "Stalwart Speartail", 4, 4, STALWART_SPEARTAIL)
        .with_subtypes(vec!["Dinosaur"])
        .id();
    let other_dino = scenario
        .add_creature(P0, "Raptor Hatchling", 1, 1)
        .with_subtypes(vec!["Dinosaur"])
        .id();
    let bears = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let hand_dino = scenario
        .add_creature_to_hand(P0, "Ravenous Chupacabra Dino", 2, 2)
        .with_subtypes(vec!["Dinosaur"])
        .id();
    let library_dino = scenario
        .add_creature_to_library_top(P0, "Regisaur Alpha", 4, 4)
        .with_subtypes(vec!["Dinosaur"])
        .id();
    let grave_dino = scenario
        .add_creature_to_graveyard(P0, "Dead Dino", 3, 3)
        .with_subtypes(vec!["Dinosaur"])
        .id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let mut runner = scenario.build();
    runner
        .cast(shock)
        .free_cast()
        .target_object(speartail)
        .commit();
    runner.resolve_top();
    answer_prompts(&mut runner);
    runner.resolve_top();
    answer_prompts(&mut runner);
    assert_eq!(
        runner.state().objects[&speartail].damage_marked,
        2,
        "reach guard"
    );
    assert_eq!(base_pt(&runner, other_dino), (Some(2), Some(2)));
    assert_eq!(base_pt(&runner, hand_dino), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, library_dino), (Some(5), Some(5)));
    assert_eq!(base_pt(&runner, speartail), (Some(4), Some(4)));
    assert_eq!(base_pt(&runner, bears), (Some(2), Some(2)));
    assert_eq!(base_pt(&runner, grave_dino), (Some(3), Some(3)));
}
