//! Cartas da fila de cobertura do motor (sessão manual da tarde de 13/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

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

// ---------------------------------------------------------------- Humble Defector

const HUMBLE_DEFECTOR: &str = "{T}: Draw two cards. Target opponent gains control of this creature. Activate only during your turn.";

fn defector_controller(chosen: PlayerId) -> PlayerId {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    let defector = scenario
        .add_creature_from_oracle(P0, "Humble Defector", 2, 1, HUMBLE_DEFECTOR)
        .id();
    let mut runner = scenario.build();
    runner.activate(defector, 0).target_player(chosen).resolve();
    runner.advance_until_stack_empty();
    runner.state().objects[&defector].controller
}

#[test]
fn humble_defector_goes_to_the_chosen_opponent() {
    assert_eq!(defector_controller(PlayerId(2)), PlayerId(2));
    assert_eq!(defector_controller(P1), P1);
}

#[test]
fn humble_defector_has_no_coverage_gaps() {
    assert_eq!(gaps("Humble Defector", &["Creature"], HUMBLE_DEFECTOR), Vec::<String>::new());
}

// ------------------------------------------- Donate / Harmless Offering / Domineering Will

/// Casts a "<player> gains control of target permanent you control" sorcery in a
/// three-player game and returns who controls the permanent afterwards.
fn donated_to(oracle: &str, chosen: PlayerId) -> PlayerId {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe Gift", false, oracle)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[gift])
        .target_player(chosen)
        .resolve();
    runner.state().objects[&gift].controller
}

const DONATE: &str = "Target player gains control of target permanent you control.";
const HARMLESS_OFFERING: &str = "Target opponent gains control of target permanent you control.";

#[test]
fn donate_gives_the_permanent_to_the_chosen_player() {
    assert_eq!(donated_to(DONATE, PlayerId(2)), PlayerId(2));
    assert_eq!(donated_to(DONATE, P1), P1);
}

#[test]
fn harmless_offering_gives_the_permanent_to_the_chosen_opponent() {
    assert_eq!(donated_to(HARMLESS_OFFERING, PlayerId(2)), PlayerId(2));
    assert_eq!(donated_to(HARMLESS_OFFERING, P1), P1);
}

#[test]
fn donate_and_harmless_offering_have_no_coverage_gaps() {
    assert_eq!(gaps("Donate", &["Sorcery"], DONATE), Vec::<String>::new());
    assert_eq!(gaps("Harmless Offering", &["Sorcery"], HARMLESS_OFFERING), Vec::<String>::new());
}

const DOMINEERING_WILL: &str = "Target player gains control of up to three target nonattacking creatures until end of turn. Untap those creatures. They block this turn if able.";

#[test]
fn domineering_will_lends_the_creatures_to_the_chosen_player() {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P1, "Lent A", 2, 2).id();
    let b = scenario.add_creature(P1, "Lent B", 2, 2).id();
    let kept = scenario.add_creature(P1, "Kept", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Domineering Will", true, DOMINEERING_WILL)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_player(PlayerId(2))
        .target_objects(&[a, b])
        .resolve();
    let state = runner.state();
    assert_eq!(state.objects[&a].controller, PlayerId(2));
    assert_eq!(state.objects[&b].controller, PlayerId(2));
    assert_eq!(state.objects[&kept].controller, P1);
}

// ---------------------------------------------------------------- Avarice Amulet

const AVARICE_AMULET: &str = "Equipped creature gets +2/+0 and has vigilance and \"At the beginning of your upkeep, draw a card.\"\nWhenever equipped creature dies, target opponent gains control of this Equipment.\nEquip {2}";

#[test]
fn avarice_amulet_goes_to_the_chosen_opponent_when_the_creature_dies() {
    for chosen in [PlayerId(2), P1] {
        let mut scenario = GameScenario::new_n_player(3, 11);
        scenario.at_phase(Phase::PreCombatMain);
        let bearer = scenario.add_creature(P0, "Bearer", 1, 1).id();
        let amulet = scenario
            .add_artifact_from_oracle(P0, "Avarice Amulet", AVARICE_AMULET)
            .with_subtypes(vec!["Equipment"])
            .id();
        let bolt = scenario.add_bolt_to_hand(P0);
        let mut runner = scenario.build();
        engine::game::effects::attach::attach_to(runner.state_mut(), amulet, bearer);
        // The death trigger announces its "target opponent" as the Bolt resolves.
        runner
            .cast(bolt)
            .free_cast()
            .target_objects(&[bearer])
            .target_player(chosen)
            .resolve();
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&amulet].controller, chosen);
    }
}

// ---------------------------------------------------------------- Teachings of the Archaics

const TEACHINGS: &str = "If an opponent has more cards in hand than you, draw two cards. Draw three cards instead if an opponent has at least four more cards in hand than you.";

fn teachings_draws(opponent_hand: usize) -> i64 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["L1", "L2", "L3", "L4", "L5"]);
    let names: Vec<String> = (0..opponent_hand).map(|i| format!("Card {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_cards_in_hand(P1, &refs);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Teachings of the Archaics", false, TEACHINGS)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).free_cast().resolve().hand_drawn(P0)
}

#[test]
fn teachings_of_the_archaics_draws_three_with_four_more_cards() {
    assert_eq!(teachings_draws(0), 0);
    assert_eq!(teachings_draws(3), 2);
    assert_eq!(teachings_draws(4), 3);
}

#[test]
fn teachings_of_the_archaics_has_no_coverage_gaps() {
    assert_eq!(gaps("Teachings of the Archaics", &["Sorcery"], TEACHINGS), Vec::<String>::new());
}

// ---------------------------------------------------------------- Anax, Hardened in the Forge

const ANAX: &str = "Anax's power is equal to your devotion to red.\nWhenever Anax or another nontoken creature you control dies, create a 1/1 red Satyr creature token with \"This token can't block.\" If the creature had power 4 or greater, create two of those tokens instead.";

fn anax_satyrs(dying_power: i32) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Anax, Hardened in the Forge", 0, 2, ANAX);
    let victim = scenario.add_creature(P0, "Victim", dying_power, 3).id();
    let bolt = scenario.add_bolt_to_hand(P0);
    let mut runner = scenario.build();
    runner.cast(bolt).free_cast().target_objects(&[victim]).resolve();
    runner.advance_until_stack_empty();
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[id].name.contains("Satyr"))
        .count()
}

#[test]
fn anax_makes_two_satyrs_only_for_a_big_creature() {
    assert_eq!(anax_satyrs(2), 1);
    assert_eq!(anax_satyrs(4), 2);
}

#[test]
fn anax_has_no_coverage_gaps() {
    assert_eq!(gaps("Anax, Hardened in the Forge", &["Legendary", "Enchantment", "Creature", "God"], ANAX), Vec::<String>::new());
}

// ---------------------------------------------------------------- Earth Rumble Wrestlers

const EARTH_RUMBLE: &str = "Reach\nThis creature gets +1/+0 and has trample as long as you control a land creature or a land entered the battlefield under your control this turn.";

/// 0 = nothing; 1 = a land creature on the battlefield; 2 = a land played this turn.
fn wrestlers_power(case: u8) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let wrestlers = scenario
        .add_creature_from_oracle(P0, "Earth Rumble Wrestlers", 3, 4, EARTH_RUMBLE)
        .id();
    if case == 1 {
        scenario.add_creature(P0, "Dryad Arbor", 1, 1);
    }
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    if case == 1 {
        let arbor = runner
            .state()
            .battlefield
            .iter()
            .copied()
            .find(|id| runner.state().objects[id].name == "Dryad Arbor")
            .unwrap();
        let obj = runner.state_mut().objects.get_mut(&arbor).unwrap();
        obj.card_types.core_types.push(engine::types::card_type::CoreType::Land);
        obj.base_card_types = obj.card_types.clone();
    }
    if case == 2 {
        let card_id = runner.state().objects[&land].card_id;
        runner
            .act(engine::types::actions::GameAction::PlayLand { object_id: land, card_id })
            .expect("play the land");
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&wrestlers].power.unwrap_or_default()
}

#[test]
fn earth_rumble_wrestlers_pumps_with_land_creature_or_landfall() {
    assert_eq!(wrestlers_power(0), 3);
    assert_eq!(wrestlers_power(1), 4);
    assert_eq!(wrestlers_power(2), 4);
}

#[test]
fn earth_rumble_wrestlers_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Earth Rumble Wrestlers", &["Creature"], &["Reach"], EARTH_RUMBLE),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Sab-Sunen, Luxa Embodied

const SAB_SUNEN: &str = "Sab-Sunen can't attack or block unless it has an even number of counters on it. (Zero is even.)\nAt the beginning of your first main phase, put a +1/+1 counter on Sab-Sunen. Then if it has an odd number of counters on it, draw two cards.";

const SAB_SUNEN_RESTRICTION: &str = "Sab-Sunen can't attack or block unless it has an even number of counters on it.";

fn sab_sunen_can_attack(counters: u32) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sab = scenario
        .add_creature_from_oracle(P0, "Sab-Sunen, Luxa Embodied", 6, 6, SAB_SUNEN_RESTRICTION)
        .with_plus_counters(counters)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(sab, AttackTarget::Player(P1))])
        .is_ok()
        && runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|combat| combat.attackers.iter().any(|a| a.object_id == sab))
}

