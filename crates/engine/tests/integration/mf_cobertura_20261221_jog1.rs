//! Cobertura (faixa A, bloco jog1): cartas da fila jogadas pelo motor.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;

/// Plays out the rest of combat after attackers are declared: no blocks,
/// every optional "may" answered with `accept`, a color choice answered with
/// `color`, and any other prompt with its first legal action. Stops in the
/// second main phase with an empty stack.
fn finish_combat(runner: &mut GameRunner, accept: bool, color: &str) {
    for _ in 0..120 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        if matches!(st.waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("sem bloqueio");
            continue;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: color.to_string(),
            },
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::DecideOptionalEffect { accept: x } if *x == accept)
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for))
            }
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("o combate não terminou: {:?}", runner.state().waiting_for);
}

// ---------------------------------------------------------------------------
// Razorfield Ripper
// ---------------------------------------------------------------------------

const RAZORFIELD_RIPPER: &str = "Whenever this creature or equipped creature attacks, you get {E} (an energy counter), then it gets +X/+X until end of turn, where X is the amount of {E} you have.\nReconfigure—Pay {2} or {E}{E}{E}. (Pay {2} or {E}{E}{E}: Attach to target creature you control; or unattach from a creature. Reconfigure only as a sorcery. While attached, this isn't a creature.)";

/// Razorfield Ripper (3/3) of P0, holding `energy` {E}, attacks P1 alone.
/// Returns (its power after combat, P0's energy, P1's life).
fn razorfield_ripper(energy: u32) -> (i32, u32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Fundo A", "Fundo B"]);
    s.with_library_top(P1, &["Fundo C", "Fundo D"]);
    let ripper = s
        .add_creature(P0, "Razorfield Ripper", 3, 3)
        .from_oracle_text(RAZORFIELD_RIPPER)
        .id();
    let mut runner = s.build();
    runner.state_mut().players[0].energy = energy;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ripper, AttackTarget::Player(P1))])
        .expect("ataca");
    finish_combat(&mut runner, true, "");
    let st = runner.state();
    (
        st.objects[&ripper].power.expect("criatura"),
        st.players[0].energy,
        st.players[1].life,
    )
}

/// CR 107.14 + CR 122.1: com dois {E}, o ataque dá o terceiro e o Ripper fica
/// +3/+3 (6/6) — X lê a energia depois de ganhar a nova.
#[test]
fn razorfield_ripper_gets_plus_x_equal_to_energy_you_have() {
    assert_eq!(razorfield_ripper(2), (6, 3, 14));
}

/// Controle: sem energia guardada, X é só o {E} do próprio gatilho (4/4).
#[test]
fn razorfield_ripper_without_stored_energy_gets_only_plus_one() {
    assert_eq!(razorfield_ripper(0), (4, 1, 16));
}

