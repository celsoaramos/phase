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