#[test]
fn sab_sunen_attacks_only_with_an_even_number_of_counters() {
    assert!(sab_sunen_can_attack(0));
    assert!(!sab_sunen_can_attack(1));
    assert!(sab_sunen_can_attack(2));
}

/// Cards drawn by Sab-Sunen's first-main-phase trigger, starting with `counters`.
fn sab_sunen_draws(counters: u32) -> usize {
    // The trigger fires as the scenario enters the precombat main phase.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["L1", "L2", "L3", "L4"]);
    scenario
        .add_creature_from_oracle(P0, "Sab-Sunen, Luxa Embodied", 6, 6, SAB_SUNEN)
        .with_plus_counters(counters);
    let mut runner = scenario.build();
    let before = runner.state().players[0].hand.len();
    runner.advance_to_phase(Phase::PreCombatMain);
    runner.advance_until_stack_empty();
    runner.state().players[0].hand.len() - before
}

#[test]
fn sab_sunen_draws_only_when_the_count_becomes_odd() {
    assert_eq!(sab_sunen_draws(0), 2);
    assert_eq!(sab_sunen_draws(1), 0);
}

#[test]
fn sab_sunen_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Sab-Sunen, Luxa Embodied",
            &["Legendary", "Creature", "Avatar"],
            &["Reach", "Trample", "Indestructible"],
            SAB_SUNEN
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Tangled Colony

const TANGLED_COLONY: &str = "This creature can't block.\nWhen this creature dies, create X 1/1 black Rat creature tokens with \"This token can't block,\" where X is the amount of damage dealt to it this turn.";

fn tangled_colony_rats(damage: u32, toughness: i32) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let colony = scenario
        .add_creature_from_oracle(P0, "Tangled Colony", 3, toughness, TANGLED_COLONY)
        .id();
    let burn = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Probe Burn",
            true,
            &format!("Probe Burn deals {damage} damage to target creature."),
        )
        .id();
    let mut runner = scenario.build();
    runner.cast(burn).free_cast().target_objects(&[colony]).resolve();
    runner.advance_until_stack_empty();
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[id].name.contains("Rat"))
        .count()
}

#[test]
fn tangled_colony_makes_a_rat_per_damage_dealt_to_it() {
    assert_eq!(tangled_colony_rats(3, 1), 3);
    assert_eq!(tangled_colony_rats(2, 2), 2);
}

#[test]
fn tangled_colony_has_no_coverage_gaps() {
    assert_eq!(gaps("Tangled Colony", &["Creature"], TANGLED_COLONY), Vec::<String>::new());
}

// ---------------------------------------------------------------- Crown of Gondor

const CROWN_OF_GONDOR: &str = "Equipped creature gets +1/+1 for each creature you control.\nWhen a legendary creature you control enters, if there is no monarch, you become the monarch.\nEquip {4}. This ability costs {3} less to activate if you're the monarch.";

/// Tries to equip the Crown with exactly one colorless mana in pool.
fn crown_equips_for_one(monarch: bool) -> bool {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bearer = scenario.add_creature(P0, "Bearer", 2, 2).id();
    let crown = scenario
        .add_artifact_from_oracle(P0, "Crown of Gondor", CROWN_OF_GONDOR)
        .with_subtypes(vec!["Equipment"])
        .id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Colorless, engine::types::identifiers::ObjectId(0), false, vec![])],
    );
    let mut runner = scenario.build();
    if monarch {
        runner.state_mut().monarch = Some(P0);
    }
    let equip = runner.state().objects[&crown]
        .abilities
        .iter()
        .position(|a| format!("{:?}", a.ability_tag).contains("Equip"))
        .expect("the Crown has an equip ability");
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let announced = runner.act(GameAction::ActivateAbility {
        source_id: crown,
        ability_index: equip,
        payment_mode: engine::types::game_state::CastPaymentMode::Auto,
    });
    if announced.is_err() {
        return false;
    }
    for _ in 0..8 {
        let step = match runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(bearer)),
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            _ => break,
        };
        if runner.act(step).is_err() {
            return false;
        }
    }
    runner.advance_until_stack_empty();
    runner.state().objects[&crown].attached_to.is_some()
}

#[test]
fn crown_of_gondor_equips_cheaper_for_the_monarch() {
    assert!(crown_equips_for_one(true));
    assert!(!crown_equips_for_one(false));
}

#[test]
fn crown_of_gondor_has_no_coverage_gaps() {
    assert_eq!(gaps("Crown of Gondor", &["Legendary", "Artifact", "Equipment"], CROWN_OF_GONDOR), Vec::<String>::new());
}

// ---------------------------------------------------------------- Strata Scythe

const STRATA_SCYTHE: &str = "Imprint — When this Equipment enters, search your library for a land card, exile it, then shuffle.\nEquipped creature gets +1/+1 for each land on the battlefield with the same name as the exiled card.\nEquip {3}";

/// Answers prompts, picking a non-empty card selection when one is offered (the search).
fn answer_prompts_picking_cards(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::SelectCards { cards } if !cards.is_empty()))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer the prompt");
    }
}

/// Casts the Scythe with `imprinted` as the only land in the library, equips it to a
/// 2/2 and returns that creature's power. Two Forests and one Island are on the battlefield.
fn strata_scythe_bonus(imprinted: &str) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_land_to_library_top(P0, imprinted);
    scenario.with_library_top(P0, &["Filler"]);
    let bearer = scenario.add_creature(P0, "Bearer", 2, 2).id();
    scenario.add_land_from_oracle(P0, "Forest", "");
    scenario.add_land_from_oracle(P0, "Forest", "");
    scenario.add_land_from_oracle(P0, "Island", "");
    let scythe = scenario
        .add_artifact_to_hand_from_oracle(P0, "Strata Scythe", STRATA_SCYTHE)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    runner.cast(scythe).free_cast().commit();
    for _ in 0..4 {
        runner.advance_until_stack_empty();
        answer_prompts_picking_cards(&mut runner);
    }
    engine::game::effects::attach::attach_to(runner.state_mut(), scythe, bearer);
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&bearer].power.unwrap_or_default() - 2
}

#[test]
fn strata_scythe_counts_lands_named_like_the_exiled_card() {
    assert_eq!(strata_scythe_bonus("Forest"), 2);
    assert_eq!(strata_scythe_bonus("Island"), 1);
}

#[test]
fn strata_scythe_has_no_coverage_gaps() {
    assert_eq!(gaps("Strata Scythe", &["Artifact", "Equipment"], STRATA_SCYTHE), Vec::<String>::new());
}

// ---------------------------------------------------------- Shatterskull Charger

const SHATTERSKULL_RETURN: &str = "At the beginning of your end step, if this creature doesn't have a +1/+1 counter on it, return it to its owner's hand.";

/// Runs P0's end step with the Charger carrying `counters` +1/+1 counters;
/// returns whether it went back to hand.
fn shatterskull_returns(counters: u32) -> bool {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    let charger = scenario
        .add_creature_from_oracle(P0, "Shatterskull Charger", 4, 4, SHATTERSKULL_RETURN)
        .id();
    scenario.with_counter(charger, CounterType::Plus1Plus1, counters);
    let mut runner = scenario.build();
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().objects[&charger].zone == engine::types::zones::Zone::Hand
}

#[test]
fn shatterskull_charger_returns_only_without_a_counter() {
    assert!(shatterskull_returns(0));
    assert!(!shatterskull_returns(1));
}

#[test]
fn shatterskull_charger_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Shatterskull Charger",
            &["Creature", "Elemental"],
            &["Kicker", "Trample", "Haste"],
            "Kicker {2}\nTrample, haste\nIf this creature was kicked, it enters with a +1/+1 counter on it.\nAt the beginning of your end step, if this creature doesn't have a +1/+1 counter on it, return it to its owner's hand."
        ),
        Vec::<String>::new()
    );
}

// --------------------------------------------------------------- Gatewatch Beacon

const GATEWATCH_MOVE: &str = "Whenever a planeswalker you control enters, if this artifact has loyalty counters on it, you may move a loyalty counter from this artifact onto that planeswalker.";

/// The Beacon holds `beacon` loyalty counters when a 3-loyalty planeswalker enters;
/// returns (beacon counters, planeswalker loyalty) afterwards.
fn gatewatch_beacon(beacon: u32) -> (u32, u32) {
    use engine::types::actions::GameAction;
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lamp = scenario
        .add_artifact_from_oracle(P0, "Gatewatch Beacon", GATEWATCH_MOVE)
        .id();
    scenario.with_counter(lamp, CounterType::Loyalty, beacon);
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Walker", "Gideon", 3, "+1: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    engine::game::zones::move_to_zone(runner.state_mut(), walker, engine::types::zones::Zone::Hand, &mut Vec::new());
    // A planeswalker built from rules text alone has no printed loyalty: give it 3
    // so it enters with three loyalty counters (CR 306.5b).
    runner.state_mut().objects.get_mut(&walker).unwrap().printed_loyalty =
        Some(engine::types::card::PrintedLoyalty::Fixed(3));
    runner.cast(walker).free_cast().commit();
    for _ in 0..8 {
        runner.advance_until_stack_empty();
        if format!("{:?}", runner.state().waiting_for).starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // Accept the "you may"; otherwise answer the first offered choice.
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true, .. }))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer");
    }
    (
        runner.state().objects[&lamp].counters.get(&CounterType::Loyalty).copied().unwrap_or(0),
        runner.state().objects[&walker].loyalty.unwrap_or(0),
    )
}

