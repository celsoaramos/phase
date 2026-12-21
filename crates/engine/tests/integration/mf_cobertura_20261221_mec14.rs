//! Cobertura (MEC, bloco mec14): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;

const KATILDA: &str = "Protection from Werewolves\nHuman creatures you control have \"{T}: Add one mana of any of this creature's colors.\"\n{4}{G}{W}, {T}: Put a +1/+1 counter on each creature you control.";

/// P0 holds Shock ({R}) and controls one Human of `human_color`; with
/// `katilda`, Katilda, Dawnhart Prime (a green-white Human) is there too. No
/// land is in play, so Shock can only be paid by a Human's granted ability.
/// Returns the damage Shock dealt to P1 (0 when it could not be cast).
fn katilda_shock(katilda: bool, human_color: ManaColor) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    if katilda {
        sc.add_creature(P0, "Katilda, Dawnhart Prime", 3, 3)
            .from_oracle_text(KATILDA)
            .with_color(vec![ManaColor::Green, ManaColor::White])
            .with_subtypes(vec!["Human", "Werewolf"]);
    }
    sc.add_creature(P0, "Village Smith", 1, 1)
        .with_color(vec![human_color])
        .with_subtypes(vec!["Human"]);
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    let before = runner.life(P1);
    if runner.cast(shock).target_player(P1).try_resolve().is_err() {
        return 0;
    }
    before - runner.life(P1)
}

/// Katilda grants a red Human "{T}: Add one mana of any of this creature's
/// colors": it taps for {R} and pays for Shock.
#[test]
fn katilda_lets_a_red_human_pay_red() {
    assert_eq!(katilda_shock(true, ManaColor::Red), 2);
}

/// Control: the mana is limited to the Human's own colors — a green Human
/// (and Katilda, green-white) can't make {R}, and without Katilda no Human
/// taps for mana at all.
#[test]
fn katilda_mana_is_only_the_humans_own_colors() {
    assert_eq!(katilda_shock(true, ManaColor::Green), 0);
    assert_eq!(katilda_shock(false, ManaColor::Red), 0);
}
