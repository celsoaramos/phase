//! Cartas da fila de cobertura do motor (rodada mec10 de 20/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::AbilityCost;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerCounterKind;
use engine::types::zones::Zone;

// ---------------------------------------------------------------- Minthara, Merciless Soul

const MINTHARA: &str = "Minthara has ward {X}, where X is the number of experience counters you have.\nAt the beginning of your end step, if a permanent you controlled left the battlefield this turn, you get an experience counter.\nCreatures you control get +1/+0 for each experience counter you have.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// P1 controls Minthara with `experience` counters; P0 holds a free Shock and
/// `mana` colorless mana in pool.
fn minthara_board(experience: u32, mana: usize) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let minthara = sc
        .add_creature(P1, "Minthara, Merciless Soul", 2, 2)
        .from_oracle_text(MINTHARA)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_mana_pool(
        P0,
        (0..mana)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    runner.state_mut().players[1].add_player_counters(&PlayerCounterKind::Experience, experience);
    (runner, minthara, shock)
}

/// Passes priority until ward asks its "unless pays" question and returns
/// the asked cost, or `None` if the stack empties without asking.
fn ward_prompt(runner: &mut GameRunner) -> Option<AbilityCost> {
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { cost, .. } => return Some(cost),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return None,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    None
}

fn generic(n: u32) -> AbilityCost {
    AbilityCost::Mana {
        cost: ManaCost::generic(n),
    }
}

/// CR 702.21a: Minthara's ward costs {X}, X = its controller's experience
/// counters. Declining counters the Shock.
#[test]
fn minthara_ward_asks_one_mana_per_experience_counter() {
    let (mut runner, minthara, shock) = minthara_board(3, 0);
    runner.cast(shock).target_object(minthara).commit();
    assert_eq!(ward_prompt(&mut runner), Some(generic(3)));
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline ward");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&shock].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&minthara].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&minthara].damage_marked, 0);
}

/// Control: paying the {X} lets the Shock resolve and kill Minthara.
#[test]
fn minthara_ward_paid_lets_the_spell_resolve() {
    let (mut runner, minthara, shock) = minthara_board(2, 2);
    runner.cast(shock).target_object(minthara).commit();
    assert_eq!(ward_prompt(&mut runner), Some(generic(2)));
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("pay ward");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&minthara].zone, Zone::Graveyard);
}

/// CR 702.21b: the X of a variable ward cost is read as the ward ability
/// resolves, not when it triggers.
#[test]
fn minthara_ward_reads_experience_when_it_resolves() {
    let (mut runner, minthara, shock) = minthara_board(1, 0);
    runner.cast(shock).target_object(minthara).commit();
    runner.state_mut().players[1].add_player_counters(&PlayerCounterKind::Experience, 3);
    assert_eq!(ward_prompt(&mut runner), Some(generic(4)));
}