#[test]
fn gatewatch_beacon_moves_a_loyalty_counter_onto_the_new_planeswalker() {
    assert_eq!(gatewatch_beacon(3), (2, 4));
    // Control: an empty Beacon gives nothing.
    assert_eq!(gatewatch_beacon(0), (0, 3));
}

#[test]
fn gatewatch_beacon_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Gatewatch Beacon",
            &["Artifact"],
            "This artifact enters with three loyalty counters on it.\n{T}: Add {W}.\nWhenever a planeswalker you control enters, if this artifact has loyalty counters on it, you may move a loyalty counter from this artifact onto that planeswalker."
        ),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------------ Polis Crusher

const POLIS_CRUSHER_HIT: &str = "Whenever this creature deals combat damage to a player, if this creature is monstrous, destroy target enchantment that player controls.";

/// The Crusher (monstrous or not) hits P1, who controls an enchantment; returns
/// whether that enchantment was destroyed.
fn polis_crusher_destroys(monstrous: bool) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    let crusher = scenario
        .add_creature_from_oracle(P0, "Polis Crusher", 4, 4, POLIS_CRUSHER_HIT)
        .id();
    let aura = scenario
        .add_enchantment_from_oracle(P1, "Glorious Anthem", "Creatures you control get +1/+1.")
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&crusher).unwrap().monstrous = monstrous;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(crusher, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..10 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            if runner.state().players[1].life < 20 {
                break;
            }
            runner.pass_both_players();
        } else {
            runner.resolve_top();
        }
    }
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[1].life, 16, "the Crusher connected");
    runner.state().objects[&aura].zone == engine::types::zones::Zone::Graveyard
}

#[test]
fn polis_crusher_destroys_an_enchantment_only_when_monstrous() {
    assert!(polis_crusher_destroys(true));
    assert!(!polis_crusher_destroys(false));
}

#[test]
fn polis_crusher_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Polis Crusher",
            &["Creature", "Cyclops"],
            &["Trample", "Protection"],
            "Trample, protection from enchantments\n{4}{R}{G}: Monstrosity 3. (If this creature isn't monstrous, put three +1/+1 counters on it and it becomes monstrous.)\nWhenever this creature deals combat damage to a player, if this creature is monstrous, destroy target enchantment that player controls."
        ),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------- Kami of Transience

const KAMI_RETURN: &str = "At the beginning of each end step, if an enchantment was put into your graveyard from the battlefield this turn, you may return this card from your graveyard to your hand.";

/// The Kami waits in P0's graveyard; P0 destroys an enchantment owned by
/// `owner`, then the end step comes. Returns whether the Kami went to hand.
fn kami_returns(owner: PlayerId) -> bool {
    use engine::types::actions::GameAction;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    let kami = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Kami of Transience", 2, 2);
        b.from_oracle_text(KAMI_RETURN);
        b.id()
    };
    let anthem = scenario
        .add_enchantment_from_oracle(owner, "Glorious Anthem", "Creatures you control get +1/+1.")
        .id();
    let shatter = scenario
        .add_spell_to_hand_from_oracle(P0, "Erase", true, "Destroy target enchantment.")
        .id();
    let mut runner = scenario.build();
    runner.cast(shatter).free_cast().target_object(anthem).commit();
    runner.advance_until_stack_empty();
    runner.pass_both_players();
    for _ in 0..8 {
        runner.advance_until_stack_empty();
        if format!("{:?}", runner.state().waiting_for).starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true, .. }))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer");
    }
    assert_eq!(
        runner.state().objects[&anthem].zone,
        engine::types::zones::Zone::Graveyard
    );
    runner.state().objects[&kami].zone == engine::types::zones::Zone::Hand
}

#[test]
fn kami_of_transience_returns_after_your_enchantment_dies() {
    assert!(kami_returns(P0));
    // Control: the destroyed enchantment went to the opponent's graveyard.
    assert!(!kami_returns(P1));
}

#[test]
fn kami_of_transience_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Kami of Transience",
            &["Creature", "Spirit"],
            &["Trample"],
            "Trample\nWhenever you cast an enchantment spell, put a +1/+1 counter on this creature.\nAt the beginning of each end step, if an enchantment was put into your graveyard from the battlefield this turn, you may return this card from your graveyard to your hand."
        ),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------------ Tax Collector

const TAX_COLLECTOR: &str = "When this creature enters, choose one —\n• Tax — Until your next turn, spells your opponents cast cost {1} more to cast.\n• Arrest — Detain target creature an opponent controls. (Until your next turn, that creature can't attack or block and its activated abilities can't be activated.)";

/// Mana value of the 2-mana spells each player would pay after the Collector
/// (choosing Tax) entered and then died: (P0's, P1's).
fn tax_collector_costs(choose_tax: bool) -> (u32, u32) {
    use engine::types::actions::GameAction;
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let collector = scenario
        .add_creature_to_hand_from_oracle(P0, "Tax Collector", 3, 2, TAX_COLLECTOR)
        .id();
    scenario.add_creature(P1, "Target", 2, 2);
    let mine = scenario
        .add_spell_to_hand_from_oracle(P0, "Mine", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let theirs = scenario
        .add_spell_to_hand_from_oracle(P1, "Theirs", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = scenario.build();
    runner.cast(collector).free_cast().commit();
    for _ in 0..8 {
        runner.advance_until_stack_empty();
        if format!("{:?}", runner.state().waiting_for).starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let wanted = if choose_tax { vec![0] } else { vec![1] };
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::SelectModes { indices } if *indices == wanted))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer");
    }
    // The tax outlives the Collector (CR 611.2a).
    engine::game::zones::move_to_zone(
        runner.state_mut(),
        collector,
        engine::types::zones::Zone::Graveyard,
        &mut Vec::new(),
    );
    let cost = |player, spell| {
        engine::game::casting::effective_spell_cost(runner.state(), player, spell)
            .expect("castable")
            .mana_value()
    };
    (cost(P0, mine), cost(P1, theirs))
}

#[test]
fn tax_collector_taxes_only_the_opponents_spells() {
    assert_eq!(tax_collector_costs(true), (2, 3));
    // Control: the Arrest mode leaves costs alone.
    assert_eq!(tax_collector_costs(false), (2, 2));
}

#[test]
fn tax_collector_has_no_coverage_gaps() {
    assert_eq!(gaps("Tax Collector", &["Creature", "Human", "Advisor"], TAX_COLLECTOR), Vec::<String>::new());
}

// ---------------------------------------------------------------- Druidic Satchel

const DRUIDIC_SATCHEL: &str = "{2}, {T}: Reveal the top card of your library. If it's a creature card, create a 1/1 green Saproling creature token. If it's a land card, put that card onto the battlefield under your control. If it's a noncreature, nonland card, you gain 2 life.";

/// Activates the Satchel over a library topped by `top` ("creature", "land" or
/// "spell"); returns (P0 life, new permanents, whether the revealed card is on
/// the battlefield).
fn druidic_satchel(top: &str) -> (i32, usize, bool) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let card = if top == "land" {
        scenario.add_land_to_library_top(P0, "Forest").id()
    } else {
        scenario.add_card_to_library_top(P0, "Top Card")
    };
    let satchel = scenario
        .add_artifact_from_oracle(P0, "Druidic Satchel", DRUIDIC_SATCHEL)
        .id();
    scenario.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Colorless, engine::types::identifiers::ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    {
        use engine::types::card_type::CoreType;
        let obj = runner.state_mut().objects.get_mut(&card).unwrap();
        match top {
            "creature" => obj.card_types.core_types = vec![CoreType::Creature],
            "spell" => obj.card_types.core_types = vec![CoreType::Sorcery],
            _ => {}
        }
        obj.base_card_types = obj.card_types.clone();
    }
    let before = runner.state().battlefield.len();
    runner.activate(satchel, 0).resolve();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    (
        runner.state().players[0].life,
        runner.state().battlefield.len() - before,
        runner.state().objects[&card].zone == engine::types::zones::Zone::Battlefield,
    )
}

#[test]
fn druidic_satchel_gains_life_only_off_a_noncreature_nonland_card() {
    assert_eq!(druidic_satchel("spell"), (22, 0, false));
    // Controls: a creature makes a Saproling; a land is itself put onto the
    // battlefield (it named the Saproling of an earlier branch before).
    assert_eq!(druidic_satchel("creature"), (20, 1, false));
    assert_eq!(druidic_satchel("land"), (20, 1, true));
}


#[test]
fn druidic_satchel_has_no_coverage_gaps() {
    assert_eq!(gaps("Druidic Satchel", &["Artifact"], DRUIDIC_SATCHEL), Vec::<String>::new());
}

// ---------------------------------------------------------------- Sentinel's Mark

const SENTINELS_MARK: &str = "Flash\nEnchant creature\nEnchanted creature gets +1/+2 and has vigilance.\nAddendum — When this Aura enters, if you cast it during your main phase, enchanted creature gains lifelink until end of turn.";

