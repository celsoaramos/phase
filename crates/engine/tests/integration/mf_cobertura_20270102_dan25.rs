//! Cartas antigas: o turno que o jogador pode pular e outras peças de uma carta só.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaType;
use engine::types::phase::Phase;

use super::mf_cobertura_20270101_dan19::{
    activate, at, cast, colorless, give, libraries, offered, play_until, pool, settle, tapped,
    target, target_player, P2,
};

fn game() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
}

const TIME_VAULT: &str = "This artifact enters tapped.\nThis artifact doesn't untap during your untap step.\nIf you would begin your turn while this artifact is tapped, you may skip that turn instead. If you do, untap this artifact.\n{T}: Take an extra turn after this one.";

/// CR 614.1b + CR 614.10: o dono escolhe, a cada turno dele que começaria com ela virada; o
/// turno pulado não acontece e só então ela desvira. Os turnos dos outros não perguntam nada.
#[test]
fn time_vault_trades_a_turn_for_another() {
    for skip in [true, false] {
        let mut scenario = game();
        scenario.with_mana_pool(P0, colorless(2));
        let vault = scenario
            .add_artifact_to_hand_from_oracle(P0, "Time Vault", TIME_VAULT)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, vault);
        settle(&mut runner, |_| None);
        assert!(tapped(&runner, vault), "entra virada");
        assert!(!activate(&mut runner, vault, 0));

        let mut asked = 0;
        let mut answer = |runner: &GameRunner| match &runner.state().waiting_for {
            WaitingFor::ReplacementChoice { player, .. } => {
                assert_eq!(*player, P0);
                asked += 1;
                Some(GameAction::ChooseReplacement {
                    index: usize::from(!skip),
                })
            }
            _ => None,
        };
        let turns = runner.state().players[0].turns_taken;
        play_until(&mut runner, at(P2, Phase::End), &mut answer);
        let next = if skip { P1 } else { P0 };
        play_until(&mut runner, at(next, Phase::PreCombatMain), &mut answer);
        assert_eq!(asked, 1);
        assert_eq!(
            runner.state().players[0].turns_taken,
            turns + u32::from(!skip)
        );
        assert_eq!(tapped(&runner, vault), !skip, "não desvira sozinha");
        if !skip {
            continue;
        }

        // Com ela desvirada, o turno seguinte vem sem pergunta; ele dá outro, que pode ser
        // pulado por sua vez.
        play_until(&mut runner, at(P0, Phase::PreCombatMain), |runner| {
            assert!(!matches!(
                runner.state().waiting_for,
                WaitingFor::ReplacementChoice { .. }
            ));
            None
        });
        for decline in [1, 0] {
            assert!(activate(&mut runner, vault, 0));
            settle(&mut runner, |_| None);
            let taken = runner.state().players[0].turns_taken;
            play_until(&mut runner, at(P0, Phase::End), |_| None);
            let after = if decline == 1 { P0 } else { P1 };
            play_until(
                &mut runner,
                |runner| {
                    at(after, Phase::PreCombatMain)(runner)
                        && (after == P1 || runner.state().players[0].turns_taken > taken)
                },
                |runner| {
                    matches!(
                        runner.state().waiting_for,
                        WaitingFor::ReplacementChoice { .. }
                    )
                    .then_some(GameAction::ChooseReplacement { index: decline })
                },
            );
            assert_eq!(tapped(&runner, vault), decline == 1);
            if decline == 0 {
                break;
            }
            // Ela segue virada no turno a mais: pulando o próximo, desvira e volta a servir.
            play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
            play_until(
                &mut runner,
                |runner| !tapped(runner, vault),
                |runner| {
                    matches!(
                        runner.state().waiting_for,
                        WaitingFor::ReplacementChoice { .. }
                    )
                    .then_some(GameAction::ChooseReplacement { index: 0 })
                },
            );
            play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
        }
    }
}

/// CR 800.4k: quem sai do jogo com a pergunta aberta não começa o turno; ele passa ao seguinte.
#[test]
fn time_vaults_owner_leaving_passes_the_turn() {
    let mut scenario = game();
    let vault = scenario
        .add_artifact_from_oracle(P0, "Time Vault", TIME_VAULT)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&vault).unwrap().tapped = true;
    play_until(
        &mut runner,
        |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::ReplacementChoice { player: P0, .. }
            )
        },
        |_| None,
    );
    runner
        .act(GameAction::Concede { player_id: P0 })
        .expect("sai do jogo");
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
}

