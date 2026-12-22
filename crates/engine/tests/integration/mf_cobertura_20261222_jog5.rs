//! Cobertura (faixa A, bloco jog5): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::ChosenAttribute;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;

// ---------------------------------------------------------------------------
// Counting only the chosen colors (CR 105.4 + CR 608.2d): Tablet of the Guilds
// ---------------------------------------------------------------------------

const TABLET_OF_THE_GUILDS: &str = "As this artifact enters, choose two colors.\nWhenever you cast a spell, if it's at least one of the chosen colors, you gain 1 life for each of the chosen colors it is.";

/// P0 controls Tablet of the Guilds with white and blue chosen, then casts a
/// free spell of `colors`. Returns how much life P0 gained.
fn tablet_life_gain(colors: Vec<ManaColor>) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B", "Top C"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let tablet = scenario
        .add_artifact_from_oracle(P0, "Tablet of the Guilds", TABLET_OF_THE_GUILDS)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Spell", false, "Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .with_color(colors)
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&tablet)
        .expect("the Tablet is on the battlefield")
        .chosen_attributes
        .push(ChosenAttribute::TwoColors([
            ManaColor::White,
            ManaColor::Blue,
        ]));
    let life_before = runner.state().players[0].life;
    runner.cast(spell).resolve();
    runner.state().players[0].life - life_before
}

#[test]
fn tablet_of_the_guilds_gains_one_life_per_chosen_color_of_the_spell() {
    // Both chosen colors: 2 life.
    assert_eq!(tablet_life_gain(vec![ManaColor::White, ManaColor::Blue]), 2);
    // One chosen color; the other color of the spell was not chosen: 1 life.
    assert_eq!(tablet_life_gain(vec![ManaColor::White, ManaColor::Red]), 1);
    assert_eq!(tablet_life_gain(vec![ManaColor::Blue]), 1);
    // Control: a spell of none of the chosen colors gains nothing.
    assert_eq!(tablet_life_gain(vec![ManaColor::Red, ManaColor::Green]), 0);
    assert_eq!(tablet_life_gain(Vec::new()), 0);
}

// ---------------------------------------------------------------------------
// Distinct color pairs (CR 105.1 + CR 105.2): Niv-Mizzet, Guildpact
// ---------------------------------------------------------------------------

const NIV_MIZZET_GUILDPACT: &str = "Flying, hexproof from multicolored\nWhenever Niv-Mizzet deals combat damage to a player, it deals X damage to any target, target player draws X cards, and you gain X life, where X is the number of different color pairs among permanents you control that are exactly two colors.";

/// The trigger's instruction, cast as a sorcery so the X it reads is checked
/// without a combat step.
const NIV_MIZZET_PAYOFF: &str = "Niv-Mizzet deals X damage to any target, target player draws X cards, and you gain X life, where X is the number of different color pairs among permanents you control that are exactly two colors.";

/// P0 controls permanents of `colors` (one creature each) and casts the
/// payoff aimed at P1 (damage) and P0 (draw). P1 controls a white-black
/// creature, which is not P0's. Returns (damage to P1, cards drawn, life
/// gained).
fn niv_mizzet_payoff(colors: &[Vec<ManaColor>]) -> (i32, usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B", "Top C", "Top D"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    for (index, color) in colors.iter().enumerate() {
        scenario
            .add_creature(P0, &format!("Creature {index}"), 1, 1)
            .with_color(color.clone());
    }
    scenario
        .add_creature(P1, "Orzhov Creature", 1, 1)
        .with_color(vec![ManaColor::White, ManaColor::Black]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Niv-Mizzet Payoff", false, NIV_MIZZET_PAYOFF)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let life_p0 = runner.state().players[0].life;
    let life_p1 = runner.state().players[1].life;
    let hand_p0 = runner.state().players[0].hand.len();
    runner.cast(spell).target_players(&[P1, P0]).resolve();
    let state = runner.state();
    (
        life_p1 - state.players[1].life,
        // The cast spell left the hand before the draw.
        state.players[0].hand.len() + 1 - hand_p0,
        state.players[0].life - life_p0,
    )
}

#[test]
fn niv_mizzet_guildpact_counts_distinct_two_color_pairs_you_control() {
    use ManaColor::{Black, Blue, Green, Red, White};
    // Azorius twice is one pair; Rakdos is a second; the three-color and the
    // mono-green permanents name no pair: X = 2.
    let board = [
        vec![White, Blue],
        vec![Blue, White],
        vec![Black, Red],
        vec![White, Blue, Black],
        vec![Green],
    ];
    assert_eq!(niv_mizzet_payoff(&board), (2, 2, 2));
    // Control: no two-color permanent you control (the opponent's does not
    // count): X = 0.
    assert_eq!(
        niv_mizzet_payoff(&[vec![Green], vec![White, Blue, Black]]),
        (0, 0, 0)
    );
}

#[test]
fn niv_mizzet_guildpact_parses_without_gaps() {
    let parsed = engine::parser::oracle::parse_oracle_text(
        NIV_MIZZET_GUILDPACT,
        "Niv-Mizzet, Guildpact",
        &["Flying".to_string()],
        &["Creature".to_string()],
        &["Dragon".to_string(), "Avatar".to_string()],
    );
    let debug = format!("{parsed:?}");
    assert!(!debug.contains("Unimplemented"), "{debug}");
    assert!(debug.contains("ColorPairs"), "{debug}");
}
