//! Cartas da fila de cobertura do motor (sessão manual de 13–14/12/2026, 23h30–1h30).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

#[allow(dead_code)]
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

#[allow(dead_code)]
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
#[allow(dead_code)]
fn gaps_with_keywords(name: &str, types: &[&str], printed: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let printed: Vec<String> = printed.iter().map(|k| k.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &printed, &types, &[]);
    let mut keywords: Vec<Keyword> = printed
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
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

/// Answers every pending prompt, preferring an action that names `pick`.
#[allow(dead_code)]
fn answer_prompts_picking(runner: &mut GameRunner, pick: engine::types::identifiers::ObjectId) {
    for _ in 0..16 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let want = format!("{pick:?}");
        let action = actions
            .iter()
            .find(|a| format!("{a:?}").contains(&want))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = action else { break };
        runner.act(action).expect("answer the prompt");
    }
}

/// Makes `player` the active player with priority in the current step.
#[allow(dead_code)]
fn hand_turn_to(runner: &mut GameRunner, player: PlayerId) {
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = engine::types::game_state::WaitingFor::Priority { player };
}

#[allow(dead_code)]
fn play_land(runner: &mut GameRunner, land: engine::types::identifiers::ObjectId) {
    use engine::types::actions::GameAction;
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is playable");
    runner.advance_until_stack_empty();
}

// ---------------------------------------------------------------- Deepway Navigator

const DEEPWAY_NAVIGATOR: &str = "Flash\nWhen this creature enters, untap each other Merfolk you control.\nAs long as you attacked with three or more Merfolk this turn, Merfolk you control get +1/+0.";

/// P0 controls the Navigator, three 1/1 Merfolk and a 1/1 Goblin, and attacks
/// with `merfolk` of the Merfolk plus the Goblin. Returns (power of the
/// Navigator, which stays home, and of the Goblin) after attackers are declared.
fn deepway_navigator(merfolk: usize) -> (i32, i32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let navigator = scenario
        .add_creature_from_oracle(P0, "Deepway Navigator", 2, 2, DEEPWAY_NAVIGATOR)
        .with_subtypes(vec!["Merfolk", "Wizard"])
        .id();
    let fish: Vec<_> = (0..3)
        .map(|i| {
            scenario
                .add_creature(P0, &format!("Merfolk {i}"), 1, 1)
                .with_subtypes(vec!["Merfolk"])
                .id()
        })
        .collect();
    let goblin = scenario
        .add_creature(P0, "Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let mut attacks: Vec<_> = fish
        .iter()
        .take(merfolk)
        .map(|id| (*id, AttackTarget::Player(P1)))
        .collect();
    attacks.push((goblin, AttackTarget::Player(P1)));
    runner.declare_attackers(&attacks).expect("attack");
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    (
        state.objects[&navigator].power.unwrap_or_default(),
        state.objects[&goblin].power.unwrap_or_default(),
    )
}

#[test]
fn deepway_navigator_pumps_merfolk_after_three_merfolk_attack() {
    assert_eq!(deepway_navigator(3), (3, 1));
    assert_eq!(deepway_navigator(2), (2, 1));
}

#[test]
fn deepway_navigator_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Deepway Navigator",
            &["Creature", "Merfolk", "Wizard"],
            &["Flash"],
            DEEPWAY_NAVIGATOR
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Enchant restrictions

/// Adds an Aura with the printed Enchant keyword to P0's hand, costed {0}.
fn add_aura(scenario: &mut GameScenario, name: &str, oracle: &str) -> ObjectId {
    scenario
        .add_spell_to_hand(P0, name, false)
        .from_oracle_text_with_keywords(&["Enchant"], oracle)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .with_mana_cost(ManaCost::generic(0))
        .id()
}

/// Starts casting `aura` and returns the objects offered as its target.
fn aura_targets(runner: &mut GameRunner, aura: ObjectId) -> Vec<ObjectId> {
    assert!(
        runner.state().objects[&aura]
            .keywords
            .iter()
            .any(|k| matches!(k, Keyword::Enchant(_))),
        "the Aura must carry a parsed Enchant keyword"
    );
    let card_id = runner.state().objects[&aura].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: aura,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast the Aura");
    match &runner.state().waiting_for {
        WaitingFor::TargetSelection { target_slots, .. } => target_slots
            .iter()
            .flat_map(|s| s.legal_targets.iter())
            .filter_map(|t| match t {
                TargetRef::Object(o) => Some(*o),
                _ => None,
            })
            .collect(),
        other => panic!("expected Aura target selection, got {other:?}"),
    }
}

fn colored_creature(
    scenario: &mut GameScenario,
    player: PlayerId,
    name: &str,
    color: ManaColor,
) -> ObjectId {
    scenario
        .add_creature(player, name, 2, 2)
        .with_color(vec![color])
        .id()
}

const CALL_TO_SERVE: &str = "Enchant nonblack creature\nEnchanted creature gets +1/+2, has flying, and is an Angel in addition to its other types.";

#[test]
fn call_to_serve_enchants_only_nonblack_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let black = colored_creature(&mut scenario, P1, "Black Bear", ManaColor::Black);
    let white = colored_creature(&mut scenario, P1, "White Bear", ManaColor::White);
    let blue = colored_creature(&mut scenario, P0, "Blue Bear", ManaColor::Blue);
    let aura = add_aura(&mut scenario, "Call to Serve", CALL_TO_SERVE);
    let mut runner = scenario.build();
    let legal = aura_targets(&mut runner, aura);
    assert!(legal.contains(&white) && legal.contains(&blue), "{legal:?}");
    assert!(!legal.contains(&black), "{legal:?}");

    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(white)],
        })
        .expect("target the white creature");
    runner.advance_until_stack_empty();
    let host = &runner.state().objects[&white];
    assert_eq!((host.power, host.toughness), (Some(3), Some(4)));
    assert!(host.card_types.subtypes.iter().any(|s| s == "Angel"));
    assert!(host.has_keyword(&Keyword::Flying));
}

