//! Relatos da mesa de 18/12/2026 (rodada das 00h UTC de 19/12).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::game::zone_pipeline::{move_object_for_test, ZoneMoveRequest};
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SCOPE: &str = "{T}, Exile this artifact: Search your library for up to X basic land cards, where X is the number of players who control at least two more lands than you. Put those cards onto the battlefield, then shuffle.";

/// Surveyor's Scope: "where X is the number of players who control at least
/// two more lands than you" não era lido (habilidade inteira `Unimplemented`)
/// e a ativação exilava o Scope sem buscar nada. Relato: o oponente tinha 7
/// terrenos e o jogador 5.
fn scope_finds(opponent_lands: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scope = scenario
        .add_artifact_from_oracle(P0, "Surveyor's Scope", SCOPE)
        .id();
    scenario.add_basic_land(P0, ManaColor::White);
    for _ in 0..opponent_lands {
        scenario.add_basic_land(P1, ManaColor::Blue);
    }
    let in_library = [
        scenario.add_basic_land(P0, ManaColor::White),
        scenario.add_basic_land(P0, ManaColor::Black),
    ];
    let mut runner = scenario.build();
    for card in in_library {
        assert!(!move_object_for_test(
            runner.state_mut(),
            ZoneMoveRequest::pregame(card, Zone::Library),
            &mut Vec::new(),
        ));
    }
    runner.activate(scope, 0).search_first_legal().resolve();
    assert_eq!(runner.state().objects[&scope].zone, Zone::Exile);
    in_library
        .iter()
        .filter(|card| runner.state().objects[card].zone == Zone::Battlefield)
        .count()
}

#[test]
fn surveyors_scope_counts_players_with_at_least_two_more_lands() {
    assert_eq!(scope_finds(3), 1, "3 terrenos contra 1: o oponente conta");
}

/// Controle: um terreno a mais não basta ("at least two more").
#[test]
fn surveyors_scope_ignores_players_with_only_one_more_land() {
    assert_eq!(scope_finds(2), 0, "2 terrenos contra 1: ninguém conta");
}

const LITHOFORMING: &str = "Sacrifice X lands. For each land sacrificed this way, draw a card. You may play X additional lands this turn. Lands you control enter tapped this turn.";

/// Nahiri's Lithoforming: "You may play X additional lands this turn" não era
/// lido (o X não é número) e virava uma permissão de jogar carta qualquer —
/// nenhuma jogada de terreno extra. Relato: "não ganhei as descidas de lands
/// adicionais".
fn lithoforming_extra_land_plays(x: u32) -> u8 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Red);
        scenario.add_land_to_library_top(P0, "Library Land");
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Nahiri's Lithoforming", false, LITHOFORMING)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            shards: vec![engine::types::mana::ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let before = engine::game::static_abilities::additional_land_drops(runner.state(), P0);
    assert_eq!(before, 0);
    runner.cast(spell).x(x).resolve();
    if let engine::types::game_state::WaitingFor::EffectZoneChoice { cards, count, .. } =
        runner.state().waiting_for.clone()
    {
        runner
            .act(engine::types::actions::GameAction::SelectCards {
                cards: cards.into_iter().take(count).collect(),
            })
            .expect("sacrificar X terrenos");
        runner.advance_until_stack_empty();
    }
    engine::game::static_abilities::additional_land_drops(runner.state(), P0)
}

#[test]
fn nahiris_lithoforming_grants_x_additional_land_plays() {
    assert_eq!(lithoforming_extra_land_plays(2), 2);
}

/// Controle: X = 0 não dá jogada extra nenhuma.
#[test]
fn nahiris_lithoforming_with_x_zero_grants_nothing() {
    assert_eq!(lithoforming_extra_land_plays(0), 0);
}

const HEIKO: &str = "Trample\nWhenever a Samurai or Warrior you control attacks alone, you may cast target artifact card from your graveyard this turn.";

/// Heiko Yamazaki, the General: motor certo. A permissão vale o turno todo,
/// mas a carta alvo é uma CRIATURA artefato (Etherium Sculptor no relato), e
/// criatura só se conjura na fase principal do próprio turno com a pilha vazia.
/// Relato: "Heiko artifact reanimate not working?" no passo de bloqueadores.
#[test]
fn heiko_artifact_creature_castable_in_second_main_not_in_combat() {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Heiko Yamazaki, the General", 1, 1, HEIKO);
    let samurai = scenario
        .add_creature(P0, "Samurai", 3, 3)
        .with_subtypes(vec!["Samurai"])
        .id();
    let sculptor = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Etherium Sculptor", 1, 2);
        b.as_artifact_creature();
        b.with_mana_cost(ManaCost::zero());
        b.id()
    };
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(samurai, AttackTarget::Player(P1))])
        .expect("ataque");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(sculptor)),
                    })
                    .expect("alvo");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("aceitar");
            }
            _ => break,
        }
    }
    runner.advance_until_stack_empty();
    let casts_sculptor = |runner: &engine::game::scenario::GameRunner| {
        engine::ai_support::legal_actions(runner.state())
            .iter()
            .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == sculptor))
    };
    assert!(
        !casts_sculptor(&runner),
        "criatura não se conjura no combate"
    );
    for _ in 0..20 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passar");
    }
    assert!(
        casts_sculptor(&runner),
        "na 2ª fase principal a permissão vale"
    );
}

const AURORA: &str = "Flying\nWhenever this creature deals combat damage to a player, you get that many {E}.\nAt the beginning of combat on your turn, you may pay {E}{E}. When you do, this creature becomes a copy of another target creature you control, except it has this ability and \"Whenever this creature deals combat damage to a player, you get that many {E}.\"";

/// Aurora Shifter: a cópia perdia o "Whenever this creature deals combat
/// damage to a player, you get that many {E}" entre aspas — só "esta
/// habilidade" (a do início do combate) passava. Relatos de 18/12/2026: virada
/// em Skyclave Apparition, ela batia no jogador e não dava energia.
#[test]
fn aurora_shifter_copy_keeps_the_quoted_energy_trigger() {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let aurora = scenario
        .add_creature_from_oracle(P0, "Aurora Shifter", 1, 3, AURORA)
        .id();
    let bear = scenario.add_creature(P0, "Big Bear", 4, 4).id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].energy = 2;
    runner.advance_to_combat();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("pagar");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(bear)),
                    })
                    .expect("alvo");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                if let Some(pay) = actions
                    .iter()
                    .find(|a| !matches!(a, GameAction::PassPriority))
                {
                    if !matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
                        runner.act(pay.clone()).expect("pagamento");
                        continue;
                    }
                }
                break;
            }
        }
    }
    assert_eq!(runner.state().players[0].energy, 0, "pagou {{E}}{{E}}");
    assert_eq!(
        runner.state().objects[&aurora].power,
        Some(4),
        "virou cópia do 4/4"
    );
    runner
        .declare_attackers(&[(aurora, AttackTarget::Player(P1))])
        .expect("ataque");
    for _ in 0..20 {
        if runner.state().players[1].life < 20 && runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passar");
    }
    assert_eq!(runner.state().players[1].life, 16);
    assert_eq!(
        runner.state().players[0].energy,
        4,
        "a cópia dá a energia do dano de combate"
    );
}
