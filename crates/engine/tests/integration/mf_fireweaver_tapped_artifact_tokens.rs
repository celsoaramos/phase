//! Reckless Fireweaver + Tenured Tethermage (relato da mesa de 01/12/2026): "Whenever an
//! artifact you control enters, this creature deals 1 damage to each opponent." The two
//! Heartwood tokens the Tethermage creates (tapped artifacts) are artifacts entering under
//! the controller's control (CR 111.1 + CR 603.6a), so each one fires the trigger.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const FIREWEAVER_ORACLE: &str =
    "Whenever an artifact you control enters, this creature deals 1 damage to each opponent.";
const TETHERMAGE_ORACLE: &str = "When this creature enters, you may sacrifice a land. If you \
     do, create two tapped Heartwood tokens. (They're red and green artifacts with \"{T}: Add \
     {R} or {G}.\")\nTap two untapped artifacts you control: Put two +1/+1 counters on this \
     creature.";

fn settle(runner: &mut GameRunner) -> usize {
    let mut pauses = 0;
    for _ in 0..80 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the optional sacrifice");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return pauses,
            WaitingFor::EffectZoneChoice { .. } => {
                pauses += 1;
                let (actions, _, _) = engine::ai_support::legal_actions_full(runner.state());
                runner.act(actions[0].clone()).expect("choose the land");
            }
            other => {
                // Sacrifice choice or any other prompt: take the first legal answer.
                let (actions, _, _) = engine::ai_support::legal_actions_full(runner.state());
                let action = actions
                    .into_iter()
                    .find(|a| !matches!(a, GameAction::PassPriority))
                    .unwrap_or_else(|| panic!("no answer for {other:?}"));
                runner.act(action).expect("answer prompt");
            }
        }
    }
    panic!("did not settle");
}

#[test]
fn fireweaver_triggers_for_each_tapped_heartwood_token() {
    let mut scenario = GameScenario::new_n_player(2, 42);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_life(P1, 20);
    scenario.add_creature_from_oracle(P0, "Reckless Fireweaver", 1, 3, FIREWEAVER_ORACLE);
    scenario.add_land_to_hand(P0, "Unused land");
    // Three lands: the sacrifice asks WHICH land, pausing the resolution
    // (EffectZoneChoice) before the tokens are created.
    let forest = scenario.add_basic_land(P0, engine::types::mana::ManaColor::Green);
    scenario.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    scenario.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    let mage = scenario
        .add_creature_to_hand_from_oracle(P0, "Tenured Tethermage", 2, 2, TETHERMAGE_ORACLE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();

    runner
        .act(GameAction::CastSpell {
            object_id: mage,
            card_id: runner.state().objects[&mage].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Tethermage");
    assert_eq!(
        settle(&mut runner),
        1,
        "reach-guard: the sacrifice paused for the land choice"
    );

    let _ = forest;
    let lands = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            runner.state().objects[*id]
                .card_types
                .core_types
                .contains(&engine::types::card_type::CoreType::Land)
        })
        .count();
    assert_eq!(lands, 2, "reach-guard: one land was sacrificed");
    let heartwoods = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name == "Heartwood")
        .count();
    assert_eq!(
        heartwoods, 2,
        "reach-guard: two Heartwood tokens were created"
    );
    assert_eq!(
        runner.state().players[1].life,
        18,
        "each Heartwood artifact entering fires Reckless Fireweaver (1 damage each)"
    );
}
