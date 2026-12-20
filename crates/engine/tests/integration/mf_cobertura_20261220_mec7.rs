//! Cobertura do motor, bloco mec7 (sessão manual de 20/12/2026): cartas
//! pesadas que ficaram bloqueadas. Cada correção tem um teste que joga a carta
//! e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::game_state::GameState;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

// ── Agrus Kos, Eternal Soldier ──────────────────────────────────────────────

const AGRUS: &str = "Vigilance\nWhenever Agrus Kos becomes the target of an ability that targets only it, you may pay {1}{R/W}. If you do, copy that ability for each other creature you control that ability could target. Each copy targets a different one of those creatures.";

const ONE_TARGET: &str = "{T}: Put a +1/+1 counter on target creature.";
const TWO_TARGETS: &str = "{T}: Put a +1/+1 counter on each of up to two target creatures.";

struct AgrusBoard {
    runner: GameRunner,
    agrus: ObjectId,
    trainer: ObjectId,
    pair_trainer: ObjectId,
    bear: ObjectId,
    ogre: ObjectId,
}

fn white() -> ManaUnit {
    ManaUnit::new(ManaType::White, ObjectId(0), false, vec![])
}

/// P0 com Agrus Kos, uma criatura com "{T}: +1/+1 em criatura alvo", outra com
/// a versão de dois alvos e um urso; P1 com um ogro. Dois {W} na reserva.
fn agrus_board() -> AgrusBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 10];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    s.with_mana_pool(P0, vec![white(), white()]);
    let agrus = s
        .add_creature_from_oracle(P0, "Agrus Kos, Eternal Soldier", 3, 4, AGRUS)
        .id();
    let trainer = s
        .add_creature_from_oracle(P0, "Field Trainer", 1, 1, ONE_TARGET)
        .id();
    let pair_trainer = s
        .add_creature_from_oracle(P0, "Pair Trainer", 1, 1, TWO_TARGETS)
        .id();
    let bear = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let ogre = s.add_creature(P1, "Gray Ogre", 2, 2).id();
    let mut runner = s.build();
    runner.state_mut().turn_number = 2;
    runner.state_mut().active_player = P0;
    runner.state_mut().priority_player = P0;
    AgrusBoard {
        runner,
        agrus,
        trainer,
        pair_trainer,
        bear,
        ogre,
    }
}

fn counters(state: &GameState, id: ObjectId) -> u32 {
    state.objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

fn white_left(state: &GameState) -> usize {
    state.players[0].mana_pool.count_color(ManaType::White)
}

#[test]
fn agrus_kos_copies_the_ability_for_each_other_creature_it_could_target() {
    let mut board = agrus_board();
    let (agrus, trainer, pair, bear, ogre) = (
        board.agrus,
        board.trainer,
        board.pair_trainer,
        board.bear,
        board.ogre,
    );
    let outcome = board
        .runner
        .activate(trainer, 0)
        .target_object(agrus)
        .accept_optional()
        .resolve();
    let state = outcome.state();
    assert_eq!(counters(state, agrus), 1, "a habilidade original");
    assert_eq!(counters(state, bear), 1, "cópia no urso");
    assert_eq!(counters(state, trainer), 1, "cópia na própria fonte");
    assert_eq!(counters(state, pair), 1, "cópia na outra criatura");
    assert_eq!(
        counters(state, ogre),
        0,
        "criatura do oponente fica de fora"
    );
    assert_eq!(white_left(state), 0, "o {{1}}{{R/W}} foi pago");
    assert!(state.stack.is_empty());
}

#[test]
fn agrus_kos_declined_payment_copies_nothing() {
    let mut board = agrus_board();
    let (agrus, trainer, bear) = (board.agrus, board.trainer, board.bear);
    let outcome = board
        .runner
        .activate(trainer, 0)
        .target_object(agrus)
        .decline_optional()
        .resolve();
    let state = outcome.state();
    assert_eq!(counters(state, agrus), 1);
    assert_eq!(counters(state, bear), 0, "sem pagar, sem cópia");
    assert_eq!(counters(state, trainer), 0);
    assert_eq!(white_left(state), 2, "nada foi pago");
}

#[test]
fn agrus_kos_ignores_an_ability_aimed_elsewhere() {
    let mut board = agrus_board();
    let (agrus, trainer, bear) = (board.agrus, board.trainer, board.bear);
    let outcome = board
        .runner
        .activate(trainer, 0)
        .target_object(bear)
        .accept_optional()
        .resolve();
    let state = outcome.state();
    assert_eq!(counters(state, bear), 1);
    assert_eq!(counters(state, agrus), 0);
    assert_eq!(
        counters(state, trainer),
        0,
        "Agrus Kos não é alvo: sem gatilho"
    );
    assert_eq!(white_left(state), 2);
}

#[test]
fn agrus_kos_ignores_an_ability_with_a_second_target() {
    let mut board = agrus_board();
    let (agrus, pair, bear, trainer) = (board.agrus, board.pair_trainer, board.bear, board.trainer);
    let outcome = board
        .runner
        .activate(pair, 0)
        .target_objects(&[agrus, bear])
        .accept_optional()
        .resolve();
    let state = outcome.state();
    assert_eq!(counters(state, agrus), 1);
    assert_eq!(counters(state, bear), 1);
    assert_eq!(
        counters(state, trainer),
        0,
        "a habilidade não mira só Agrus Kos: sem cópia"
    );
    assert_eq!(white_left(state), 2);
}
