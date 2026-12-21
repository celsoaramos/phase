//! Cobertura (MEC, bloco mec14): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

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

const SWALLOW_WHOLE: &str = "As an additional cost to cast this spell, tap an untapped creature you control.\nExile target tapped creature. Put a +1/+1 counter on the creature tapped to pay this spell's additional cost.";

/// P0 casts Swallow Whole, tapping "Hunter" for the additional cost and
/// exiling P1's tapped "Prey". "Bystander" is another untapped creature of P0.
/// Returns (Prey's zone, Hunter's +1/+1 counters, Bystander's +1/+1 counters).
fn swallow_whole() -> (Zone, u32, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let hunter = sc.add_creature(P0, "Hunter", 2, 2).id();
    let bystander = sc.add_creature(P0, "Bystander", 2, 2).id();
    let prey = sc.add_creature(P1, "Prey", 3, 3).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Swallow Whole", false, SWALLOW_WHOLE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&prey).unwrap().tapped = true;
    runner
        .cast(spell)
        .pay_cost_with(&[hunter])
        .target_object(prey)
        .resolve();
    let p1p1 = |id| {
        runner.state().objects[&id]
            .counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (
        runner.state().objects[&prey].zone,
        p1p1(hunter),
        p1p1(bystander),
    )
}

/// The creature tapped for the cost gets the counter; the other one doesn't.
#[test]
fn swallow_whole_rewards_the_creature_tapped_for_its_cost() {
    let (prey_zone, hunter, bystander) = swallow_whole();
    assert_eq!(prey_zone, Zone::Exile);
    assert_eq!(hunter, 1, "the tapped cost creature gets the +1/+1 counter");
    assert_eq!(bystander, 0, "control: the untapped creature gets nothing");
}