/// Flashes the Mark onto a 2/2 during `phase`; returns (toughness, lifelink).
fn sentinels_mark(phase: Phase) -> (i32, bool) {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    let host = scenario.add_creature(P0, "Mark Host", 2, 2).id();
    let aura = scenario
        .add_spell_to_hand(P0, "Sentinel's Mark", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["flash", "enchant"], SENTINELS_MARK)
        .id();
    let mut runner = scenario.build();
    runner.cast(aura).free_cast().target_object(host).resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let obj = &runner.state().objects[&host];
    (obj.toughness.unwrap_or_default(), obj.has_keyword(&Keyword::Lifelink))
}

#[test]
fn sentinels_mark_gives_lifelink_only_when_cast_in_a_main_phase() {
    assert_eq!(sentinels_mark(Phase::PreCombatMain), (4, true));
    // Control: flashed in during combat — the Aura still attaches, no lifelink.
    assert_eq!(sentinels_mark(Phase::BeginCombat), (4, false));
}

#[test]
fn sentinels_mark_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Sentinel's Mark", &["Enchantment", "Aura"], &["Flash", "Enchant"], SENTINELS_MARK),
        Vec::<String>::new()
    );
}

// --------------------------------------------- Salt Road Ambushers / Trail of Mystery

const SALT_ROAD_AMBUSHERS: &str = "Whenever another permanent you control is turned face up, if it's a creature, put two +1/+1 counters on it.";
const TRAIL_OF_MYSTERY: &str = "Whenever a permanent you control is turned face up, if it's a creature, it gets +2/+2 until end of turn.";

/// Plays a 3/3 Morph {0} creature face down and turns it face up with `watcher`
/// on the battlefield; returns its power afterwards.
fn turned_face_up_power(watcher_name: &str, watcher: &str, watcher_is_creature: bool) -> i32 {
    use engine::types::actions::GameAction;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if watcher_is_creature {
        scenario.add_creature_from_oracle(P0, watcher_name, 2, 1, watcher);
    } else {
        scenario.add_enchantment_from_oracle(P0, watcher_name, watcher);
    }
    let morph = scenario
        .add_creature_to_hand_from_oracle(P0, "Hidden Brute", 3, 3, "Morph {0}")
        .id();
    let mut runner = scenario.build();
    for _ in 0..3 {
        runner
            .state_mut()
            .players[0]
            .mana_pool
            .add(ManaUnit::new(ManaType::Colorless, engine::types::identifiers::ObjectId(0), false, vec![]));
    }
    let card_id = runner.state().objects[&morph].card_id;
    runner
        .act(GameAction::PlayFaceDown { object_id: morph, card_id })
        .expect("cast face down");
    runner.advance_until_stack_empty();
    assert!(runner.state().objects[&morph].face_down);
    runner
        .act(GameAction::TurnFaceUp { object_id: morph, x: 0 })
        .expect("turn face up");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&morph].power.unwrap_or_default()
}

#[test]
fn salt_road_ambushers_and_trail_of_mystery_grow_the_creature_turned_face_up() {
    assert_eq!(turned_face_up_power("Salt Road Ambushers", SALT_ROAD_AMBUSHERS, true), 5);
    assert_eq!(turned_face_up_power("Trail of Mystery", TRAIL_OF_MYSTERY, false), 5);
    // Control: nothing watching, the 3/3 stays a 3/3.
    assert_eq!(turned_face_up_power("Bystander", "Vigilance", true), 3);
}

#[test]
fn salt_road_ambushers_and_trail_of_mystery_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Salt Road Ambushers",
            &["Creature", "Human", "Warrior"],
            "Whenever another permanent you control is turned face up, if it's a creature, put two +1/+1 counters on it.\nMegamorph {3}{G}{G} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its megamorph cost and put a +1/+1 counter on it.)"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Trail of Mystery",
            &["Enchantment"],
            "Whenever a face-down creature you control enters, you may search your library for a basic land card, reveal it, put it into your hand, then shuffle.\nWhenever a permanent you control is turned face up, if it's a creature, it gets +2/+2 until end of turn."
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Tangled Skyline

const TANGLED_SKYLINE: &str = "When this enchantment enters, you gain 5 life and incubate 5. (Create an Incubator token with five +1/+1 counters on it and \"{2}: Transform this token.\" It transforms into a 0/0 Phyrexian artifact creature.)\nPhyrexians you control have reach.";

#[test]
fn tangled_skyline_gains_life_and_incubates() {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let skyline = scenario
        .add_spell_to_hand(P0, "Tangled Skyline", false)
        .as_enchantment()
        .from_oracle_text(TANGLED_SKYLINE)
        .id();
    let mut runner = scenario.build();
    let before: Vec<_> = runner.state().battlefield.iter().copied().collect();
    runner.cast(skyline).free_cast().resolve();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].life, 25);
    let incubators: Vec<_> = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| !before.contains(id) && **id != skyline)
        .map(|id| &runner.state().objects[id])
        .collect();
    assert_eq!(incubators.len(), 1, "one Incubator token");
    assert_eq!(
        incubators[0].counters.get(&CounterType::Plus1Plus1).copied(),
        Some(5)
    );
}

#[test]
fn tangled_skyline_has_no_coverage_gaps() {
    assert_eq!(gaps("Tangled Skyline", &["Enchantment"], TANGLED_SKYLINE), Vec::<String>::new());
}

// ----------------------------------------- First Response / Paladin of Atonement

const FIRST_RESPONSE: &str = "At the beginning of each upkeep, if you lost life last turn, create a 1/1 white Soldier creature token.";
const PALADIN_OF_ATONEMENT: &str = "At the beginning of each upkeep, if you lost life last turn, put a +1/+1 counter on this creature.\nWhen this creature dies, you gain life equal to its toughness.";

/// Runs P0's upkeep with P0 (or P1) having lost life last turn; returns
/// (P0's permanents gained, the Paladin's power).
fn lost_life_last_turn(loser: PlayerId) -> (usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    scenario.add_enchantment_from_oracle(P0, "First Response", FIRST_RESPONSE);
    let paladin = scenario
        .add_creature_from_oracle(P0, "Paladin of Atonement", 1, 1, PALADIN_OF_ATONEMENT)
        .id();
    let mut runner = scenario.build();
    let i = if loser == P0 { 0 } else { 1 };
    runner.state_mut().players[i].life_lost_last_turn = 3;
    let before = runner.state().battlefield.len();
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    engine::game::layers::evaluate_layers(runner.state_mut());
    (
        runner.state().battlefield.len() - before,
        runner.state().objects[&paladin].power.unwrap_or_default(),
    )
}

#[test]
fn first_response_and_paladin_trigger_only_after_you_lost_life() {
    assert_eq!(lost_life_last_turn(P0), (1, 2));
    // Control: only the opponent lost life.
    assert_eq!(lost_life_last_turn(P1), (0, 1));
}

#[test]
fn first_response_and_paladin_have_no_coverage_gaps() {
    assert_eq!(gaps("First Response", &["Enchantment"], FIRST_RESPONSE), Vec::<String>::new());
    assert_eq!(
        gaps("Paladin of Atonement", &["Creature", "Human", "Knight"], PALADIN_OF_ATONEMENT),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------------- Titan Hunter

const TITAN_HUNTER: &str = "At the beginning of each player's end step, if no creatures died this turn, this creature deals 4 damage to that player.\n{1}{B}, Sacrifice a creature: You gain 4 life.";

/// P0's own end step with Titan Hunter out ("each player's end step" includes
/// its controller); `death` kills a creature earlier in the turn. Returns P0's life.
fn titan_hunter(death: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    scenario.add_creature_from_oracle(P0, "Titan Hunter", 4, 4, TITAN_HUNTER);
    let victim = scenario.add_creature(P1, "Victim", 1, 1).id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Zap", true, "Zap deals 1 damage to any target.")
        .id();
    let mut runner = scenario.build();
    if death {
        runner.cast(bolt).free_cast().target_object(victim).resolve();
        runner.advance_until_stack_empty();
    }
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().players[0].life
}

#[test]
fn titan_hunter_hits_only_when_no_creature_died() {
    assert_eq!(titan_hunter(false), 16);
    // Control: a creature died this turn.
    assert_eq!(titan_hunter(true), 20);
}

#[test]
fn titan_hunter_has_no_coverage_gaps() {
    assert_eq!(gaps("Titan Hunter", &["Creature", "Human", "Wizard"], TITAN_HUNTER), Vec::<String>::new());
}

// ------------------------------------------------------------ Guardian of the Ages

const GUARDIAN_OF_THE_AGES: &str = "Defender (This creature can't attack.)\nWhen a creature attacks you or a planeswalker you control, if this creature has defender, it loses defender and gains trample.";

/// P1 attacks P0, who controls the Guardian (with or without defender); returns
/// (Guardian has defender, Guardian has trample, the attacker has trample).
fn guardian_of_the_ages(has_defender: bool) -> (bool, bool, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let guardian = {
        let mut b = scenario.add_creature_from_oracle(
            P0,
            "Guardian of the Ages",
            7,
            7,
            "When a creature attacks you or a planeswalker you control, if this creature has defender, it loses defender and gains trample.",
        );
        if has_defender {
            b.with_keyword(Keyword::Defender);
        }
        b.id()
    };
    let attacker = scenario.add_creature(P1, "Raider", 2, 2).id();
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("attack");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let g = &runner.state().objects[&guardian];
    (
        g.has_keyword(&Keyword::Defender),
        g.has_keyword(&Keyword::Trample),
        runner.state().objects[&attacker].has_keyword(&Keyword::Trample),
    )
}

#[test]
fn guardian_of_the_ages_wakes_itself_when_attacked() {
    assert_eq!(guardian_of_the_ages(true), (false, true, false));
    // Control: already without defender, nothing triggers.
    assert_eq!(guardian_of_the_ages(false), (false, false, false));
}

#[test]
fn guardian_of_the_ages_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Guardian of the Ages", &["Artifact", "Creature", "Golem"], &["Defender"], GUARDIAN_OF_THE_AGES),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Warchanter Skald

const WARCHANTER_SKALD: &str = "Whenever this creature becomes tapped, if it's enchanted or equipped, create a 2/1 red Dwarf Berserker creature token.";

/// The Skald attacks (becoming tapped), equipped or not; returns the number of
/// new permanents P0 got.
fn warchanter_skald_tokens(equipped: bool) -> usize {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let skald = scenario
        .add_creature_from_oracle(P0, "Warchanter Skald", 2, 2, WARCHANTER_SKALD)
        .id();
    let gear = scenario
        .add_artifact_from_oracle(P0, "Plain Gear", "Equip {1}")
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    if equipped {
        engine::game::effects::attach::attach_to(runner.state_mut(), gear, skald);
    }
    let before = runner.state().battlefield.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(skald, AttackTarget::Player(P1))])
        .expect("attack");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().battlefield.len() - before
}

