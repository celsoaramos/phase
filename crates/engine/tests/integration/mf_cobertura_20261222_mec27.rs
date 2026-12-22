//! Cobertura MagicFinder, faixa C (mec27), cartas jogadas pelo motor.
//!
//! - **Wayta, Trainer Prodigy**: "{2}{G}, {T}: Target creature you control
//!   fights another target creature. This ability costs {2} less to activate
//!   if it targets two creatures you control." O desconto conta os alvos
//!   escolhidos que casam com a classe (CR 115.1, CR 601.2c, CR 601.2f,
//!   CR 602.2b).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

const WAYTA: &str = "Haste\n{2}{G}, {T}: Target creature you control fights another target creature. This ability costs {2} less to activate if it targets two creatures you control.\nIf a creature you control being dealt damage causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";

fn mana(kind: ManaType, n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(kind, ObjectId(0), false, Vec::new()))
        .collect()
}

/// Ativa a habilidade de luta de `wayta` escolhendo `picks` nos prompts de
/// alvo, na ordem, e resolve a pilha. `Err` quando a ativação é recusada.
fn activate_fight(
    runner: &mut GameRunner,
    wayta: ObjectId,
    picks: [ObjectId; 2],
) -> Result<(), String> {
    runner
        .act(GameAction::ActivateAbility {
            source_id: wayta,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .map_err(|e| format!("{e:?}"))?;
    let mut next = picks.iter();
    for _ in 0..30 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return Ok(()),
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(*next.next().expect("alvo pedido"))),
            },
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).map_err(|e| format!("{e:?}"))?;
    }
    panic!("a ativação não terminou");
}

struct Board {
    runner: GameRunner,
    wayta: ObjectId,
    bear: ObjectId,
    rival: ObjectId,
}

fn board(pool: Vec<ManaUnit>) -> Board {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let wayta = s
        .add_creature_from_oracle(P0, "Wayta, Trainer Prodigy", 1, 4, WAYTA)
        .id();
    let bear = s.add_creature(P0, "Test Bear", 3, 3).id();
    let rival = s.add_creature(P1, "Test Rival", 2, 2).id();
    s.with_mana_pool(P0, pool);
    Board {
        runner: s.build(),
        wayta,
        bear,
        rival,
    }
}

#[test]
fn wayta_fight_between_two_own_creatures_costs_only_green() {
    let Board {
        mut runner,
        wayta,
        bear,
        ..
    } = board(mana(ManaType::Green, 1));
    activate_fight(&mut runner, wayta, [bear, wayta])
        .expect("com dois alvos seus, {G} paga a habilidade");
    let state = runner.state();
    // Luta: o Urso (3/3) causa 3 à Wayta (1/4), que causa 1 ao Urso.
    assert_eq!(state.objects[&wayta].damage_marked, 3);
    assert_eq!(state.objects[&bear].damage_marked, 1);
    assert!(state.players[0].mana_pool.is_empty());
}

#[test]
fn wayta_fight_against_an_opponents_creature_pays_full_cost() {
    // Controle: mirando a criatura do oponente não há desconto; só {G} não paga.
    let Board {
        mut runner,
        wayta,
        bear,
        rival,
    } = board(mana(ManaType::Green, 1));
    // Sem como pagar {2}{G}, a ativação é desfeita: nada luta, nada é pago.
    let _ = activate_fight(&mut runner, wayta, [bear, rival]);
    let state = runner.state();
    assert_eq!(state.objects[&rival].damage_marked, 0);
    assert_eq!(state.objects[&bear].damage_marked, 0);
    assert!(!state.objects[&wayta].tapped);
    assert_eq!(state.players[0].mana_pool.total(), 1);

    let Board {
        mut runner,
        wayta,
        bear,
        rival,
    } = board(
        mana(ManaType::Green, 1)
            .into_iter()
            .chain(mana(ManaType::Colorless, 2))
            .collect(),
    );
    activate_fight(&mut runner, wayta, [bear, rival]).expect("{2}{G} paga a habilidade cheia");
    let state = runner.state();
    assert!(state.players[0].mana_pool.is_empty());
    // O Urso (3/3) causa 3 à rival (2/2), que causa 2 ao Urso.
    assert_eq!(state.objects[&bear].damage_marked, 2);
}
