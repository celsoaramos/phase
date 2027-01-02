//! CR 504.1 + CR 603.2 + CR 608.2c: Malignant Growth — "At the beginning of
//! each opponent's draw step, that player draws an additional card for each
//! growth counter on this enchantment, then this enchantment deals damage to
//! the player equal to the number of cards they drew this way."

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::CounterType;

const MALIGNANT: &str = "Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nAt the beginning of your upkeep, put a growth counter on this enchantment.\nAt the beginning of each opponent's draw step, that player draws an additional card for each growth counter on this enchantment, then this enchantment deals damage to the player equal to the number of cards they drew this way.";

const THIRD: PlayerId = PlayerId(2);

fn growth() -> CounterType {
    CounterType::Generic("growth".to_string())
}

/// P0 controls Malignant Growth with `counters` growth counters; the game is
/// at P0's end step, so the next turn is P1's.
fn table(counters: u32) -> GameRunner {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::End);
    for player in [P0, P1, THIRD] {
        for i in 0..10 {
            scenario.add_card_to_library_top(player, &format!("Card {i}"));
        }
    }
    let malignant = scenario
        .add_enchantment_from_oracle(P0, "Malignant Growth", MALIGNANT)
        .id();
    scenario.with_counter(malignant, growth(), counters);
    scenario.build()
}

fn hand(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

/// The opponent whose draw step it is draws one extra card per growth counter,
/// then takes that much damage; the other opponent is untouched.
#[test]
fn malignant_growth_makes_the_active_opponent_draw_and_take_damage() {
    let mut runner = table(2);
    runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(runner.state().active_player, P1);
    let (hand_before, third_hand) = (hand(&runner, P1), hand(&runner, THIRD));
    runner.advance_to_phase(Phase::Draw);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().phase, Phase::Draw);
    assert_eq!(
        hand(&runner, P1),
        hand_before + 1 + 2,
        "the normal draw plus one card per growth counter"
    );
    assert_eq!(runner.life(P1), 18, "damage equals the two extra cards");
    assert_eq!(hand(&runner, THIRD), third_hand);
    assert_eq!(runner.life(THIRD), 20);
    assert_eq!(runner.life(P0), 20);
}

/// Control: with no growth counters the opponent draws nothing extra and
/// takes no damage.
#[test]
fn malignant_growth_without_counters_adds_nothing() {
    let mut runner = table(0);
    runner.advance_to_phase(Phase::Upkeep);
    let hand_before = hand(&runner, P1);
    runner.advance_to_phase(Phase::Draw);
    runner.advance_until_stack_empty();
    assert_eq!(hand(&runner, P1), hand_before + 1);
    assert_eq!(runner.life(P1), 20);
}