#[test]
fn warchanter_skald_makes_a_dwarf_only_when_suited_up() {
    assert_eq!(warchanter_skald_tokens(true), 1);
    // Control: bare Skald.
    assert_eq!(warchanter_skald_tokens(false), 0);
}

#[test]
fn warchanter_skald_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Warchanter Skald", &["Creature", "Dwarf", "Cleric"], WARCHANTER_SKALD),
        Vec::<String>::new()
    );
}

// ------------------------- Malicious Malfunction / Malicious Eclipse (die → exile)

const MALICIOUS_ECLIPSE: &str = "All creatures get -2/-2 until end of turn. If a creature an opponent controls would die this turn, exile it instead.";
const MALICIOUS_MALFUNCTION: &str = "All creatures get -2/-2 until end of turn. If a creature would die this turn, exile it instead.";

/// Casts the sweeper over a 2/2 of each player; returns where each one went
/// (P0's, P1's), and where a 1/1 that P1 puts onto the battlefield afterwards
/// and that then dies this turn ends up.
fn die_exile_sweep(oracle: &str) -> (engine::types::zones::Zone, engine::types::zones::Zone, engine::types::zones::Zone) {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Theirs", 2, 2).id();
    let late = scenario.add_creature(P1, "Latecomer", 3, 3).id();
    let sweep = scenario
        .add_spell_to_hand_from_oracle(P0, "Sweep", false, oracle)
        .id();
    let zap = scenario
        .add_spell_to_hand_from_oracle(P0, "Zap", true, "Zap deals 3 damage to any target.")
        .id();
    let mut runner = scenario.build();
    // The 3/3 is not hit by the -2/-2 (it "arrives" afterwards): park it in exile
    // and bring it back after the sweep resolves.
    engine::game::zones::move_to_zone(runner.state_mut(), late, Zone::Exile, &mut Vec::new());
    runner.cast(sweep).free_cast().resolve();
    runner.advance_until_stack_empty();
    engine::game::zones::move_to_zone(runner.state_mut(), late, Zone::Battlefield, &mut Vec::new());
    runner.cast(zap).free_cast().target_object(late).resolve();
    runner.advance_until_stack_empty();
    let zone = |id| runner.state().objects[&id].zone;
    (zone(mine), zone(theirs), zone(late))
}

#[test]
fn malicious_eclipse_exiles_only_the_opponents_creatures() {
    use engine::types::zones::Zone;
    assert_eq!(
        die_exile_sweep(MALICIOUS_ECLIPSE),
        (Zone::Graveyard, Zone::Exile, Zone::Exile)
    );
}

#[test]
fn malicious_malfunction_exiles_every_creature_that_dies_this_turn() {
    use engine::types::zones::Zone;
    assert_eq!(
        die_exile_sweep(MALICIOUS_MALFUNCTION),
        (Zone::Exile, Zone::Exile, Zone::Exile)
    );
}

#[test]
fn die_exile_sweepers_have_no_coverage_gaps() {
    assert_eq!(gaps("Malicious Eclipse", &["Sorcery"], MALICIOUS_ECLIPSE), Vec::<String>::new());
    assert_eq!(gaps("Malicious Malfunction", &["Sorcery"], MALICIOUS_MALFUNCTION), Vec::<String>::new());
    assert_eq!(
        gaps(
            "Flaying Tendrils",
            &["Sorcery"],
            "Devoid (This card has no color.)\nAll creatures get -2/-2 until end of turn. If a creature would die this turn, exile it instead."
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Cry of the Carnarium",
            &["Sorcery"],
            "All creatures get -2/-2 until end of turn. Exile all creature cards in all graveyards that were put there from the battlefield this turn. If a creature would die this turn, exile it instead."
        ),
        Vec::<String>::new()
    );
}

// ------------------------------------------------- Hallowed Moonlight / Mistcaller

const HALLOWED_MOONLIGHT: &str = "Until end of turn, if a creature would enter and it wasn't cast, exile it instead.\nDraw a card.";

/// After the Moonlight (or not), P0 reanimates one creature card and casts
/// another; returns (reanimated card's zone, cast creature's zone).
fn hallowed_moonlight(cast_moonlight: bool) -> (engine::types::zones::Zone, engine::types::zones::Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler"]);
    let moonlight = scenario
        .add_spell_to_hand_from_oracle(P0, "Hallowed Moonlight", true, HALLOWED_MOONLIGHT)
        .id();
    let buried = scenario.add_creature_to_graveyard(P0, "Buried", 2, 2).id();
    let raise = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Raise",
            false,
            "Return target creature card from your graveyard to the battlefield.",
        )
        .id();
    let fresh = scenario.add_creature_to_hand(P0, "Fresh", 1, 1).id();
    let mut runner = scenario.build();
    if cast_moonlight {
        runner.cast(moonlight).free_cast().resolve();
        runner.advance_until_stack_empty();
    }
    runner.cast(raise).free_cast().target_object(buried).resolve();
    runner.advance_until_stack_empty();
    runner.cast(fresh).free_cast().resolve();
    runner.advance_until_stack_empty();
    let zone = |id| runner.state().objects[&id].zone;
    (zone(buried), zone(fresh))
}

#[test]
fn hallowed_moonlight_exiles_creatures_that_were_not_cast() {
    use engine::types::zones::Zone;
    assert_eq!(hallowed_moonlight(true), (Zone::Exile, Zone::Battlefield));
    // Control: without the Moonlight, the reanimated card stays.
    assert_eq!(hallowed_moonlight(false), (Zone::Battlefield, Zone::Battlefield));
}

#[test]
fn hallowed_moonlight_and_mistcaller_have_no_coverage_gaps() {
    assert_eq!(gaps("Hallowed Moonlight", &["Instant"], HALLOWED_MOONLIGHT), Vec::<String>::new());
    assert_eq!(
        gaps(
            "Mistcaller",
            &["Creature", "Merfolk", "Wizard"],
            "Sacrifice this creature: Until end of turn, if a nontoken creature would enter and it wasn't cast, exile it instead."
        ),
        Vec::<String>::new()
    );
}

// ------------------------------------------- Bonfire of the Damned / Lavalanche

const BONFIRE_SHAPE: &str = "Fire deals 3 damage to target player or planeswalker and each creature that player or that planeswalker's controller controls.";

/// Returns (P1 life, P1's 3/3 damage, P0's 3/3 damage, walker loyalty).
fn bonfire(at_walker: bool) -> (i32, u32, u32, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let theirs = scenario.add_creature(P1, "Theirs", 3, 5).id();
    let mine = scenario.add_creature(P0, "Mine", 3, 5).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Walker", "Chandra", 6, "[+1]: You gain 1 life.")
        .id();
    let fire = scenario
        .add_spell_to_hand_from_oracle(P0, "Fire", false, BONFIRE_SHAPE)
        .id();
    let mut runner = scenario.build();
    if at_walker {
        runner.cast(fire).free_cast().target_object(walker).resolve();
    } else {
        runner.cast(fire).free_cast().target_player(P1).resolve();
    }
    runner.advance_until_stack_empty();
    let st = runner.state();
    (
        st.players[1].life,
        st.objects[&theirs].damage_marked,
        st.objects[&mine].damage_marked,
        st.objects[&walker].loyalty.unwrap_or(0),
    )
}

#[test]
fn bonfire_hits_the_target_player_and_only_their_creatures() {
    assert_eq!(bonfire(false), (17, 3, 0, 6));
    // At a planeswalker: the walker and its controller's creatures, not the player.
    assert_eq!(bonfire(true), (20, 3, 0, 3));
}

