//! Relatos da mesa, rodada de 27/12/2026 05h UTC: Slaughter the Strong com criatura fora de
//! fase (Guardian of Faith). O motor estava certo; o teste fixa a regra (CR 702.26b).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const SLAUGHTER: &str = "Each player chooses any number of creatures they control \
     with total power 4 or less, then sacrifices all other creatures they control.";
const PHASE_OUT: &str = "Target creature phases out.";

#[test]
fn slaughter_the_strong_does_not_reach_a_phased_out_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let angel = scenario.add_creature(P1, "Phased Angel", 5, 5).id();
    let emissary = scenario.add_creature(P1, "Phased In Angel", 7, 7).id();
    let fade = scenario
        .add_spell_to_hand_from_oracle(P0, "Fade Test", true, PHASE_OUT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let slaughter = scenario
        .add_spell_to_hand_from_oracle(P0, "Slaughter the Strong", false, SLAUGHTER)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    for spell in [fade, slaughter] {
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) {
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(angel)),
                })
                .expect("target");
        }
        runner.resolve_top();
    }
    match &runner.state().waiting_for {
        WaitingFor::KeepWithinTotalPowerChoice {
            player, eligible, ..
        } => {
            assert_eq!(*player, P1);
            assert_eq!(eligible, &vec![emissary], "only the phased-in creature");
        }
        other => panic!("expected the keep choice, got {other:?}"),
    }
    runner
        .act(GameAction::ChooseKeptCreatures { kept: vec![] })
        .expect("keeps nothing");
    let state = runner.state();
    assert!(state.objects[&angel].is_phased_out());
    assert!(state.battlefield.contains(&angel), "not sacrificed");
    assert!(!state.battlefield.contains(&emissary), "sacrificed");
}
