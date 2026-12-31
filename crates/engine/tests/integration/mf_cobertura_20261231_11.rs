//! MagicFinder coverage routine, 31/12/2026 11 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Passes priority while something is on the stack.
fn drain_stack(runner: &mut GameRunner) {
    for _ in 0..12 {
        match runner.state().waiting_for {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                act(runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
}

fn base_pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.base_power, obj.base_toughness)
}

// ---------------------------------------------------------------------------
// "This ability also triggers if this card is in your graveyard."
// ---------------------------------------------------------------------------

const SOUL_SHREDDER: &str = "Haste\nWhenever one or more other creatures die, Soul Shredder perpetually gets +1/+1. This ability also triggers if this card is in your graveyard.\nCrew 1\n{1}, Sacrifice two creatures: Return this card from your graveyard to the battlefield. Activate only as a sorcery.";

const MURDER: &str = "Destroy target creature.";

/// P0 destroys an opponent's creature while the card sits in a zone.
fn kill_with_shredder_in(zone_graveyard: bool, exile: bool) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let shredder = if exile {
        s.add_creature_to_exile(P0, "Soul Shredder", 3, 3)
            .from_oracle_text(SOUL_SHREDDER)
            .id()
    } else if zone_graveyard {
        s.add_creature_to_graveyard(P0, "Soul Shredder", 3, 3)
            .from_oracle_text(SOUL_SHREDDER)
            .id()
    } else {
        s.add_creature_from_oracle(P0, "Soul Shredder", 3, 3, SOUL_SHREDDER)
            .id()
    };
    let victim = s.add_creature(P1, "Victim", 2, 2).id();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]); 1],
    );
    let mut runner = s.build();
    runner.cast(murder).target_object(victim).resolve();
    drain_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&victim].zone,
        engine::types::zones::Zone::Graveyard
    );
    (runner, shredder)
}

#[test]
fn soul_shredder_triggers_from_the_graveyard() {
    let (runner, shredder) = kill_with_shredder_in(true, false);
    assert_eq!(
        runner.state().objects[&shredder].zone,
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(base_pt(&runner, shredder), (Some(4), Some(4)));
}

#[test]
fn soul_shredder_still_triggers_from_the_battlefield() {
    let (runner, shredder) = kill_with_shredder_in(false, false);
    assert_eq!(base_pt(&runner, shredder), (Some(4), Some(4)));
}

/// Control: exile is neither zone the ability functions from.
#[test]
fn soul_shredder_does_not_trigger_from_exile() {
    let (runner, shredder) = kill_with_shredder_in(false, true);
    assert_eq!(base_pt(&runner, shredder), (Some(3), Some(3)));
}

const PHOENIX_OF_ITERATION: &str = "Flying\nOpus — Whenever you cast an instant or sorcery spell, Phoenix of Iteration perpetually gets +1/+1. If five or more mana was spent to cast that spell, you may exile Phoenix of Iteration, then return it to the battlefield tapped under its owner's control. This ability also triggers if this card is in your graveyard.";

/// From the graveyard, a one-mana sorcery grows the card and it stays there
/// (less than five mana: no return).
#[test]
fn phoenix_of_iteration_grows_in_the_graveyard_on_a_cheap_spell() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let phoenix = s
        .add_creature_to_graveyard(P0, "Phoenix of Iteration", 2, 2)
        .from_oracle_text(PHOENIX_OF_ITERATION)
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Ponder Lite", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    s.add_card_to_library_top(P0, "Card");
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]); 1],
    );
    let mut runner = s.build();
    runner.cast(spell).resolve();
    drain_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&phoenix].zone,
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(base_pt(&runner, phoenix), (Some(3), Some(3)));
}

/// Control: a creature spell is not an instant or sorcery.
#[test]
fn phoenix_of_iteration_ignores_a_creature_spell() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let phoenix = s
        .add_creature_to_graveyard(P0, "Phoenix of Iteration", 2, 2)
        .from_oracle_text(PHOENIX_OF_ITERATION)
        .id();
    let bear = s
        .add_creature_to_hand(P0, "Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]); 1],
    );
    let mut runner = s.build();
    runner.cast(bear).resolve();
    drain_stack(&mut runner);
    assert_eq!(base_pt(&runner, phoenix), (Some(2), Some(2)));
}

/// Five mana spent: the card may leave the graveyard and come back to the
/// battlefield tapped, one counter bigger.
#[test]
fn phoenix_of_iteration_returns_from_the_graveyard_on_a_five_mana_spell() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_to_graveyard(P0, "Phoenix of Iteration", 2, 2)
        .from_oracle_text(PHOENIX_OF_ITERATION);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Big Draw", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    s.add_card_to_library_top(P0, "Card");
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]); 5],
    );
    let mut runner = s.build();
    runner.cast(spell).accept_optional().resolve();
    drain_stack(&mut runner);
    let returned = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Phoenix of Iteration")
        .expect("the card returns to the battlefield");
    let obj = &runner.state().objects[&returned];
    assert!(obj.tapped, "it returns tapped");
    assert_eq!((obj.base_power, obj.base_toughness), (Some(3), Some(3)));
}

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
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

#[test]
fn also_triggers_from_graveyard_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Soul Shredder",
            &["Haste", "Crew"],
            &["Artifact"],
            SOUL_SHREDDER
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Phoenix of Iteration",
            &["Flying"],
            &["Creature"],
            PHOENIX_OF_ITERATION
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// "[type] cards in your graveyard / hand perpetually get +N/+N"
// ---------------------------------------------------------------------------

const BLIGHTED_NIGHTMARE: &str = "When this enchantment enters, creature cards in your graveyard perpetually get +1/+1.\nBlight X, Return this enchantment to its owner's hand: Return target creature card with mana value X or less from your graveyard to the battlefield. X can't be greater than the greatest toughness among creatures you control. Activate only as a sorcery.";