const WURMWEAVER_COIL: &str = "Enchant green creature\nEnchanted creature gets +6/+6.\n{G}{G}{G}, Sacrifice this Aura: Create a 6/6 green Wurm creature token.";

#[test]
fn wurmweaver_coil_enchants_only_green_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let green = colored_creature(&mut scenario, P0, "Green Bear", ManaColor::Green);
    let red = colored_creature(&mut scenario, P0, "Red Bear", ManaColor::Red);
    let other_green = colored_creature(&mut scenario, P1, "Their Green Bear", ManaColor::Green);
    let aura = add_aura(&mut scenario, "Wurmweaver Coil", WURMWEAVER_COIL);
    let mut runner = scenario.build();
    let legal = aura_targets(&mut runner, aura);
    assert!(
        legal.contains(&green) && legal.contains(&other_green),
        "{legal:?}"
    );
    assert!(!legal.contains(&red), "{legal:?}");

    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(green)],
        })
        .expect("target the green creature");
    runner.advance_until_stack_empty();
    let host = &runner.state().objects[&green];
    assert_eq!((host.power, host.toughness), (Some(8), Some(8)));
}

const MINIMUS_CONTAINMENT: &str = "Enchant nonland permanent\nEnchanted permanent is a Treasure artifact with \"{T}, Sacrifice this artifact: Add one mana of any color,\" and it loses all other abilities. (If it was a creature, it's no longer a creature.)";

#[test]
fn minimus_containment_enchants_nonland_permanents_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_creature(P1, "Bear", 2, 2).id();
    let land = scenario.add_basic_land(P1, ManaColor::Green);
    let artifact = scenario
        .add_creature(P0, "Trinket", 0, 0)
        .as_artifact()
        .id();
    let aura = add_aura(&mut scenario, "Minimus Containment", MINIMUS_CONTAINMENT);
    let mut runner = scenario.build();
    let legal = aura_targets(&mut runner, aura);
    assert!(
        legal.contains(&creature) && legal.contains(&artifact),
        "{legal:?}"
    );
    assert!(!legal.contains(&land), "{legal:?}");

    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(creature)],
        })
        .expect("target the creature");
    runner.advance_until_stack_empty();
    let host = &runner.state().objects[&creature];
    assert!(!host.card_types.core_types.contains(&CoreType::Creature));
    assert!(host.card_types.core_types.contains(&CoreType::Artifact));
    assert!(host.card_types.subtypes.iter().any(|s| s == "Treasure"));
}

const SOUL_TITHE: &str = "Enchant nonland permanent\nAt the beginning of the upkeep of enchanted permanent's controller, that player sacrifices it unless they pay {X}, where X is its mana value.";

