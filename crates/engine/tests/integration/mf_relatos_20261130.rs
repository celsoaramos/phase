//! Relatos da mesa de 30/11/2026.
//!
//! Photon, Mighty Marvel: "Whenever Photon deals combat damage to a player, add
//! that much mana of any one color. Until end of turn, you don't lose this mana
//! as steps and phases end."

use engine::game::combat::AttackTarget;
use engine::game::scenario::GameScenario;
use engine::types::actions::GameAction;
use engine::types::game_state::{ManaChoice, WaitingFor};
use engine::types::mana::ManaType;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const PHOTON_ORACLE: &str = "Flying\nWhenever Photon deals combat damage to a player, add that much mana of any one color. Until end of turn, you don't lose this mana as steps and phases end.";

#[test]
fn photon_combat_damage_adds_that_much_mana_until_end_of_turn() {
    let mut scenario = GameScenario::new_n_player(2, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let photon = scenario
        .add_creature_from_oracle(P0, "Photon, Mighty Marvel", 2, 2, PHOTON_ORACLE)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(photon, AttackTarget::Player(P1))])
        .expect("declare attackers");

    let mut chose = false;
    for _ in 0..200 {
        let w = runner.state().waiting_for.clone();
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match w {
            WaitingFor::ChooseManaColor { .. } => {
                runner
                    .act(GameAction::ChooseManaColor {
                        choice: ManaChoice::SingleColor(ManaType::White),
                        count: 1,
                    })
                    .expect("choose white");
                chose = true;
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected wait: {other:?}"),
        }
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        2,
        "Photon dealt 2 combat damage: 2 mana must still be in the pool in main 2 (chose={chose})"
    );
    assert!(
        chose,
        "the any-one-color production must ask for the colour"
    );
    assert_eq!(
        runner.state().players[0]
            .mana_pool
            .count_color(ManaType::White),
        2,
        "both mana are of the chosen colour"
    );
}
