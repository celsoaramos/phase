//! Cobertura (MEC, bloco mec14): cartas da fila jogadas pelo motor.

use engine::game::casting::can_activate_ability_now;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::{CounterMatch, CounterType};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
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

/// P0 casts Draconic Debut with X = 2 at P1, then the turn passes (P0's
/// cleanup step included) and on P0's next turn, with one mana, tries to cast
/// a {3} creature that is a Dragon when `dragon`. Returns (damage to P1,
/// whether the creature was cast).
fn draconic_debut(dragon: bool) -> (i32, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let debut = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "Draconic Debut",
            false,
            "Draconic Debut deals X damage to any target.\nThe next Dragon creature spell you cast costs {X} less to cast.",
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let creature = sc
        .add_creature_to_hand(P0, "Young Hatchling", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .with_subtypes(vec![if dragon { "Dragon" } else { "Lizard" }])
        .id();
    let red = || ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]);
    sc.with_mana_pool(P0, vec![red(), red(), red()]);
    let mut runner = sc.build();
    let before = runner.life(P1);
    runner.cast(debut).x(2).target_player(P1).resolve();
    let damage = before - runner.life(P1);

    let start_turn = runner.state().turn_number;
    let at_next_p0_main = |runner: &engine::game::scenario::GameRunner| {
        runner.state().active_player == P0
            && runner.state().turn_number > start_turn
            && runner.state().phase == Phase::PreCombatMain
    };
    for _ in 0..8 {
        if at_next_p0_main(&runner) {
            break;
        }
        runner.advance_to_phase(Phase::End);
        runner.advance_to_phase(Phase::PreCombatMain);
    }
    assert!(at_next_p0_main(&runner), "reached P0's next main phase");
    runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
        ManaType::Colorless,
        ObjectId(0),
        false,
        vec![],
    ));
    let cast = runner.cast(creature).try_resolve().is_ok()
        && runner.state().objects[&creature].zone == Zone::Battlefield;
    (damage, cast)
}

/// The {X} discount has no "this turn": it survives the cleanup step and
/// makes P0's next Dragon cost {1}.
#[test]
fn draconic_debut_discount_waits_for_the_next_dragon() {
    assert_eq!(draconic_debut(true), (2, true));
}

/// Control: the discount is only for a Dragon creature spell.
#[test]
fn draconic_debut_discount_skips_other_creatures() {
    assert_eq!(draconic_debut(false), (2, false));
}

const ION_STORM: &str = "{1}{R}, Remove a +1/+1 counter or a charge counter from a permanent you control: This enchantment deals 2 damage to any target.";

/// Ion Storm on P0's battlefield with {1}{R} in P0's pool. `plus_one` +1/+1
/// counters sit on a P0 creature and `charge` charge counters on a P0
/// artifact. Activates Ion Storm aimed at P1, paying with the counter kind
/// `pay_with` when the engine offers the choice. Returns the damage P1 took
/// and the counters left on the creature and the artifact, or `None` when the
/// activation is not legal.
fn activate_ion_storm(
    plus_one: u32,
    charge: u32,
    pay_with: CounterType,
) -> Option<(i32, u32, u32)> {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let storm = sc
        .add_enchantment_from_oracle(P0, "Ion Storm", ION_STORM)
        .id();
    let bear = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let relic = sc
        .add_creature(P0, "Charged Relic", 0, 0)
        .as_artifact()
        .id();
    sc.with_counter(bear, CounterType::Plus1Plus1, plus_one);
    sc.with_counter(relic, CounterType::Generic("charge".to_string()), charge);
    let mana = |t| ManaUnit::new(t, ObjectId(0), false, vec![]);
    sc.with_mana_pool(P0, vec![mana(ManaType::Colorless), mana(ManaType::Red)]);
    let mut runner = sc.build();
    if !can_activate_ability_now(runner.state(), P0, storm, 0) {
        return None;
    }
    let before = runner.life(P1);
    runner
        .act(GameAction::ActivateAbility {
            source_id: storm,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Ion Storm activation is legal");
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P1)),
                    })
                    .expect("P1 is a legal target");
            }
            WaitingFor::ActivationCostOneOfChoice { costs, .. } => {
                let index = costs
                    .iter()
                    .position(|cost| {
                        matches!(cost, AbilityCost::RemoveCounter {
                            counter_type: CounterMatch::OfType(kind), ..
                        } if *kind == pay_with)
                    })
                    .expect("the chosen counter kind is offered");
                runner
                    .act(GameAction::ChooseActivationCostBranch { index })
                    .expect("choosing a cost branch is accepted");
            }
            WaitingFor::PayCost { choices, count, .. } => {
                let cards = choices.into_iter().take(count).collect();
                runner
                    .act(GameAction::SelectCards { cards })
                    .expect("selecting the counter's permanent pays the cost");
            }
            _ => break,
        }
    }
    runner.advance_until_stack_empty();
    let counters = |id: ObjectId, kind: CounterType| {
        runner.state().objects[&id]
            .counters
            .get(&kind)
            .copied()
            .unwrap_or(0)
    };
    Some((
        before - runner.life(P1),
        counters(bear, CounterType::Plus1Plus1),
        counters(relic, CounterType::Generic("charge".to_string())),
    ))
}

/// CR 118.1 + CR 122.1 + CR 602.2b: Ion Storm's cost removes EITHER a +1/+1
/// counter OR a charge counter from a permanent its controller controls;
/// either kind pays it, and with neither there is no legal activation.
#[test]
fn ion_storm() {
    assert_eq!(
        activate_ion_storm(1, 0, CounterType::Plus1Plus1),
        Some((2, 0, 0)),
        "a +1/+1 counter pays the cost"
    );
    assert_eq!(
        activate_ion_storm(0, 2, CounterType::Generic("charge".to_string())),
        Some((2, 0, 1)),
        "a charge counter pays the cost"
    );
    assert_eq!(
        activate_ion_storm(1, 1, CounterType::Generic("charge".to_string())),
        Some((2, 1, 0)),
        "with both kinds the player picks which one to remove"
    );
    assert_eq!(
        activate_ion_storm(0, 0, CounterType::Plus1Plus1),
        None,
        "no counter: no activation"
    );
}
