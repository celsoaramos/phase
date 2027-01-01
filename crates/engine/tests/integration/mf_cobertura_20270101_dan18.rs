//! Defeitos achados em partidas de Commander jogadas por robôs, e regras que faltavam.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::format::FormatConfig;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

/// Joga até `done`, sem atacar nem bloquear, com respostas próprias para os outros pedidos.
fn play_until(
    runner: &mut GameRunner,
    done: impl Fn(&GameRunner) -> bool,
    mut answer: impl FnMut(&GameRunner) -> Option<GameAction>,
) {
    for _ in 0..400 {
        if done(runner) {
            return;
        }
        let action = answer(runner).unwrap_or_else(|| match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        });
        runner.act(action).expect("legal");
    }
    panic!("never got there");
}

fn quiet(runner: &GameRunner) -> bool {
    matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && runner.state().stack.is_empty()
}

/// Chega à fase `phase` do turno de `player`, com a pilha já resolvida.
fn at(player: PlayerId, phase: Phase) -> impl Fn(&GameRunner) -> bool {
    move |runner| {
        quiet(runner) && runner.state().active_player == player && runner.state().phase == phase
    }
}

fn settle(runner: &mut GameRunner, answer: impl FnMut(&GameRunner) -> Option<GameAction>) {
    play_until(runner, quiet, answer);
}

fn libraries(scenario: &mut GameScenario, players: &[PlayerId]) {
    for player in players {
        for index in 0..12 {
            scenario.add_card_to_library_top(*player, &format!("Quiet Card {index}"));
        }
    }
}

fn colorless(amount: usize) -> Vec<ManaUnit> {
    pool(ManaType::Colorless, amount)
}

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn to_attack(runner: &mut GameRunner, player: PlayerId) {
    play_until(
        runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareAttackers { player: p, .. } if p == player),
        |_| None,
    );
}

fn attack(runner: &mut GameRunner, attacks: Vec<(ObjectId, AttackTarget)>) {
    runner
        .act(GameAction::DeclareAttackers {
            attacks,
            bands: vec![],
        })
        .expect("declares");
}

fn give(runner: &mut GameRunner, player: PlayerId, mana: Vec<ManaUnit>) {
    for unit in mana {
        runner.state_mut().players[usize::from(player.0)]
            .mana_pool
            .add(unit);
    }
}

// ---------------------------------------------------------------------------
// Ninjutsu que devolve um comandante
// ---------------------------------------------------------------------------

/// CR 702.49a + CR 903.9b: o dono do comandante devolvido escolhe entre a mão e a zona de comando,
/// e a ninja entra atacando nos dois casos.
#[test]
fn ninjutsu_returns_a_commander_to_either_zone() {
    for (choice, end) in [(0, Zone::Command), (1, Zone::Hand)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let general = scenario
            .add_creature(P0, "Quiet General", 2, 2)
            .commander()
            .id();
        let ninja = scenario
            .add_creature_to_hand(P0, "Quiet Ninja", 3, 1)
            .from_oracle_text_with_keywords(&["ninjutsu"], "Ninjutsu {1}")
            .id();
        let mut runner = scenario.build();
        runner.state_mut().format_config = FormatConfig::commander();
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(general, AttackTarget::Player(P1))]);
        play_until(&mut runner, at(P0, Phase::DeclareBlockers), |_| None);
        give(&mut runner, P0, pool(ManaType::Colorless, 1));
        runner
            .act(GameAction::ActivateNinjutsu {
                ninjutsu_object_id: ninja,
                creature_to_return: general,
            })
            .expect("ninjutsu");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::ReplacementChoice { .. } => {
                Some(GameAction::ChooseReplacement { index: choice })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, general), end);
        assert_eq!(zone(&runner, ninja), Zone::Battlefield);
        play_until(&mut runner, at(P0, Phase::EndCombat), |_| None);
        assert_eq!(runner.life(P1), 17);
        assert_eq!(runner.life(P2), 20);
    }
}