#[test]
fn soul_tithe_enchants_nonland_and_sacrifices_unpaid() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario
        .add_creature(P1, "Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let land = scenario.add_basic_land(P1, ManaColor::Green);
    let artifact = scenario
        .add_creature(P0, "Trinket", 0, 0)
        .as_artifact()
        .id();
    let aura = add_aura(&mut scenario, "Soul Tithe", SOUL_TITHE);
    let mut runner = scenario.build();
    let legal = aura_targets(&mut runner, aura);
    assert!(
        legal.contains(&creature) && legal.contains(&artifact),
        "{legal:?}"
    );
    assert!(!legal.contains(&land), "{legal:?}");

    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(creature)],
        })
        .expect("target the creature");
    runner.advance_until_stack_empty();
    // P0's own upkeep never asks: the trigger is the HOST controller's upkeep.
    // P1 declines to pay {2} (the Bear's mana value): the Bear is sacrificed and
    // the Aura, not the Bear's controller's other permanents, follows it.
    answer_upkeep_unless(&mut runner, P1, false);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&artifact].zone, Zone::Battlefield);
}

#[test]
fn soul_tithe_keeps_the_permanent_when_paid() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario
        .add_creature(P1, "Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    scenario.add_basic_land(P1, ManaColor::Green);
    scenario.add_basic_land(P1, ManaColor::Green);
    let artifact = scenario
        .add_creature(P0, "Trinket", 0, 0)
        .as_artifact()
        .id();
    let aura = add_aura(&mut scenario, "Soul Tithe", SOUL_TITHE);
    let mut runner = scenario.build();
    let _ = aura_targets(&mut runner, aura);
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(creature)],
        })
        .expect("target the creature");
    runner.advance_until_stack_empty();
    answer_upkeep_unless(&mut runner, P1, true);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&aura].zone, Zone::Battlefield);
    let untapped_forests = runner
        .state()
        .objects
        .values()
        .filter(|o| o.name == "Forest" && o.zone == Zone::Battlefield && !o.tapped)
        .count();
    assert_eq!(untapped_forests, 0, "X = 2 was paid with both Forests");
    let _ = artifact;
}

/// Passes priority until `player`'s upkeep trigger asks for its "unless" payment,
/// answers it with `pay`, and returns once that upkeep's stack is empty.
fn answer_upkeep_unless(runner: &mut GameRunner, player: PlayerId, pay: bool) {
    for _ in 0..200 {
        let state = runner.state();
        if let WaitingFor::UnlessPayment { player: payer, .. } = &state.waiting_for {
            assert_eq!(*payer, player, "the host's controller pays");
            assert_eq!(state.phase, Phase::Upkeep);
            runner
                .act(GameAction::PayUnlessCost { pay })
                .expect("answer the unless cost");
            answer_prompts(runner);
            return;
        }
        assert!(
            !(state.active_player == player && state.phase == Phase::Draw),
            "the upkeep passed without asking for the payment"
        );
        if matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            runner.pass_both_players();
        } else {
            answer_prompts(runner);
        }
    }
    panic!("never reached {player:?}'s upkeep");
}

const GIANTS_GRASP: &str = "Enchant Giant you control\nWhen this Aura enters, gain control of target nonland permanent for as long as this Aura remains on the battlefield.";

#[test]
fn giants_grasp_enchants_only_your_giants() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let my_giant = scenario
        .add_creature(P0, "Hill Giant", 3, 3)
        .with_subtypes(vec!["Giant"])
        .id();
    let their_giant = scenario
        .add_creature(P1, "Other Giant", 3, 3)
        .with_subtypes(vec!["Giant"])
        .id();
    let my_bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let my_other_giant = scenario
        .add_creature(P0, "Stone Giant", 3, 4)
        .with_subtypes(vec!["Giant"])
        .id();
    let aura = add_aura(&mut scenario, "Giant's Grasp", GIANTS_GRASP);
    let mut runner = scenario.build();
    let mut legal = aura_targets(&mut runner, aura);
    legal.sort();
    let mut mine = vec![my_giant, my_other_giant];
    mine.sort();
    assert_eq!(legal, mine, "only P0's Giants: {legal:?}");
    assert!(!legal.contains(&their_giant) && !legal.contains(&my_bear));
}

#[test]
fn giants_grasp_steals_a_nonland_permanent_while_it_stays() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let my_giant = scenario
        .add_creature(P0, "Hill Giant", 3, 3)
        .with_subtypes(vec!["Giant"])
        .id();
    scenario
        .add_creature(P0, "Stone Giant", 3, 4)
        .with_subtypes(vec!["Giant"]);
    let their_bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let their_land = scenario.add_basic_land(P1, ManaColor::Green);
    let aura = add_aura(&mut scenario, "Giant's Grasp", GIANTS_GRASP);
    let mut runner = scenario.build();
    let _ = aura_targets(&mut runner, aura);
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(my_giant)],
        })
        .expect("target the Giant");
    runner.advance_until_stack_empty();
    // The enters trigger targets a nonland permanent: never the Forest.
    let WaitingFor::TriggerTargetSelection { target_slots, .. } = &runner.state().waiting_for
    else {
        panic!("expected the enters trigger's target prompt");
    };
    let legal: Vec<_> = target_slots
        .iter()
        .flat_map(|s| s.legal_targets.iter())
        .collect();
    assert!(legal.contains(&&TargetRef::Object(their_bear)), "{legal:?}");
    assert!(
        !legal.contains(&&TargetRef::Object(their_land)),
        "{legal:?}"
    );
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(their_bear)],
        })
        .expect("target the Bear");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&their_bear].controller, P0);

    // The Aura leaves: the control effect ends.
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), aura, Zone::Graveyard, &mut events);
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().objects[&their_bear].controller, P1);
}

