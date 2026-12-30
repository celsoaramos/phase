//! Cobertura, faixa A (jog6): engine tests that play each fixed card, with a
//! control case.

use engine::game::effects::attach::attach_to_player;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, AbilityKind};
use engine::types::actions::GameAction;
use engine::types::game_state::CastPaymentMode;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

// ---------------------------------------------------------------------------
// Prohibition on non-mana, non-loyalty activations (CR 602.5 + CR 605.1a +
// CR 606.2): Overwhelming Splendor
// ---------------------------------------------------------------------------

const OVERWHELMING_SPLENDOR: &str = "Enchant player\nCreatures enchanted player controls lose all abilities and have base power and toughness 1/1.\nEnchanted player can't activate abilities that aren't mana abilities or loyalty abilities.";
const LIFE_LAMP: &str = "{T}: You gain 1 life.";
const MANA_ROCK: &str = "{T}: Add {C}.";
const TEST_WALKER: &str = "+1: You gain 1 life.";

struct SplendorBoard {
    runner: GameRunner,
    lamp: ObjectId,
    rock: ObjectId,
    walker: ObjectId,
    bear: ObjectId,
}

/// P0 (the active player) has a life-gain artifact, a mana rock, a
/// planeswalker and a 3/3 with an activated ability; P1 controls Overwhelming
/// Splendor enchanting `enchanted`.
fn splendor_board(enchanted: PlayerId) -> SplendorBoard {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let splendor = scenario
        .add_enchantment_from_oracle(P1, "Overwhelming Splendor", OVERWHELMING_SPLENDOR)
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let lamp = scenario
        .add_artifact_from_oracle(P0, "Life Lamp", LIFE_LAMP)
        .id();
    let rock = scenario
        .add_artifact_from_oracle(P0, "Mana Rock", MANA_ROCK)
        .id();
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Test Walker", "Test", 3, TEST_WALKER)
        .id();
    let bear = scenario
        .add_creature_from_oracle(P0, "Lamp Bear", 3, 3, LIFE_LAMP)
        .id();
    let mut runner = scenario.build();
    attach_to_player(runner.state_mut(), splendor, enchanted);
    evaluate_layers(runner.state_mut());
    SplendorBoard {
        runner,
        lamp,
        rock,
        walker,
        bear,
    }
}

fn activated_index(runner: &GameRunner, source: ObjectId) -> usize {
    runner.state().objects[&source]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("the test permanent has an activated ability")
}

