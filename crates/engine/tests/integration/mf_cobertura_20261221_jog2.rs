//! Cobertura (faixa A, bloco jog2): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

/// Passes priority and answers every optional prompt with `accept(player)`
/// until the stack is empty. Returns the players that were offered a choice,
/// in order.
fn drive(runner: &mut GameRunner, accept: &dyn Fn(PlayerId) -> bool) -> Vec<PlayerId> {
    let mut offered = Vec::new();
    for _ in 0..200 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("passar prioridade");
            }
            WaitingFor::OptionalEffectChoice { player, .. }
            | WaitingFor::OpponentMayChoice { player, .. } => {
                offered.push(player);
                runner
                    .act(GameAction::DecideOptionalEffect {
                        accept: accept(player),
                    })
                    .expect("responder à oferta");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    panic!("a pilha não esvaziou");
}

// ---------------------------------------------------------------------------
// Tempt with Mayhem
// ---------------------------------------------------------------------------

const TEMPT_WITH_MAYHEM: &str = "Tempting offer — Choose target instant or sorcery spell. Each opponent may copy that spell and may choose new targets for the copy they control. You copy that spell once plus an additional time for each opponent who copied the spell this way. You may choose new targets for the copies you control.";

/// Constructed untargeted instant: whoever controls a copy gains the life, so
/// each player's total counts the copies that player controlled.
const TONIC: &str = "You gain 3 life.";

/// Three players. P0 casts the tonic, then Tempt with Mayhem targeting it.
/// Returns the life totals of P0, P1 and P2 once everything resolved, after
/// checking that each opponent was offered the copy exactly once.
fn tempt_with_mayhem(accept: &dyn Fn(PlayerId) -> bool) -> [i32; 3] {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let tonic = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Tonic", true, TONIC)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let tempt = scenario
        .add_spell_to_hand_from_oracle(P0, "Tempt with Mayhem", true, TEMPT_WITH_MAYHEM)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(tonic).commit();
    runner.cast(tempt).target_objects(&[tonic]).commit();
    let offered = drive(&mut runner, accept);
    assert_eq!(offered, vec![P1, P2], "cada oponente recebe a oferta");
    let state = runner.state();
    [P0, P1, P2].map(|player| state.players[player.0 as usize].life)
}

/// CR 707.10 + CR 608.2c: both opponents copy, so P0 copies 1 + 2 = 3 times.
/// P0: original + 3 copies = 12 life; each opponent: their own copy = 3 life.
#[test]
fn tempt_with_mayhem_both_opponents_copy() {
    assert_eq!(tempt_with_mayhem(&|_| true), [32, 23, 23]);
}

/// Only P1 copies: P0 copies 1 + 1 = 2 times (original + 2 copies = 9 life).
#[test]
fn tempt_with_mayhem_one_opponent_copies() {
    assert_eq!(tempt_with_mayhem(&|player| player == P1), [29, 23, 20]);
}

/// Control: no opponent copies, so P0 still copies the spell once
/// (original + 1 copy = 6 life) and nobody else gains life.
#[test]
fn tempt_with_mayhem_no_opponent_copies_still_copies_once() {
    assert_eq!(tempt_with_mayhem(&|_| false), [26, 20, 20]);
}

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// CR 707.10c: "may choose new targets for the copy they control" — the
/// opponent who copies Shock (aimed at that opponent) answers its own retarget
/// prompt and sends the copy at P0; P0 keeps the targets of its two copies.
#[test]
fn tempt_with_mayhem_opponent_retargets_its_copy() {
    use engine::types::ability::TargetRef;

    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let tempt = scenario
        .add_spell_to_hand_from_oracle(P0, "Tempt with Mayhem", true, TEMPT_WITH_MAYHEM)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(shock).target_players(&[P1]).commit();
    runner.cast(tempt).target_objects(&[shock]).commit();

    let mut retarget_prompts = Vec::new();
    for _ in 0..200 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. }
            | WaitingFor::OpponentMayChoice { player, .. } => GameAction::DecideOptionalEffect {
                accept: player == P1,
            },
            WaitingFor::CopyRetarget { player, .. } => {
                retarget_prompts.push(player);
                if player == P1 {
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P0)),
                    }
                } else {
                    GameAction::KeepAllCopyTargets
                }
            }
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert!(runner.state().stack.is_empty(), "a pilha esvaziou");
    assert_eq!(
        retarget_prompts,
        vec![P1, P0, P0],
        "P1 redireciona a cópia dela; P0 decide nas duas cópias dele"
    );
    let life = |player: PlayerId| runner.state().players[player.0 as usize].life;
    assert_eq!(life(P0), 18, "a cópia de P1 foi redirecionada para P0");
    assert_eq!(life(P1), 14, "o Shock original e as duas cópias de P0");
    assert_eq!(life(P2), 20);
}