// ---------------------------------------------------------------- Nevinyrral, Urborg Tyrant

const NEVINYRRAL: &str = "Hexproof from artifacts, creatures, and enchantments\nWhen Nevinyrral enters, destroy all other artifacts, creatures, and enchantments with mana value 3 or less.\nWhen Nevinyrral dies, you may exile it. If you do, put any number of target artifact, creature, and/or enchantment cards from your graveyard on top of your library in any order.";

#[test]
fn nevinyrral_has_hexproof_from_each_listed_type() {
    use engine::game::targeting::find_legal_targets;
    use engine::types::ability::{TargetFilter, TypedFilter};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nevinyrral = scenario
        .add_creature(P0, "Nevinyrral, Urborg Tyrant", 3, 6)
        .from_oracle_text_with_keywords(&["Hexproof"], NEVINYRRAL)
        .id();
    let their_creature = scenario.add_creature(P1, "Pinger", 1, 1).id();
    let their_artifact = scenario.add_creature(P1, "Rod", 0, 0).as_artifact().id();
    let their_enchantment = scenario
        .add_creature(P1, "Curse", 0, 0)
        .as_enchantment()
        .id();
    let their_instant = scenario
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let runner = scenario.build();
    let hexproof: Vec<_> = runner.state().objects[&nevinyrral]
        .keywords
        .iter()
        .filter(|k| matches!(k, Keyword::HexproofFrom(_)))
        .collect();
    assert_eq!(hexproof.len(), 3, "{hexproof:?}");
    let can_target = |source| {
        find_legal_targets(
            runner.state(),
            &TargetFilter::Typed(TypedFilter::creature()),
            P1,
            source,
        )
        .contains(&TargetRef::Object(nevinyrral))
    };
    assert!(!can_target(their_creature));
    assert!(!can_target(their_artifact));
    assert!(!can_target(their_enchantment));
    assert!(can_target(their_instant));
}

// ---------------------------------------------------------------- Shadows' Verdict

const SHADOWS_VERDICT: &str = "Exile all creatures and planeswalkers with mana value 3 or less from the battlefield and all creature and planeswalker cards with mana value 3 or less from all graveyards.";

#[test]
fn shadows_verdict_exiles_both_populations() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let small = scenario
        .add_creature(P1, "Small", 2, 2)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let big = scenario
        .add_creature(P1, "Big", 4, 4)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Walker", "Test", 3, "[+1]: You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let dead_small = scenario
        .add_creature_to_graveyard(P0, "Dead Small", 1, 1)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let dead_big = scenario
        .add_creature_to_graveyard(P1, "Dead Big", 5, 5)
        .with_mana_cost(ManaCost::generic(5))
        .id();
    let land = scenario.add_basic_land(P1, ManaColor::Green);
    let verdict = scenario
        .add_spell_to_hand_from_oracle(P0, "Shadows' Verdict", false, SHADOWS_VERDICT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(verdict).resolve();
    runner.advance_until_stack_empty();
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    assert_eq!(zone(small), Zone::Exile);
    assert_eq!(zone(walker), Zone::Exile);
    assert_eq!(zone(dead_small), Zone::Exile);
    assert_eq!(zone(big), Zone::Battlefield);
    assert_eq!(zone(dead_big), Zone::Graveyard);
    assert_eq!(zone(land), Zone::Battlefield);
}

// ---------------------------------------------------------------- +2 Mace

const PLUS_TWO_MACE: &str = "Equipped creature gets +2/+2.\nEquip {3}";

