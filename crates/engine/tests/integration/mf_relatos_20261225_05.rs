//! Relato da mesa, rodada de 25/12/2026 05h UTC.
//!
//! Tangle: "Prevent all combat damage that would be dealt this turn. Each attacking creature
//! doesn't untap during its controller's next untap step." The attackers untapped anyway: the
//! rule kept re-reading "attacking creature" in the untap step, where nothing attacks.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const TANGLE: &str = "Prevent all combat damage that would be dealt this turn.\n\
Each attacking creature doesn't untap during its controller's next untap step.";
const SPORE_CLOUD: &str = "Tap all blocking creatures. Prevent all combat damage that would be \
dealt this turn. Each attacking creature and each blocking creature doesn't untap during its \
controller's next untap step.";

/// Passes turns, declaring no attackers or blockers, until the next upkeep of `player`.
fn next_upkeep_of(runner: &mut GameRunner, player: PlayerId) {
    let turn = runner.state().turn_number;
    for _ in 0..200 {
        let state = runner.state();
        if state.turn_number > turn && state.active_player == player && state.phase == Phase::Upkeep
        {
            return;
        }
        match state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attackers");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blockers");
            }
            _ => runner.pass_both_players(),
        }
    }
    panic!("never reached the upkeep of {player:?}");
}

struct Board {
    runner: GameRunner,
    attacker: ObjectId,
    idle: ObjectId,
    blocker: ObjectId,
}

/// P0 attacks with one creature, P1 blocks it, and P1 casts `text` with both declared.
fn after_the_block(name: &str, text: &str) -> Board {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let attacker = scenario.add_creature(P0, "Attacker", 3, 3).id();
    let idle = scenario.add_creature(P0, "Idle", 2, 2).id();
    let blocker = scenario.add_creature(P1, "Blocker", 1, 1).id();
    scenario.with_library_top(P0, &["Island"; 8]);
    scenario.with_library_top(P1, &["Island"; 8]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, name, true, text)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attacks");
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        runner.pass_both_players();
    }
    runner
        .declare_blockers(&[(blocker, attacker)])
        .expect("blocks");
    runner
        .state_mut()
        .objects
        .get_mut(&idle)
        .expect("idle creature")
        .tapped = true;
    runner
        .act(engine::types::actions::GameAction::PassPriority)
        .expect("the active player passes");
    runner.cast(spell).resolve();
    Board {
        runner,
        attacker,
        idle,
        blocker,
    }
}

fn tapped(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].tapped
}

/// CR 502.3 + CR 611.2c: only the creature that was attacking stays tapped, and only once.
#[test]
fn tangle_keeps_the_attackers_tapped_through_one_untap_step() {
    let Board {
        mut runner,
        attacker,
        idle,
        blocker,
    } = after_the_block("Tangle", TANGLE);

    next_upkeep_of(&mut runner, P1);
    assert!(
        tapped(&runner, attacker),
        "the caster's untap step is not it"
    );
    next_upkeep_of(&mut runner, P0);
    assert!(tapped(&runner, attacker), "the attacker skips this untap");
    assert!(!tapped(&runner, idle), "a creature that stayed home untaps");
    assert!(!tapped(&runner, blocker));
    next_upkeep_of(&mut runner, P1);
    next_upkeep_of(&mut runner, P0);
    assert!(!tapped(&runner, attacker), "the lock covers one untap step");
}

/// Both halves of the pair are bound, each to its own controller's untap step.
#[test]
fn spore_cloud_keeps_attackers_and_blockers_tapped() {
    let Board {
        mut runner,
        attacker,
        idle,
        blocker,
    } = after_the_block("Spore Cloud", SPORE_CLOUD);

    assert!(tapped(&runner, blocker), "the blocker is tapped");
    next_upkeep_of(&mut runner, P1);
    assert!(tapped(&runner, blocker), "the blocker skips this untap");
    next_upkeep_of(&mut runner, P0);
    assert!(tapped(&runner, attacker), "the attacker skips this untap");
    assert!(!tapped(&runner, idle));
    next_upkeep_of(&mut runner, P1);
    assert!(!tapped(&runner, blocker), "the lock covers one untap step");
}