/// The enters trigger edits EVERY creature card in its controller's
/// graveyard, with no target prompt. Control: a land card in the same
/// graveyard and a creature card in an opponent's graveyard stay as printed.
#[test]
fn blighted_nightmare_grows_every_creature_card_in_your_graveyard() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature_to_graveyard(P0, "Bear", 2, 2).id();
    let ogre = s.add_creature_to_graveyard(P0, "Ogre", 3, 3).id();
    let swamp = s.add_land_to_graveyard(P0, "Swamp").id();
    let theirs = s.add_creature_to_graveyard(P1, "Their Bear", 2, 2).id();
    let nightmare = s
        .add_enchantment_to_hand_from_oracle(P0, "Blighted Nightmare", BLIGHTED_NIGHTMARE)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]); 2],
    );
    let mut runner = s.build();
    runner.cast(nightmare).resolve();
    drain_stack(&mut runner);
    assert!(runner.state().stack.is_empty());
    assert_eq!(base_pt(&runner, bear), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, ogre), (Some(4), Some(4)));
    assert_eq!(base_pt(&runner, swamp), (None, None), "not a creature card");
    assert_eq!(
        base_pt(&runner, theirs),
        (Some(2), Some(2)),
        "an opponent's graveyard is not \"your graveyard\""
    );
}

const KITHKIN_BRINEFARER: &str = "Whenever a Kithkin card is put into your hand from your library, conjure a duplicate of that card into your hand.\nWhenever you attack, Kithkin creature cards in your hand perpetually get +1/+1.";

/// Attacking grows each Kithkin creature card in hand. Control: a
/// non-Kithkin creature card in the same hand and a Kithkin creature card in
/// an opponent's hand stay as printed.
#[test]
fn kithkin_brinefarer_attack_grows_kithkin_creature_cards_in_hand() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let brinefarer = s
        .add_creature_from_oracle(P0, "Kithkin Brinefarer", 3, 2, KITHKIN_BRINEFARER)
        .with_subtypes(vec!["Kithkin", "Warrior", "Bard"])
        .id();
    let kithkin = s
        .add_creature_to_hand(P0, "Kithkin Scout", 1, 1)
        .with_subtypes(vec!["Kithkin"])
        .id();
    let kithkin_two = s
        .add_creature_to_hand(P0, "Kithkin Archer", 2, 1)
        .with_subtypes(vec!["Kithkin"])
        .id();
    let elf = s
        .add_creature_to_hand(P0, "Elf Scout", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let theirs = s
        .add_creature_to_hand(P1, "Their Kithkin", 1, 1)
        .with_subtypes(vec!["Kithkin"])
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(brinefarer, engine::game::combat::AttackTarget::Player(P1))])
        .expect("attack");
    drain_stack(&mut runner);
    assert_eq!(base_pt(&runner, kithkin), (Some(2), Some(2)));
    assert_eq!(base_pt(&runner, kithkin_two), (Some(3), Some(2)));
    assert_eq!(base_pt(&runner, elf), (Some(1), Some(1)), "not a Kithkin");
    assert_eq!(
        base_pt(&runner, theirs),
        (Some(1), Some(1)),
        "an opponent's hand is not \"your hand\""
    );
}

const THOUGHTWEFTS_CALL: &str = "Choose one —\n• Seek a Kithkin card. At the beginning of the next end step, if that card is in your hand, exile it.\n• Creature cards in your hand perpetually get +1/+1.";

/// Mode two grows every creature card in hand with no target. Control: a
/// land card in the same hand stays without power and toughness.
#[test]
fn thoughtwefts_call_second_mode_grows_creature_cards_in_hand() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature_to_hand(P0, "Bear", 2, 2).id();
    let elf = s.add_creature_to_hand(P0, "Elf", 1, 1).id();
    let land = s.add_land_to_hand(P0, "Forest").id();
    let call = s
        .add_spell_to_hand_from_oracle(P0, "Thoughtweft's Call", false, THOUGHTWEFTS_CALL)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::White],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]); 1],
    );
    let mut runner = s.build();
    runner.cast(call).modes(&[1]).resolve();
    drain_stack(&mut runner);
    assert_eq!(base_pt(&runner, bear), (Some(3), Some(3)));
    assert_eq!(base_pt(&runner, elf), (Some(2), Some(2)));
    assert_eq!(
        base_pt(&runner, land),
        (None, None),
        "a land card is untouched"
    );
}

const FEED_THE_BOG: &str = "Replicate {1}{B}\nCreature cards in your graveyard perpetually get +1/+1. Then return target creature card with mana value 3 or less from your graveyard to the battlefield.";

const ELVISH_ELEGY: &str = "Mill three cards, then each creature card in your graveyard perpetually gets +1/+1. You may put an Elf or land card from among the milled cards into your hand.";

#[test]
fn perpetual_zone_population_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Kithkin Brinefarer", &[], &["Creature"], KITHKIN_BRINEFARER),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Thoughtweft's Call", &[], &["Sorcery"], THOUGHTWEFTS_CALL),
        Vec::<String>::new()
    );
    assert_eq!(
        // The Blight line is another phrase and keeps its own gap.
        gaps(
            "Blighted Nightmare",
            &[],
            &["Enchantment"],
            BLIGHTED_NIGHTMARE.lines().next().unwrap()
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Elvish Elegy", &[], &["Kindred", "Sorcery"], ELVISH_ELEGY),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Feed the Bog", &["Replicate"], &["Sorcery"], FEED_THE_BOG),
        Vec::<String>::new()
    );
}