#[test]
fn plus_two_mace_gives_plus_two_plus_two() {
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let other = scenario.add_creature(P0, "Other Bear", 2, 2).id();
    let mace = scenario
        .add_artifact_from_oracle(P0, "+2 Mace", PLUS_TWO_MACE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.objects.get_mut(&mace).unwrap().attached_to = Some(AttachTarget::Object(bear));
    state.objects.get_mut(&bear).unwrap().attachments.push(mace);
    state.layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let p_t = |id: ObjectId| {
        (
            runner.state().objects[&id].power,
            runner.state().objects[&id].toughness,
        )
    };
    assert_eq!(p_t(bear), (Some(4), Some(4)));
    assert_eq!(p_t(other), (Some(2), Some(2)));
}

// ---------------------------------------------------------------- The Balrog, Durin's Bane

const THE_BALROG: &str = "This spell costs {1} less to cast for each permanent sacrificed this turn.\nHaste\nThe Balrog can't be blocked except by legendary creatures.\nWhen The Balrog dies, destroy target artifact or creature an opponent controls.";

#[test]
fn the_balrog_costs_less_for_each_permanent_any_player_sacrificed() {
    use engine::game::casting::effective_spell_cost;
    use engine::types::mana::ManaCostShard;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "My Bear", 2, 2);
    scenario.add_creature(P1, "Their Bear", 2, 2);
    let balrog = scenario
        .add_creature_to_hand_from_oracle(P0, "The Balrog, Durin's Bane", 7, 5, THE_BALROG)
        .with_mana_cost(ManaCost::Cost {
            generic: 5,
            shards: vec![ManaCostShard::Black, ManaCostShard::Red],
        })
        .id();
    let edict = scenario
        .add_spell_to_hand_from_oracle(P0, "Edict", false, "Each player sacrifices a creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let generic = |runner: &GameRunner| match effective_spell_cost(runner.state(), P0, balrog) {
        Some(ManaCost::Cost { generic, .. }) => generic,
        other => panic!("unexpected cost {other:?}"),
    };
    assert_eq!(generic(&runner), 5, "nothing sacrificed yet");
    runner.cast(edict).resolve();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(generic(&runner), 3, "one permanent from each player");
}

// ---------------------------------------------------------------- Raggadragga, Goreguts Boss

const RAGGADRAGGA: &str = "Each creature you control with a mana ability gets +2/+2.\nWhenever a creature you control with a mana ability attacks, untap it.\nWhenever you cast a spell, if at least seven mana was spent to cast it, untap target creature. It gets +7/+7 and gains trample until end of turn.";

#[test]
fn raggadragga_untaps_attackers_with_a_mana_ability() {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Raggadragga, Goreguts Boss", 5, 5, RAGGADRAGGA);
    let elf = scenario
        .add_creature_from_oracle(P0, "Mana Elf", 1, 1, "{T}: Add {G}.")
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (elf, AttackTarget::Player(P1)),
            (bear, AttackTarget::Player(P1)),
        ])
        .expect("attack");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    let state = runner.state();
    assert!(!state.objects[&elf].tapped, "the mana creature untaps");
    assert!(state.objects[&bear].tapped, "the Bear stays tapped");
    assert_eq!(state.objects[&elf].power, Some(3));
}

// ---------------------------------------------------------------- protection from a qualified type

fn protected_from(runner: &GameRunner, target: ObjectId, source: ObjectId) -> bool {
    let state = runner.state();
    engine::game::keywords::protection_prevents_from(
        state,
        &state.objects[&target],
        &state.objects[&source],
    )
}

#[test]
fn sigrid_has_protection_from_god_creatures_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sigrid = scenario
        .add_creature(P0, "Sigrid, God-Favored", 2, 2)
        .from_oracle_text_with_keywords(
            &["Flash", "First strike", "Protection"],
            "Flash\nFirst strike, protection from God creatures",
        )
        .id();
    let god = scenario
        .add_creature(P1, "Some God", 5, 5)
        .with_subtypes(vec!["God"])
        .id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let runner = scenario.build();
    assert!(protected_from(&runner, sigrid, god));
    assert!(!protected_from(&runner, sigrid, bear));
}

#[test]
fn spare_from_evil_protects_from_non_human_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Knight", 2, 2).id();
    let beast = scenario
        .add_creature(P1, "Beast", 3, 3)
        .with_subtypes(vec!["Beast"])
        .id();
    let human = scenario
        .add_creature(P1, "Villager", 1, 1)
        .with_subtypes(vec!["Human"])
        .id();
    let spare = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Spare from Evil",
            true,
            "Creatures you control gain protection from non-Human creatures until end of turn.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    assert!(!protected_from(&runner, mine, beast));
    runner.cast(spare).resolve();
    runner.advance_until_stack_empty();
    assert!(protected_from(&runner, mine, beast));
    assert!(
        !protected_from(&runner, mine, human),
        "Humans still reach it"
    );
}