/// CR 106.3 + CR 702.24a: conta cada mana preta ou vermelha que pagou a manutenção, pela soma
/// dos marcadores de idade; as outras cores pagam, mas não contam.
#[test]
fn balduvian_fallen_grows_by_the_colors_that_paid() {
    for (pay, power) in [
        (vec![ManaType::Black, ManaType::Red, ManaType::Green], 5),
        (vec![ManaType::Green; 3], 3),
    ] {
        let mut scenario = game();
        let fallen = scenario.add_creature_from_oracle(P0, "Balduvian Fallen", 3, 5, "Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever this creature's cumulative upkeep is paid, it gets +1/+0 until end of turn for each {B} or {R} spent this way.").id();
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&fallen)
            .unwrap()
            .counters
            .insert(CounterType::Age, 2);
        let mut asked = 0;
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { .. }),
            |_| None,
        );
        give(
            &mut runner,
            P0,
            pay.iter().flat_map(|color| pool(*color, 1)).collect(),
        );
        play_until(&mut runner, at(P0, Phase::Upkeep), |runner| {
            matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { .. }).then(|| {
                asked += 1;
                GameAction::PayUnlessCost { pay: true }
            })
        });
        assert_eq!(asked, 1);
        assert_eq!(runner.state().players[0].mana_pool.total(), 0);
        assert_eq!(runner.state().objects[&fallen].power, Some(power));
        play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
        assert_eq!(runner.state().objects[&fallen].power, Some(3));
    }
}

/// CR 116.2c: o jogador atingido, ou o controlador do planeswalker atingido, pode pagar {U}
/// até a manutenção de quem conjurou; sem isso, vêm mais 3 de dano.
#[test]
fn quenchable_fire_burns_again_unless_the_blue_is_paid() {
    for walker in [false, true] {
        for pays in [true, false] {
            let mut scenario = game();
            scenario.with_mana_pool(P0, pool(ManaType::Red, 4));
            let fire = scenario.add_spell_to_hand_from_oracle(P0, "Quenchable Fire", false, "Quenchable Fire deals 3 damage to target player or planeswalker. It deals an additional 3 damage to that player or planeswalker at the beginning of your next upkeep step unless that player or that planeswalker's controller pays {U} before that step.").id();
            let plane = scenario
                .add_planeswalker_from_oracle(
                    P1,
                    "Quiet Walker",
                    "Quiet",
                    7,
                    "+1: You gain 1 life.",
                )
                .id();
            let mut runner = scenario.build();
            cast(&mut runner, fire);
            settle(&mut runner, |runner| match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } => Some(if walker {
                    target(plane)
                } else {
                    target_player(P1)
                }),
                _ => None,
            });
            let hurt = |runner: &GameRunner| {
                if walker {
                    7 - i32::try_from(runner.state().objects[&plane].loyalty.unwrap()).unwrap()
                } else {
                    20 - runner.life(P1)
                }
            };
            assert_eq!(hurt(&runner), 3);
            let is_offer = |a: &GameAction| matches!(a, GameAction::EndContinuousEffect { .. });
            for (player, payer) in [(P1, true), (P2, false), (P0, false)] {
                play_until(
                    &mut runner,
                    |runner| {
                        runner.state().active_player == P1
                            && at(P1, Phase::Upkeep)(runner)
                            && runner.state().priority_player == player
                    },
                    |_| None,
                );
                give(&mut runner, player, pool(ManaType::Blue, 1));
                assert_eq!(offered(&runner, is_offer).is_some(), payer, "{player:?}");
                if payer && pays {
                    let offer = offered(&runner, is_offer).unwrap();
                    runner.act(offer).expect("paga");
                }
                if player != P0 {
                    runner.act(GameAction::PassPriority).expect("passa");
                }
            }
            play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
            assert_eq!(hurt(&runner), if pays { 3 } else { 6 }, "{walker} {pays}");
        }
    }
}