fn try_activate(runner: &mut GameRunner, source: ObjectId) -> bool {
    let ability_index = activated_index(runner, source);
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    if ok {
        runner.advance_until_stack_empty();
    }
    ok
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

#[test]
fn overwhelming_splendor_stops_only_non_mana_non_loyalty_activations() {
    let mut board = splendor_board(P0);
    let runner = &mut board.runner;
    // Static 1: the enchanted player's creature is a 1/1 with no abilities.
    let bear = &runner.state().objects[&board.bear];
    assert_eq!((bear.power, bear.toughness), (Some(1), Some(1)));
    assert!(!bear
        .abilities
        .iter()
        .any(|a| matches!(a.kind, AbilityKind::Activated)));
    // Static 2: an ordinary activated ability is refused ...
    let before = life(runner, P0);
    assert!(!try_activate(runner, board.lamp));
    assert_eq!(life(runner, P0), before);
    // ... a mana ability is not ...
    assert!(try_activate(runner, board.rock));
    assert_eq!(runner.state().players[0].mana_pool.total(), 1);
    // ... and neither is a loyalty ability.
    let walker = board.walker;
    assert!(matches!(
        runner.state().objects[&walker].abilities[activated_index(runner, walker)].cost,
        Some(AbilityCost::Loyalty { .. })
    ));
    assert!(try_activate(runner, walker));
    assert_eq!(runner.state().objects[&walker].loyalty, Some(4));
    assert_eq!(life(runner, P0), before + 1);
}

#[test]
fn overwhelming_splendor_on_the_other_player_leaves_you_free() {
    let mut board = splendor_board(P1);
    let runner = &mut board.runner;
    let bear = &runner.state().objects[&board.bear];
    assert_eq!((bear.power, bear.toughness), (Some(3), Some(3)));
    let before = life(runner, P0);
    assert!(try_activate(runner, board.lamp));
    assert_eq!(life(runner, P0), before + 1);
    assert!(try_activate(runner, board.bear));
    assert_eq!(life(runner, P0), before + 2);
}

// ---------------------------------------------------------------------------
// "Could produce" filter (CR 106.7): Obsidian Charmaw
// ---------------------------------------------------------------------------

const OBSIDIAN_CHARMAW: &str = "This spell costs {1} less to cast for each land your opponents control that could produce {C}.\nFlying\nWhen this creature enters, destroy target nonbasic land an opponent controls.";

/// Casts Obsidian Charmaw ({3}{R}{R}) from a pool of {R}{R}{C}. P1 controls
/// `colorless_lands` lands that tap for {C} (the first one tapped) and a land
/// that taps for {R}; P0 controls a tapped land that taps for {C}. Returns
/// whether the Charmaw reached the battlefield.
fn charmaw_cast_with(colorless_lands: usize) -> bool {
    use engine::game::scenario::GameRunner;
    use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let charmaw = scenario
        .add_creature_to_hand_from_oracle(P0, "Obsidian Charmaw", 4, 4, OBSIDIAN_CHARMAW)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Red],
            generic: 3,
        })
        .id();
    let their_colorless: Vec<ObjectId> = (0..colorless_lands)
        .map(|i| {
            scenario
                .add_land_from_oracle(P1, &format!("Waste {i}"), "{T}: Add {C}.")
                .id()
        })
        .collect();
    let red_land = scenario
        .add_land_from_oracle(P1, "Red Land", "{T}: Add {R}.")
        .id();
    let own = scenario
        .add_land_from_oracle(P0, "Own Waste", "{T}: Add {C}.")
        .id();
    let mut state = scenario.build().state().clone();
    state.objects.get_mut(&own).unwrap().tapped = true;
    if let Some(first) = their_colorless.first() {
        state.objects.get_mut(first).unwrap().tapped = true;
    }
    for (index, kind) in [ManaType::Red, ManaType::Red, ManaType::Colorless]
        .into_iter()
        .enumerate()
    {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(kind, ObjectId(96_000 + index as u64), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    // The enters trigger destroys the opponent's nonbasic red land.
    let _ = runner.cast(charmaw).target_object(red_land).try_resolve();
    runner.state().objects[&charmaw].zone == Zone::Battlefield
}

/// Two opponent lands could produce {C} (one of them tapped: CR 106.7 ignores
/// whether the ability could be activated), so {3}{R}{R} − 2 = {1}{R}{R}, the
/// whole pool. The opponent's red land and P0's own colorless land don't count.
#[test]
fn obsidian_charmaw_counts_opponent_lands_that_could_produce_colorless() {
    assert!(charmaw_cast_with(2));
}

/// Control: with one such land the cost is {2}{R}{R}, more than the pool.
#[test]
fn obsidian_charmaw_with_one_colorless_land_costs_too_much() {
    assert!(!charmaw_cast_with(1));
}

// ---------------------------------------------------------------------------
// "The top card of a library" as a shared-quality reference (CR 401.2): Skybreen
// ---------------------------------------------------------------------------

const SKYBREEN: &str = "Players play with the top card of their libraries revealed.\nSpells that share a card type with the top card of a library can't be cast.\nWhenever chaos ensues, target player loses life equal to the number of cards in their hand.";

/// Skybreen is the active plane (CR 311.2: in the command zone). P1's library
/// has a creature card on top when `creature_on_top`, else a land; P0's has a
/// land on top. P0 tries a creature spell and then a sorcery. Returns whether
/// each one left P0's hand.
fn skybreen_casts(creature_on_top: bool) -> (bool, bool) {
    use engine::types::card_type::CoreType;
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let plane = scenario
        .add_enchantment_from_oracle(P0, "Skybreen", SKYBREEN)
        .id();
    scenario.with_library_top(P1, &["Below A"]);
    if creature_on_top {
        scenario.add_creature_to_library_top(P1, "Top Beast", 3, 3);
    } else {
        scenario.add_land_to_library_top(P1, "Top Land");
    }
    scenario.with_library_top(P0, &["Below B"]);
    scenario.add_land_to_library_top(P0, "Own Top Land");
    let bear = scenario.add_creature_to_hand(P0, "Bear", 2, 2).id();
    let sorcery = scenario.add_spell_to_hand(P0, "Plan", false).id();
    let mut state = scenario.build().state().clone();
    // Move the plane into the command zone as the active plane; like the
    // card-data planechase synthesis, its statics function from there
    // (CR 113.6b).
    state.battlefield.retain(|id| *id != plane);
    let obj = state.objects.get_mut(&plane).unwrap();
    obj.zone = Zone::Command;
    obj.card_types.core_types = vec![CoreType::Plane];
    obj.base_card_types = obj.card_types.clone();
    let statics: Vec<_> = obj
        .static_definitions
        .iter_all()
        .cloned()
        .map(|mut def| {
            def.active_zones.push(Zone::Command);
            def
        })
        .collect();
    obj.static_definitions = statics.clone().into();
    obj.base_static_definitions = std::sync::Arc::new(statics);
    state.command_zone.push_back(plane);
    evaluate_layers(&mut state);
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(bear).try_resolve();
    let bear_cast = runner.state().objects[&bear].zone != Zone::Hand;
    let _ = runner.cast(sorcery).try_resolve();
    let sorcery_cast = runner.state().objects[&sorcery].zone != Zone::Hand;
    (bear_cast, sorcery_cast)
}

/// A creature card on top of P1's library forbids creature spells for every
/// player; the sorcery shares no card type with it and is cast.
#[test]
fn skybreen_forbids_spells_sharing_a_type_with_a_library_top() {
    assert_eq!(skybreen_casts(true), (false, true));
}

/// Control: with lands on top of both libraries both spells are cast.
#[test]
fn skybreen_with_land_tops_lets_both_spells_through() {
    assert_eq!(skybreen_casts(false), (true, true));
}

// ---------------------------------------------------------------------------
// Aggregate over the target players (CR 115.1): Profane Transfusion
// ---------------------------------------------------------------------------

const PROFANE_TRANSFUSION: &str = "Two target players exchange life totals. You create an X/X colorless Horror artifact creature token, where X is the difference between those players' life totals.";

/// P0 casts Profane Transfusion targeting P0 (at `p0_life`) and P1 (at
/// `p1_life`). Returns both life totals afterwards and the power and
/// toughness of each Horror token P0 controls.
fn transfusion(p0_life: i32, p1_life: i32) -> (i32, i32, Vec<(i32, i32)>) {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Profane Transfusion", false, PROFANE_TRANSFUSION)
        .id();
    let mut state = scenario.build().state().clone();
    state.players[0].life = p0_life;
    state.players[1].life = p1_life;
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(spell).target_players(&[P0, P1]).try_resolve();
    let state = runner.state();
    let horrors = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|obj| obj.zone == Zone::Battlefield && obj.name.contains("Horror"))
        .map(|obj| (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)))
        .collect();
    (state.players[0].life, state.players[1].life, horrors)
}

/// CR 119.1 + CR 115.1: 20 and 7 swap, and the Horror is 13/13 — the spread
/// between the two target players' life totals.
#[test]
fn profane_transfusion_horror_is_the_life_total_spread() {
    assert_eq!(transfusion(20, 7), (7, 20, vec![(13, 13)]));
}

/// Control: closer life totals make a smaller Horror (12 and 9 → 3/3).
#[test]
fn profane_transfusion_with_close_life_totals_makes_a_small_horror() {
    assert_eq!(transfusion(12, 9), (9, 12, vec![(3, 3)]));
}