#[test]
fn crypsis_protects_from_creatures_opponents_control() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Scout", 1, 1).id();
    let my_other = scenario.add_creature(P0, "Ally", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Raider", 3, 3).id();
    let crypsis = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Crypsis",
            true,
            "Target creature you control gains protection from creatures your opponents control until end of turn. Untap it.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(crypsis).target_object(mine).resolve();
    runner.advance_until_stack_empty();
    assert!(protected_from(&runner, mine, theirs));
    assert!(
        !protected_from(&runner, mine, my_other),
        "own creatures are not opponents'"
    );
    assert!(
        !protected_from(&runner, my_other, theirs),
        "only the target gains it"
    );
}

#[test]
fn devoted_caretaker_protects_from_instant_and_sorcery_spells() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let caretaker = scenario
        .add_creature_from_oracle(
            P0,
            "Devoted Caretaker",
            1,
            2,
            "{W}, {T}: Target permanent you control gains protection from instant spells and from sorcery spells until end of turn.",
        )
        .id();
    scenario.add_basic_land(P0, ManaColor::White);
    let shock = scenario
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let rite = scenario
        .add_spell_to_hand_from_oracle(P1, "Rite", false, "Rite deals 3 damage to any target.")
        .id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    let activate = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == caretaker))
        .expect("the ability is offered");
    runner.act(activate).expect("activate");
    answer_prompts_picking(&mut runner, caretaker);
    runner.advance_until_stack_empty();
    // In hand the cards are not spells yet.
    assert!(!protected_from(&runner, caretaker, shock));
    for spell in [shock, rite] {
        runner.state_mut().objects.get_mut(&spell).unwrap().zone = Zone::Stack;
        assert!(protected_from(&runner, caretaker, spell));
    }
    assert!(
        !protected_from(&runner, caretaker, bear),
        "creatures still reach it"
    );
}

// ---------------------------------------------------------------- Hadana's Climb

const HADANAS_CLIMB: &str = "At the beginning of combat on your turn, put a +1/+1 counter on target creature you control. Then if that creature has three or more +1/+1 counters on it, transform this enchantment.";

/// The same gate with a visible body: the threshold reads the targeted creature.
fn climb_draws(counters_before: u32) -> bool {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Library Card");
    scenario.add_artifact_from_oracle(
        P0,
        "Climb Probe",
        "At the beginning of combat on your turn, put a +1/+1 counter on target creature you control. Then if that creature has three or more +1/+1 counters on it, draw a card.",
    );
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let other = scenario.add_creature(P0, "Other", 2, 2).id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state
        .objects
        .get_mut(&bear)
        .unwrap()
        .counters
        .insert(CounterType::Plus1Plus1, counters_before);
    state
        .objects
        .get_mut(&other)
        .unwrap()
        .counters
        .insert(CounterType::Plus1Plus1, 5);
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    answer_prompts_picking(&mut runner, bear);
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&bear]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(counters_before + 1)
    );
    runner.state().players[0].hand.len() > hand_before
}

#[test]
fn hadanas_climb_gate_reads_the_targeted_creature() {
    assert!(climb_draws(2), "two plus the new counter is three");
    assert!(
        !climb_draws(1),
        "two counters do not pass, even with a 5-counter creature beside it"
    );
}