#[test]
fn bonfire_class_has_no_coverage_gaps() {
    assert_eq!(gaps("Lavalanche", &["Sorcery"], "Lavalanche deals X damage to target player or planeswalker and each creature that player or that planeswalker's controller controls."), Vec::<String>::new());
    assert_eq!(gaps("Bonfire of the Damned", &["Sorcery"], "Bonfire of the Damned deals X damage to target player or planeswalker and each creature that player or that planeswalker's controller controls.\nMiracle {X}{R} (You may cast this card for its miracle cost when you draw it if it's the first card you drew this turn.)"), Vec::<String>::new());
}

#[test]
fn target_opponent_and_each_creature_they_control_shares_the_amount() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let theirs = scenario.add_creature(P1, "Theirs", 3, 5).id();
    let mine = scenario.add_creature(P0, "Mine", 3, 5).id();
    let fire = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Work",
            false,
            "Work deals 3 damage to target opponent and each creature they control.",
        )
        .id();
    let mut runner = scenario.build();
    runner.cast(fire).free_cast().target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let st = runner.state();
    assert_eq!(
        (st.players[1].life, st.objects[&theirs].damage_marked, st.objects[&mine].damage_marked),
        (17, 3, 0)
    );
}

// ---------------------------------------------------------------- Dúnedain Rangers

const DUNEDAIN_RANGERS: &str = "Landfall — Whenever a land you control enters, if you don't control a Ring-bearer, the Ring tempts you.";

/// Plays a land with or without a current Ring-bearer; returns the Ring level.
fn dunedain_rangers(with_bearer: bool) -> u8 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let rangers = scenario
        .add_creature_from_oracle(P0, "Dunedain Rangers", 4, 4, DUNEDAIN_RANGERS)
        .id();
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    if with_bearer {
        runner.state_mut().ring_bearer.insert(P0, Some(rangers));
    }
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(engine::types::actions::GameAction::PlayLand { object_id: land, card_id })
        .expect("play the land");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.state().ring_level.get(&P0).copied().unwrap_or(0)
}

#[test]
fn dunedain_rangers_tempts_only_without_a_ring_bearer() {
    assert_eq!(dunedain_rangers(false), 1);
    assert_eq!(dunedain_rangers(true), 0);
}

#[test]
fn dunedain_rangers_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Dúnedain Rangers", &["Creature", "Human", "Ranger"], DUNEDAIN_RANGERS),
        Vec::<String>::new()
    );
}

// --------------------------------------------- Absolving Lammasu / Tolsimir


const LAMMASU_DIES: &str = "When this creature dies, you gain 3 life and suspect up to one target creature an opponent controls.";

#[test]
fn absolving_lammasu_gains_life_and_suspects() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lammasu = scenario
        .add_creature_from_oracle(P0, "Lammasu", 4, 3, LAMMASU_DIES)
        .id();
    let foe = scenario.add_creature(P1, "Foe", 2, 2).id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    runner
        .cast(kill)
        .free_cast()
        .target_object(lammasu)
        .target_object(foe)
        .resolve();
    runner.advance_until_stack_empty();
    runner.advance_until_stack_empty();
    let st = runner.state();
    assert_eq!((st.players[0].life, st.objects[&foe].is_suspected), (23, true));
}

const TOLSIMIR_WOLF: &str = "Whenever a Wolf you control enters, you gain 3 life and that creature fights up to one target creature you don't control.";

#[test]
fn tolsimir_gains_life_and_the_wolf_fights() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Tolsimir", 3, 3, TOLSIMIR_WOLF);
    let foe = scenario.add_creature(P1, "Foe", 2, 2).id();
    let wolf = scenario.add_creature_to_hand(P0, "Wolf", 3, 3).id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&wolf).unwrap();
        obj.card_types.subtypes.push("Wolf".to_string());
        obj.base_card_types = obj.card_types.clone();
    }
    runner.cast(wolf).free_cast().target_object(foe).resolve();
    runner.advance_until_stack_empty();
    let st = runner.state();
    let wolf_now = st
        .battlefield
        .iter()
        .copied()
        .find(|id| st.objects[id].name == "Wolf")
        .expect("the wolf is on the battlefield");
    assert_eq!(st.players[0].life, 23);
    assert_eq!(st.objects[&foe].zone, engine::types::zones::Zone::Graveyard);
    assert_eq!(st.objects[&wolf_now].damage_marked, 2);
}

#[test]
fn lammasu_and_tolsimir_have_no_coverage_gaps() {
    assert_eq!(gaps("Absolving Lammasu", &["Creature", "Lammasu"], LAMMASU_DIES), Vec::<String>::new());
    assert_eq!(gaps("Tolsimir, Friend to Wolves", &["Creature", "Elf", "Scout"], TOLSIMIR_WOLF), Vec::<String>::new());
}

const GRUUL_RAGEBEAST: &str = "Whenever this creature or another creature you control enters, that creature fights target creature an opponent controls.";

/// Another creature of P0 enters with the Ragebeast out; returns
/// (Ragebeast damage, newcomer damage).
#[test]
fn gruul_ragebeast_makes_the_entering_creature_fight() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let beast = scenario
        .add_creature_from_oracle(P0, "Ragebeast", 6, 6, GRUUL_RAGEBEAST)
        .id();
    let foe = scenario.add_creature(P1, "Foe", 1, 4).id();
    let newcomer = scenario.add_creature_to_hand(P0, "Newcomer", 5, 5).id();
    let mut runner = scenario.build();
    runner.cast(newcomer).free_cast().target_object(foe).resolve();
    runner.advance_until_stack_empty();
    let st = runner.state();
    let newcomer_now = st
        .battlefield
        .iter()
        .copied()
        .find(|id| st.objects[id].name == "Newcomer")
        .expect("the newcomer is on the battlefield");
    assert_eq!(
        (st.objects[&beast].damage_marked, st.objects[&newcomer_now].damage_marked),
        (0, 1)
    );
    assert_eq!(st.objects[&foe].zone, engine::types::zones::Zone::Graveyard);
}

// ---------------------------------------------------------- Marath, Will of the Wild

const MARATH: &str = "Marath enters with a number of +1/+1 counters on it equal to the amount of mana spent to cast it.\n{X}, Remove X +1/+1 counters from Marath: Choose one —\n• Put X +1/+1 counters on target creature. X can't be 0.\n• Marath deals X damage to any target. X can't be 0.\n• Create an X/X green Elemental creature token. X can't be 0.";

#[test]
fn marath_modes_keep_x_at_least_one() {
    let types = vec!["Creature".to_string(), "Elemental".to_string(), "Beast".to_string()];
    let parsed = engine::parser::parse_oracle_text(MARATH, "Marath, Will of the Wild", &[], &types, &[]);
    let activated = parsed
        .abilities
        .iter()
        .find(|a| a.cost.is_some())
        .expect("the activated ability");
    assert_eq!(activated.min_x_value, 1);
    let modal = activated.modal.as_ref().expect("three modes");
    assert_eq!(modal.mode_count, 3);
    assert_eq!(
        gaps("Marath, Will of the Wild", &["Creature", "Elemental", "Beast"], MARATH),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------- Obscura Interceptor

const OBSCURA_ETB: &str = "Flash\nWhen this creature enters, it connives. When it connives this way, return up to one target spell to its owner's hand.";

#[test]
fn obscura_interceptor_bounces_a_spell_after_conniving() {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler", "Filler", "Filler"]);
    let pending = scenario
        .add_spell_to_hand_from_oracle(P0, "Pending", false, "Draw a card.")
        .id();
    let interceptor = scenario
        .add_creature_to_hand_from_oracle(P0, "Interceptor", 2, 4, OBSCURA_ETB)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(pending).free_cast().commit();
    runner
        .cast(interceptor)
        .free_cast()
        .target_object(pending)
        .resolve();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&pending].zone, Zone::Hand);
}

#[test]
fn obscura_interceptor_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Obscura Interceptor", &["Creature", "Cephalid", "Rogue"], &["Flash", "Lifelink"], "Flash\nLifelink\nWhen this creature enters, it connives. When it connives this way, return up to one target spell to its owner's hand. (To have a creature connive, draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on that creature.)"),
        Vec::<String>::new()
    );
}

// -------------------------------------------------------------- Saproling Infestation

const SAPROLING_INFESTATION: &str = "Whenever a player kicks a spell, you create a 1/1 green Saproling creature token.";

/// P1 casts a spell with or without its kicker; returns P0's Saproling count.
fn saproling_infestation(kicked: bool) -> usize {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaCost, ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Infestation", SAPROLING_INFESTATION);
    let spell = scenario
        .add_spell_to_hand(P1, "Kicky", false)
        .with_mana_cost(ManaCost::Cost { generic: 1, shards: vec![] })
        .from_oracle_text_with_keywords(
            &["Kicker"],
            "Kicker {1} (You may pay an additional {1} as you cast this spell.)\nDraw a card.",
        )
        .id();
    scenario.with_library_top(P1, &["A", "B", "C"]);
    scenario.with_mana_pool(
        P1,
        std::iter::repeat_with(|| {
            ManaUnit::new(ManaType::Colorless, engine::types::identifiers::ObjectId(0), false, vec![])
        })
        .take(2)
        .collect(),
    );
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    for _ in 0..10 {
        let step = match runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost { pay: kicked },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            _ => break,
        };
        runner.act(step).expect("answer the cast");
    }
    runner.advance_until_stack_empty();
    let st = runner.state();
    st.battlefield
        .iter()
        .filter(|id| st.objects[*id].name == "Saproling" && st.objects[*id].controller == P0)
        .count()
}

