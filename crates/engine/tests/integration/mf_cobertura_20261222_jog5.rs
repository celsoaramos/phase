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