#[test]
fn hadanas_climb_has_no_coverage_gaps() {
    let gaps = gaps(
        "Hadana's Climb",
        &["Legendary", "Enchantment"],
        HADANAS_CLIMB,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------- Hydra Trainer

const HYDRA_TRAINER: &str = "You may exert this creature as it attacks. When you do, target creature gets +X/+X until end of turn, where X is the number of counters on permanents you control. (An exerted creature won't untap during your next untap step.)\n{2}{G}: Adapt 2. (If this creature has no +1/+1 counters on it, put two +1/+1 counters on it.)";

#[test]
fn hydra_trainer_counts_every_counter_on_your_permanents() {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let trainer = scenario
        .add_creature_from_oracle(P0, "Hydra Trainer", 3, 3, HYDRA_TRAINER)
        .id();
    let pet = scenario.add_creature(P0, "Pet", 1, 1).id();
    let relic = scenario.add_artifact_from_oracle(P0, "Relic", "").id();
    let theirs = scenario.add_creature(P1, "Their Hydra", 2, 2).id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state
        .objects
        .get_mut(&pet)
        .unwrap()
        .counters
        .insert(CounterType::Plus1Plus1, 2);
    state
        .objects
        .get_mut(&relic)
        .unwrap()
        .counters
        .insert(CounterType::Generic("charge".into()), 1);
    state
        .objects
        .get_mut(&theirs)
        .unwrap()
        .counters
        .insert(CounterType::Plus1Plus1, 4);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(trainer, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::ExertChoice { .. } => {
                runner
                    .act(GameAction::ChooseExert { exert: true })
                    .expect("exert");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            _ => answer_prompts_picking(&mut runner, pet),
        }
        runner.advance_until_stack_empty();
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    // Pet: 1/1 + two +1/+1 counters = 3/3, then +3/+3 (2 + 1 charge; the
    // opponent's four counters do not count).
    assert_eq!(runner.state().objects[&pet].power, Some(6));
    assert_eq!(runner.state().objects[&pet].toughness, Some(6));
}

// ---------------------------------------------------------------- Crimson Honor Guard

const CRIMSON_HONOR_GUARD: &str = "Trample\nAt the beginning of each player's end step, this creature deals 4 damage to that player unless they control a commander.";

/// Life of the player whose end step it is, after the trigger, when that player
/// (`mine`) or the other player (`theirs`) controls a commander.
fn crimson_end_step_life(mine: bool, theirs: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature(P1, "Crimson Honor Guard", 4, 4)
        .from_oracle_text_with_keywords(&["Trample"], CRIMSON_HONOR_GUARD);
    let my_commander = scenario.add_creature(P0, "My Commander", 2, 2).id();
    let their_commander = scenario.add_creature(P1, "Their Commander", 2, 2).id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    state.objects.get_mut(&my_commander).unwrap().is_commander = mine;
    state
        .objects
        .get_mut(&their_commander)
        .unwrap()
        .is_commander = theirs;
    let before = runner.state().players[0].life;
    runner.advance_to_combat();
    runner.declare_attackers(&[]).expect("no attack");
    runner.advance_to_end_step();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().phase, Phase::End);
    runner.state().players[0].life - before
}

#[test]
fn crimson_honor_guard_spares_a_player_who_controls_a_commander() {
    assert_eq!(crimson_end_step_life(false, false), -4);
    assert_eq!(crimson_end_step_life(true, false), 0);
    assert_eq!(
        crimson_end_step_life(false, true),
        -4,
        "the other player's commander does not spare the active player"
    );
}

// ---------------------------------------------------------------- Withercrown

const WITHERCROWN: &str = "Enchant creature\nEnchanted creature has base power 0 and has \"At the beginning of your upkeep, you lose 1 life unless you sacrifice this creature.\"";

/// Enchants P1's Bear with Withercrown; P1 answers its upkeep with `pay`.
/// Returns (Bear's zone, P1's life change, the decoy's zone).
fn withercrown_upkeep(pay: bool) -> (Zone, i32, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let decoy = scenario.add_creature(P1, "Decoy", 1, 1).id();
    let aura = add_aura(&mut scenario, "Withercrown", WITHERCROWN);
    let mut runner = scenario.build();
    let _ = aura_targets(&mut runner, aura);
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(bear)],
        })
        .expect("target the Bear");
    runner.advance_until_stack_empty();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().objects[&bear].power, Some(0), "base power 0");
    let before = runner.state().players[1].life;
    answer_upkeep_unless(&mut runner, P1, pay);
    let state = runner.state();
    (
        state.objects[&bear].zone,
        state.players[1].life - before,
        state.objects[&decoy].zone,
    )
}

#[test]
fn withercrown_costs_a_life_unless_the_creature_is_sacrificed() {
    assert_eq!(
        withercrown_upkeep(false),
        (Zone::Battlefield, -1, Zone::Battlefield)
    );
    assert_eq!(
        withercrown_upkeep(true),
        (Zone::Graveyard, 0, Zone::Battlefield),
        "paying sacrifices the enchanted creature itself, not another one"
    );
}

// ---------------------------------------------------------------- Skyfire Phoenix

const SKYFIRE_PHOENIX: &str = "Flying, haste\nWhen you cast your commander, return this card from your graveyard to the battlefield.";

fn skyfire_returns_when_casting(commander: bool) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let phoenix = scenario
        .add_creature_to_graveyard(P0, "Skyfire Phoenix", 4, 4)
        .from_oracle_text_with_keywords(&["Flying", "Haste"], SKYFIRE_PHOENIX)
        .id();
    let spell = scenario
        .add_creature_to_hand_from_oracle(P0, "Legend", 3, 3, "")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&spell)
        .unwrap()
        .is_commander = commander;
    runner.cast(spell).resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().objects[&phoenix].zone
}