#[test]
fn saproling_infestation_triggers_on_a_kicked_spell_only() {
    assert_eq!(saproling_infestation(true), 1);
    assert_eq!(saproling_infestation(false), 0);
    assert_eq!(
        gaps("Saproling Infestation", &["Enchantment"], SAPROLING_INFESTATION),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------ Gladewalker Ritualist

const GLADEWALKER: &str = "Changeling (This card is every creature type.)\nWhenever another creature you control named Gladewalker Ritualist enters, draw a card.";

/// A second creature (named `name`) enters under P0; returns P0's hand size.
fn gladewalker_draws(name: &str) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["A", "B"]);
    scenario.add_creature_from_oracle(P0, "Gladewalker Ritualist", 3, 3, GLADEWALKER);
    let other = scenario.add_creature_to_hand(P0, name, 3, 3).id();
    let mut runner = scenario.build();
    runner.cast(other).free_cast().resolve();
    runner.advance_until_stack_empty();
    runner.state().players[0].hand.len()
}

#[test]
fn gladewalker_ritualist_draws_only_for_another_ritualist() {
    assert_eq!(gladewalker_draws("Gladewalker Ritualist"), 1);
    assert_eq!(gladewalker_draws("Bear"), 0);
    assert_eq!(
        gaps_with_keywords("Gladewalker Ritualist", &["Creature", "Shapeshifter"], &["Changeling"], GLADEWALKER),
        Vec::<String>::new()
    );
}

// -------------------------------------------------------------------- Talon of Pain

const TALON_OF_PAIN: &str = "Whenever a source you control other than this artifact deals damage to an opponent, put a charge counter on this artifact.\n{X}, {T}, Remove X charge counters from this artifact: It deals X damage to any target.";

#[test]
fn talon_of_pain_charges_when_another_source_hits_an_opponent() {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let talon = scenario
        .add_artifact_from_oracle(P0, "Talon of Pain", TALON_OF_PAIN)
        .id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let mut runner = scenario.build();
    runner.cast(shock).free_cast().target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let charge = runner.state().objects[&talon]
        .counters
        .get(&CounterType::Generic("charge".to_string()))
        .copied()
        .unwrap_or(0);
    assert_eq!((runner.state().players[1].life, charge), (18, 1));
    assert_eq!(gaps("Talon of Pain", &["Artifact"], TALON_OF_PAIN), Vec::<String>::new());
}

// -------------------------------------------------------------------------- Homarid

const HOMARID: &str = "This creature enters with a tide counter on it.\nAt the beginning of your upkeep, put a tide counter on this creature.\nAs long as there is exactly one tide counter on this creature, it gets -1/-1.\nAs long as there are exactly three tide counters on this creature, it gets +1/+1.\nWhenever there are four or more tide counters on this creature, remove all tide counters from it.";

/// Homarid (2/3) with `tide` tide counters; returns its (power, toughness).
fn homarid_pt(tide: u32) -> (i32, i32) {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let homarid = scenario.add_creature_from_oracle(P0, "Homarid", 2, 3, HOMARID).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&homarid)
        .unwrap()
        .counters
        .insert(CounterType::Generic("tide".to_string()), tide);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let o = &runner.state().objects[&homarid];
    (o.power.unwrap_or_default(), o.toughness.unwrap_or_default())
}

#[test]
fn homarid_shrinks_at_one_tide_counter_and_grows_at_three() {
    assert_eq!(homarid_pt(1), (1, 2));
    assert_eq!(homarid_pt(2), (2, 3));
    assert_eq!(homarid_pt(3), (3, 4));
    assert_eq!(gaps("Homarid", &["Creature", "Homarid"], HOMARID), Vec::<String>::new());
}

// ------------------------------------------------------------------ Evolved Spinoderm

const EVOLVED_SPINODERM: &str = "This creature enters with four oil counters on it.\nThis creature has trample as long as it has two or fewer oil counters on it. Otherwise, it has hexproof.\nAt the beginning of your upkeep, remove an oil counter from this creature. Then if it has no oil counters on it, sacrifice it.";

/// Spinoderm with `oil` oil counters; returns (has trample, has hexproof).
fn spinoderm_keywords(oil: u32) -> (bool, bool) {
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spinoderm = scenario
        .add_creature_from_oracle(P0, "Evolved Spinoderm", 5, 5, EVOLVED_SPINODERM)
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&spinoderm)
        .unwrap()
        .counters
        .insert(CounterType::Generic("oil".to_string()), oil);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let o = &runner.state().objects[&spinoderm];
    (o.has_keyword(&Keyword::Trample), o.has_keyword(&Keyword::Hexproof))
}

#[test]
fn evolved_spinoderm_has_trample_or_hexproof_by_oil_counters() {
    assert_eq!(spinoderm_keywords(4), (false, true));
    assert_eq!(spinoderm_keywords(3), (false, true));
    assert_eq!(spinoderm_keywords(2), (true, false));
    assert_eq!(
        gaps("Evolved Spinoderm", &["Creature", "Phyrexian", "Beast"], EVOLVED_SPINODERM),
        Vec::<String>::new()
    );
}

// ------------------------------------------------------------ Crown-Hunter Hireling

const CROWN_HUNTER: &str = "When this creature enters, you become the monarch.\nThis creature can't attack unless defending player is the monarch.";

/// Can the Hireling attack P1 when `monarch` holds the designation?
fn crown_hunter_can_attack(monarch: Option<engine::types::player::PlayerId>) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let hireling = scenario
        .add_creature_from_oracle(P0, "Crown-Hunter Hireling", 4, 4, CROWN_HUNTER)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().monarch = monarch;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(hireling, AttackTarget::Player(P1))])
        .is_ok()
        && runner.state().combat.as_ref().is_some_and(|c| {
            c.attackers.iter().any(|a| a.object_id == hireling)
        })
}

#[test]
fn crown_hunter_hireling_attacks_only_the_monarch() {
    assert!(crown_hunter_can_attack(Some(P1)));
    assert!(!crown_hunter_can_attack(Some(P0)));
    assert!(!crown_hunter_can_attack(None));
    assert_eq!(
        gaps("Crown-Hunter Hireling", &["Creature", "Ogre", "Mercenary"], CROWN_HUNTER),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Corpse Appraiser

const CORPSE_APPRAISER: &str = "When this creature enters, exile up to one target creature card from a graveyard. If a card is put into exile this way, look at the top three cards of your library, then put one of those cards into your hand and the rest into your graveyard.";

/// Casts the Appraiser with or without a creature card to exile; returns
/// (P0 hand size, P0 graveyard size).
fn corpse_appraiser(with_corpse: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["A", "B", "C", "D"]);
    let appraiser = scenario
        .add_creature_to_hand_from_oracle(P0, "Corpse Appraiser", 3, 3, CORPSE_APPRAISER)
        .id();
    let corpse = with_corpse.then(|| scenario.add_creature_to_graveyard(P1, "Corpse", 2, 2).id());
    let mut runner = scenario.build();
    let cast = runner.cast(appraiser).free_cast();
    let cast = match corpse {
        Some(corpse) => cast.target_object(corpse),
        None => cast,
    };
    cast.resolve();
    runner.advance_until_stack_empty();
    answer_prompts_picking_cards(&mut runner);
    runner.advance_until_stack_empty();
    let st = runner.state();
    (st.players[0].hand.len(), st.players[0].graveyard.len())
}

#[test]
fn corpse_appraiser_digs_only_after_exiling_a_card() {
    assert_eq!(corpse_appraiser(true), (1, 2));
    // Control: nothing to exile, so no look at the library.
    assert_eq!(corpse_appraiser(false), (0, 0));
    assert_eq!(gaps("Corpse Appraiser", &["Creature", "Zombie", "Detective"], CORPSE_APPRAISER), Vec::<String>::new());
}

// ------------------------------------------------------- Nivix, Aerie of the Firemind

const NIVIX: &str = "{T}: Add {C}.\n{2}{U}{R}, {T}: Exile the top card of your library. Until your next turn, you may cast it if it's an instant or sorcery spell.";

/// Activates Nivix over a free top card; returns whether that card may then be
/// cast from exile.
fn nivix_lets_cast(top_is_instant: bool) -> bool {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nivix = scenario
        .add_land_from_oracle(P0, "Nivix, Aerie of the Firemind", NIVIX)
        .id();
    let top = if top_is_instant {
        scenario.add_spell_to_library_top(P0, "Free Bolt", true).id()
    } else {
        scenario
            .add_spell_to_library_top(P0, "Free Bear", false)
            .as_creature()
            .id()
    };
    scenario.with_mana_pool(
        P0,
        [ManaType::Blue, ManaType::Red, ManaType::Colorless, ManaType::Colorless]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    runner.activate(nivix, 1).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&top].zone,
        engine::types::zones::Zone::Exile,
        "the top card is exiled either way"
    );
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .any(|a| {
            let text = format!("{a:?}");
            text.contains("CastSpell") && text.contains(&format!("{top:?}"))
        })
}

