//! Faixa C cobertura (mec40): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;

fn pool(types: &[ManaType]) -> Vec<ManaUnit> {
    types
        .iter()
        .map(|t| ManaUnit::new(*t, ObjectId(0), false, vec![]))
        .collect()
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

/// Pass priority until the stack is empty (both players pass each object).
fn drain_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack did not drain");
}

// ---------------------------------------------------------------------------
// Detection Tower
// ---------------------------------------------------------------------------

const DETECTION_TOWER: &str = "{T}: Add {C}.\n{1}, {T}: Until end of turn, your opponents and creatures your opponents control with hexproof can be the targets of spells and abilities you control as though they didn't have hexproof.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// What P0's Shock may target once the opponent has hexproof and controls a
/// hexproof creature, after (`activate`) or without Detection Tower's ability.
struct TowerTargets {
    bogle: bool,
    opponent: bool,
    own_creature: bool,
}

fn shock_targets_with_tower(activate: bool) -> TowerTargets {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let tower = sc
        .add_land_from_oracle(P0, "Detection Tower", DETECTION_TOWER)
        .id();
    let bogle = sc
        .add_creature(P1, "Slippery Bogle", 1, 1)
        .with_keyword(Keyword::Hexproof)
        .id();
    sc.add_enchantment_from_oracle(P1, "Leyline of Sanctity", "You have hexproof.");
    let own = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::Red, ManaType::Colorless]));
    let mut runner = sc.build();
    if activate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: tower,
                ability_index: 1,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("Detection Tower's ability is activated");
        drain_stack(&mut runner);
    }
    cast(&mut runner, shock);
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "Shock asks for its target, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal = &target_slots[0].legal_targets;
    TowerTargets {
        bogle: legal.contains(&TargetRef::Object(bogle)),
        opponent: legal.contains(&TargetRef::Player(P1)),
        own_creature: legal.contains(&TargetRef::Object(own)),
    }
}

/// CR 702.11b + CR 702.11c + CR 611.2a: after the ability resolves, the
/// opponent's hexproof creature and the hexproof opponent are legal targets
/// for P0's spell this turn.
#[test]
fn detection_tower_lets_your_spells_target_hexproof_opponents_and_creatures() {
    let targets = shock_targets_with_tower(true);
    assert!(targets.bogle, "the hexproof creature can be targeted");
    assert!(targets.opponent, "the hexproof opponent can be targeted");
    assert!(targets.own_creature);
}

/// Control: without the activation, hexproof keeps both off the target list.
#[test]
fn detection_tower_unused_leaves_hexproof_in_force() {
    let targets = shock_targets_with_tower(false);
    assert!(!targets.bogle);
    assert!(!targets.opponent);
    assert!(targets.own_creature);
}

// ---------------------------------------------------------------------------
// Burn at the Stake
// ---------------------------------------------------------------------------

const BURN_AT_THE_STAKE: &str = "As an additional cost to cast this spell, tap any number of untapped creatures you control.\nBurn at the Stake deals damage to any target equal to three times the number of creatures tapped this way.";

/// P0 controls three untapped creatures and casts Burn at the Stake at P1,
/// tapping the first `tapped` of them for the additional cost. Returns P1's
/// life loss and how many of P0's creatures are tapped afterwards.
fn burn_at_the_stake(tapped: usize) -> (i32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let creatures: Vec<ObjectId> = ["Bear A", "Bear B", "Bear C"]
        .into_iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Burn at the Stake", false, BURN_AT_THE_STAKE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let life_before = runner.state().players[P1.0 as usize].life;
    runner
        .cast(spell)
        .pay_cost_with(&creatures[..tapped])
        .target_player(P1)
        .resolve();
    let state = runner.state();
    (
        life_before - state.players[P1.0 as usize].life,
        creatures
            .iter()
            .filter(|id| state.objects[*id].tapped)
            .count(),
    )
}

/// CR 107.1c + CR 601.2h: two creatures tapped for the cost — 6 damage, and
/// the third creature stays untapped.
#[test]
fn burn_at_the_stake_deals_three_per_creature_tapped_for_its_cost() {
    assert_eq!(burn_at_the_stake(2), (6, 2));
    assert_eq!(burn_at_the_stake(3), (9, 3));
}

/// Control: "any number" includes zero — nothing tapped, no damage.
#[test]
fn burn_at_the_stake_with_nothing_tapped_deals_no_damage() {
    assert_eq!(burn_at_the_stake(0), (0, 0));
}

/// CR 608.2c: the count is the set Burn at the Stake's own cost tapped, even
/// when a response resolves first and taps creatures of its own. P0 taps two
/// creatures for the cost; P1 answers with an instant that taps P1's three
/// creatures. Returns P1's life loss.
fn burn_at_the_stake_after_a_tapping_response() -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let creatures: Vec<ObjectId> = ["Bear A", "Bear B"]
        .into_iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    for name in ["Wolf A", "Wolf B", "Wolf C"] {
        sc.add_creature(P1, name, 2, 2);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Burn at the Stake", false, BURN_AT_THE_STAKE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let response = sc
        .add_spell_to_hand_from_oracle(P1, "Mass Rest", true, "Tap all creatures you control.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let life_before = runner.state().players[P1.0 as usize].life;
    runner
        .cast(spell)
        .pay_cost_with(&creatures)
        .target_player(P1)
        .commit();
    runner.act(GameAction::PassPriority).expect("P0 passes");
    cast(&mut runner, response);
    drain_stack(&mut runner);
    life_before - runner.state().players[P1.0 as usize].life
}

#[test]
fn burn_at_the_stake_counts_its_own_cost_after_a_response() {
    assert_eq!(burn_at_the_stake_after_a_tapping_response(), 6);
}