#[test]
fn skyfire_phoenix_returns_when_you_cast_your_commander() {
    assert_eq!(skyfire_returns_when_casting(true), Zone::Battlefield);
    assert_eq!(skyfire_returns_when_casting(false), Zone::Graveyard);
}

// ---------------------------------------------------------------- Jon Irenicus, Shattered One

const JON_IRENICUS: &str = "At the beginning of your end step, target opponent gains control of up to one target creature you control. Put two +1/+1 counters on it and tap it. It's goaded for the rest of the game and it gains \"This creature can't be sacrificed.\" (It attacks each combat if able and attacks a player other than you if able.)\nWhenever a creature you own but don't control attacks, you draw a card.";

/// P1 attacks P0 with a creature P0 owns (`lent`) or with one P1 owns.
/// Returns how many cards P0 drew.
fn jon_draws_when_attacked_by(lent: bool) -> usize {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Jon Irenicus, Shattered One", 3, 3, JON_IRENICUS);
    scenario.add_card_to_library_top(P0, "Library Card");
    let attacker = scenario.add_creature(P1, "Borrowed", 2, 2).id();
    let mut runner = scenario.build();
    if lent {
        // CR 108.3: P0 owns it; P1 controls it.
        runner.state_mut().objects.get_mut(&attacker).unwrap().owner = P0;
    }
    hand_turn_to(&mut runner, P1);
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("attack");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().players[0].hand.len() - hand_before
}

#[test]
fn jon_irenicus_draws_when_a_creature_you_own_attacks_for_someone_else() {
    assert_eq!(
        jon_draws_when_attacked_by(false),
        0,
        "the opponent's own creature"
    );
    assert_eq!(jon_draws_when_attacked_by(true), 1);
}

// ---------------------------------------------------------------- Divine Sacrament

const DIVINE_SACRAMENT: &str = "White creatures get +1/+1.\nThreshold — White creatures get an additional +1/+1 as long as there are seven or more cards in your graveyard.";

/// (white creature power, green creature power) with `graveyard` cards in P0's graveyard.
fn divine_sacrament_powers(graveyard: usize) -> (Option<i32>, Option<i32>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Divine Sacrament", DIVINE_SACRAMENT);
    let white = colored_creature(&mut scenario, P0, "Knight", ManaColor::White);
    let green = colored_creature(&mut scenario, P0, "Bear", ManaColor::Green);
    for i in 0..graveyard {
        scenario.add_creature_to_graveyard(P0, &format!("Dead {i}"), 1, 1);
    }
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    (state.objects[&white].power, state.objects[&green].power)
}

#[test]
fn divine_sacrament_adds_the_threshold_bonus() {
    assert_eq!(divine_sacrament_powers(6), (Some(3), Some(2)));
    assert_eq!(divine_sacrament_powers(7), (Some(4), Some(2)));
}

// ---------------------------------------------------------------- Evin, Waterdeep Opportunist

const EVIN: &str = "Menace\nWard—Sacrifice a creature.\nEvin gets +2/+0 for each Treasure you control.\nWhenever one or more players sacrifice one or more creatures, you create a tapped Treasure token. This ability triggers only once each turn.";

/// Casts each of `spells` (P0's, resolved in order) and returns P0's tapped Treasures.
fn evin_treasures(spells: &[&str]) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Evin, Waterdeep Opportunist", 2, 3, EVIN);
    scenario.add_creature(P1, "Bear", 2, 2);
    scenario.add_creature(P1, "Other Bear", 2, 2);
    scenario.add_artifact_from_oracle(P1, "Trinket", "");
    let ids: Vec<ObjectId> = spells
        .iter()
        .enumerate()
        .map(|(i, text)| {
            scenario
                .add_spell_to_hand_from_oracle(P0, &format!("Edict {i}"), false, text)
                .with_mana_cost(ManaCost::generic(0))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    for id in ids {
        runner.cast(id).resolve();
        answer_prompts(&mut runner);
        runner.advance_until_stack_empty();
    }
    runner
        .state()
        .objects
        .values()
        .filter(|o| {
            o.zone == Zone::Battlefield && o.controller == P0 && o.name == "Treasure" && o.tapped
        })
        .count()
}

#[test]
fn evin_makes_one_treasure_per_turn_for_creature_sacrifices() {
    assert_eq!(
        evin_treasures(&[
            "Each opponent sacrifices a creature.",
            "Each opponent sacrifices a creature.",
        ]),
        1,
        "two sacrifices in one turn make one Treasure"
    );
    assert_eq!(
        evin_treasures(&["Each opponent sacrifices an artifact."]),
        0
    );
}