#[test]
fn nivix_grants_only_instants_and_sorceries() {
    assert!(nivix_lets_cast(true));
    assert!(!nivix_lets_cast(false));
    assert_eq!(gaps("Nivix, Aerie of the Firemind", &["Land"], NIVIX), Vec::<String>::new());
}

// ------------------------------------------- Amnesia, Cabal Therapy ("discards all …")

const AMNESIA: &str = "Target player reveals their hand and discards all nonland cards.";
const CABAL_THERAPY: &str = "Choose a nonland card name. Target player reveals their hand and discards all cards with that name.\nFlashback—Sacrifice a creature.";

/// Casts `text` at P1 (hand: two Shocks, an Opt and a Forest), naming
/// `named` when the spell asks; returns the names left in P1's hand.
fn hand_after_discard_all(text: &str, named: Option<&str>) -> Vec<String> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_cards_in_hand(P1, &["Shock", "Shock", "Opt"]);
    scenario.add_land_to_hand(P1, "Forest");
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Hand Attack", false, text)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().all_card_names = ["Opt", "Shock"].map(String::from).into();
    let cast = runner.cast(spell).free_cast().target_player(P1);
    match named {
        Some(name) => cast.choose_option(name).resolve(),
        None => cast.resolve(),
    };
    runner.advance_until_stack_empty();
    let st = runner.state();
    let mut names: Vec<String> = st.players[1]
        .hand
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn amnesia_discards_every_nonland_card() {
    assert_eq!(hand_after_discard_all(AMNESIA, None), vec!["Forest".to_string()]);
    assert_eq!(gaps("Amnesia", &["Sorcery"], AMNESIA), Vec::<String>::new());
}

#[test]
fn cabal_therapy_discards_only_the_named_cards() {
    assert_eq!(
        hand_after_discard_all(CABAL_THERAPY, Some("Shock")),
        vec!["Forest".to_string(), "Opt".to_string()]
    );
    assert_eq!(
        hand_after_discard_all(CABAL_THERAPY, Some("Opt")),
        vec!["Forest".to_string(), "Shock".to_string(), "Shock".to_string()]
    );
}

const INFERNAL_KIRIN: &str = "Flying\nWhenever you cast a Spirit or Arcane spell, target player reveals their hand and discards all cards with that spell's mana value.";

/// P0 casts an Arcane instant of mana value 2 with the Kirin out; P1 holds a
/// two-drop, a one-drop and a land. Returns P1's hand afterwards.
fn infernal_kirin_hand() -> Vec<String> {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Infernal Kirin", 3, 3, INFERNAL_KIRIN);
    scenario
        .add_spell_to_hand(P1, "Two Drop", true)
        .with_mana_cost(ManaCost::Cost { shards: vec![ManaCostShard::Red], generic: 1 });
    scenario
        .add_spell_to_hand(P1, "One Drop", true)
        .with_mana_cost(ManaCost::Cost { shards: vec![ManaCostShard::Red], generic: 0 });
    scenario.add_land_to_hand(P1, "Forest");
    let arcane = scenario
        .add_spell_to_hand(P0, "Arcane Bit", true)
        .with_mana_cost(ManaCost::Cost { shards: vec![ManaCostShard::Black], generic: 1 })
        .with_subtypes(vec!["Arcane"])
        .id();
    scenario.with_mana_pool(
        P0,
        [engine::types::mana::ManaType::Black, engine::types::mana::ManaType::Colorless]
            .into_iter()
            .map(|t| engine::types::mana::ManaUnit::new(t, engine::types::identifiers::ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    runner.cast(arcane).target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let st = runner.state();
    let mut names: Vec<String> = st.players[1]
        .hand
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn infernal_kirin_discards_cards_matching_the_spells_mana_value() {
    assert_eq!(infernal_kirin_hand(), vec!["Forest".to_string(), "One Drop".to_string()]);
}

// ---------------------------------------------------------------- Weight of Spires

const WEIGHT_OF_SPIRES: &str = "Weight of Spires deals damage to target creature equal to the number of nonbasic lands that creature's controller controls.";

#[test]
fn weight_of_spires_counts_the_targets_controllers_nonbasic_lands() {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let foe = scenario.add_creature(P1, "Foe", 5, 5).id();
    for name in ["Their Dual", "Their Fetch"] {
        scenario.add_land_from_oracle(P1, name, "{T}: Add {C}.");
    }
    scenario.add_basic_land(P1, ManaColor::Red);
    for name in ["My Dual", "My Fetch", "My Tower", "My Port"] {
        scenario.add_land_from_oracle(P0, name, "{T}: Add {C}.");
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Weight of Spires", true, WEIGHT_OF_SPIRES)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).free_cast().target_object(foe).resolve();
    // Two nonbasic lands under the target's controller; not P0's four, not
    // the basic Mountain.
    assert_eq!(runner.state().objects[&foe].damage_marked, 2);
    assert_eq!(gaps("Weight of Spires", &["Instant"], WEIGHT_OF_SPIRES), Vec::<String>::new());
}

// ---------------------------------------------------------------- Final Punishment

const FINAL_PUNISHMENT: &str = "Target player loses life equal to the damage already dealt to that player this turn.";

/// Bolts `bolted` for 3, then casts Final Punishment at P1; returns P1's life.
fn final_punishment_life(bolted: engine::types::player::PlayerId) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Bolt", true, "Bolt deals 3 damage to any target.")
        .id();
    let punish = scenario
        .add_spell_to_hand_from_oracle(P0, "Final Punishment", false, FINAL_PUNISHMENT)
        .id();
    let mut runner = scenario.build();
    runner.cast(bolt).free_cast().target_player(bolted).resolve();
    runner.cast(punish).free_cast().target_player(P1).resolve();
    runner.state().players[1].life
}

#[test]
fn final_punishment_mirrors_the_damage_that_player_took() {
    assert_eq!(final_punishment_life(P1), 14);
    // Control: the damage went to P0, so P1 loses nothing.
    assert_eq!(final_punishment_life(P0), 20);
    assert_eq!(gaps("Final Punishment", &["Sorcery"], FINAL_PUNISHMENT), Vec::<String>::new());
}

// ------------------------------------------------- Morgue Burst, Foul Renewal

const MORGUE_BURST: &str = "Return target creature card from your graveyard to your hand. Morgue Burst deals damage to any target equal to the power of the card returned this way.";
const FOUL_RENEWAL: &str = "Return target creature card from your graveyard to your hand. Target creature gets -X/-X until end of turn, where X is the toughness of the card returned this way.";

#[test]
fn morgue_burst_deals_the_returned_cards_power() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let corpse = scenario.add_creature_to_graveyard(P0, "Big Corpse", 4, 1).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Morgue Burst", false, MORGUE_BURST)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_object(corpse)
        .target_player(P1)
        .resolve();
    assert_eq!(runner.state().players[1].life, 16);
    assert!(runner.state().players[0].hand.iter().any(|id| runner.state().objects[id].name == "Big Corpse"));
    assert_eq!(gaps("Morgue Burst", &["Sorcery"], MORGUE_BURST), Vec::<String>::new());
}

#[test]
fn foul_renewal_shrinks_by_the_returned_cards_toughness() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let corpse = scenario.add_creature_to_graveyard(P0, "Tall Corpse", 1, 3).id();
    let foe = scenario.add_creature(P1, "Foe", 5, 5).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Foul Renewal", true, FOUL_RENEWAL)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_object(corpse)
        .target_object(foe)
        .resolve();
    let st = runner.state();
    assert_eq!((st.objects[&foe].power, st.objects[&foe].toughness), (Some(2), Some(2)));
    assert_eq!(gaps("Foul Renewal", &["Instant"], FOUL_RENEWAL), Vec::<String>::new());
}

// ------------------------------------------------------------------ Impelled Giant

const IMPELLED_GIANT: &str = "Trample\nTap an untapped red creature you control other than this creature: This creature gets +X/+0 until end of turn, where X is the power of the creature tapped this way.";

/// Activates the Giant tapping a red `power`/2; returns the Giant's power.
fn impelled_giant_power(tapped_power: i32) -> i32 {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let giant = scenario
        .add_creature_from_oracle(P0, "Impelled Giant", 3, 3, IMPELLED_GIANT)
        .id();
    let helper = scenario
        .add_creature(P0, "Red Helper", tapped_power, 2)
        .with_color(vec![engine::types::mana::ManaColor::Red])
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: giant,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost { .. } => {
                runner
                    .act(GameAction::SelectCards { cards: vec![helper] })
                    .expect("tap the helper");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            _ => break,
        }
    }
    runner.advance_until_stack_empty();
    assert!(runner.state().objects[&helper].tapped);
    runner.state().objects[&giant].power.expect("power")
}

#[test]
fn impelled_giant_gets_the_tapped_creatures_power() {
    assert_eq!(impelled_giant_power(4), 7);
    assert_eq!(impelled_giant_power(1), 4);
    assert_eq!(
        gaps_with_keywords("Impelled Giant", &["Creature"], &["Trample"], IMPELLED_GIANT),
        Vec::<String>::new()
    );
}
