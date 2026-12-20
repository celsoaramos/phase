//! Cobertura do motor, bloco mec7 (sessão manual de 20/12/2026): cartas
//! pesadas que ficaram bloqueadas. Cada correção tem um teste que joga a carta
//! e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::combat::{
    build_declare_attackers_waiting_for, complete_attacker_proposal, validate_attack_declaration,
    AttackTarget, CombatTaxPosture,
};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType, ManaUnit};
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

// ── War's Toll ──────────────────────────────────────────────────────────────

const WARS_TOLL: &str = "Whenever an opponent taps a land for mana, tap all lands that player controls.\nIf a creature an opponent controls attacks, all creatures that opponent controls attack if able.";

struct TollBoard {
    runner: GameRunner,
    raiders: [ObjectId; 3],
}

/// War's Toll sob `toll_owner`; P1 é o jogador ativo, na declaração de
/// atacantes, com três criaturas que podem atacar.
fn toll_board(toll_owner: engine::types::player::PlayerId) -> TollBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::DeclareAttackers);
    let library: Vec<&str> = vec!["Island"; 10];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    s.add_enchantment_from_oracle(toll_owner, "War's Toll", WARS_TOLL);
    let raiders = [
        s.add_creature(P1, "Raider A", 2, 2).id(),
        s.add_creature(P1, "Raider B", 2, 2).id(),
        s.add_creature(P1, "Raider C", 2, 2).id(),
    ];
    let mut runner = s.build();
    runner.state_mut().turn_number = 2;
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    let prompt = build_declare_attackers_waiting_for(runner.state());
    runner.state_mut().waiting_for = prompt;
    TollBoard { runner, raiders }
}

fn at_p0(ids: &[ObjectId]) -> Vec<(ObjectId, AttackTarget)> {
    ids.iter()
        .map(|id| (*id, AttackTarget::Player(P0)))
        .collect()
}

#[test]
fn wars_toll_one_attacker_drags_every_creature_of_that_player_into_combat() {
    let board = toll_board(P0);
    let state = board.runner.state();
    let [a, b, c] = board.raiders;
    // CR 508.1d: atacar com uma ou duas desobedece a exigência das outras.
    assert!(validate_attack_declaration(state, &at_p0(&[a]), &[]).is_err());
    assert!(validate_attack_declaration(state, &at_p0(&[a, b]), &[]).is_err());
    // Nenhum atacante: a condição é falsa, a exigência é obedecida.
    assert!(validate_attack_declaration(state, &[], &[]).is_ok());
    assert!(validate_attack_declaration(state, &at_p0(&[a, b, c]), &[]).is_ok());

    // A IA que propõe atacar com uma completa o ataque com as outras duas.
    match complete_attacker_proposal(state, &at_p0(&[a]), &[], CombatTaxPosture::Refuse) {
        GameAction::DeclareAttackers { attacks, .. } => {
            let mut ids: Vec<ObjectId> = attacks.iter().map(|(id, _)| *id).collect();
            ids.sort();
            assert_eq!(ids, vec![a, b, c]);
        }
        other => panic!("expected DeclareAttackers, got {other:?}"),
    }
}

#[test]
fn wars_toll_declaring_through_the_engine_rejects_a_partial_attack() {
    let mut board = toll_board(P0);
    let [a, b, c] = board.raiders;
    let partial = board
        .runner
        .declare_attackers(&at_p0(&[a]))
        .expect_err("one attacker alone is illegal");
    assert!(format!("{partial:?}").contains("CR 508.1d"), "{partial:?}");
    board
        .runner
        .declare_attackers(&at_p0(&[a, b, c]))
        .expect("all three attack");
    let combat = board.runner.state().combat.as_ref().expect("combat");
    let mut attacking: Vec<ObjectId> = combat.attackers.iter().map(|at| at.object_id).collect();
    attacking.sort();
    assert_eq!(attacking, vec![a, b, c]);
}

#[test]
fn wars_toll_does_not_bind_its_own_controllers_creatures() {
    // Controle: a War's Toll é do próprio atacante; "an opponent controls" não
    // alcança as criaturas dele, e atacar com uma só é legal.
    let board = toll_board(P1);
    let [a, ..] = board.raiders;
    assert!(validate_attack_declaration(board.runner.state(), &at_p0(&[a]), &[]).is_ok());
}

#[test]
fn wars_toll_taps_every_land_of_an_opponent_who_taps_one_for_mana() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 10];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    s.add_enchantment_from_oracle(P0, "War's Toll", WARS_TOLL);
    let first = s.add_basic_land(P1, ManaColor::Green);
    let second = s.add_basic_land(P1, ManaColor::Green);
    let third = s.add_basic_land(P1, ManaColor::Green);
    let mine = s.add_basic_land(P0, ManaColor::Green);
    let mut runner = s.build();
    runner.state_mut().turn_number = 2;
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    let selection = grouped
        .get(&first)
        .into_iter()
        .flatten()
        .find_map(|action| match action {
            GameAction::TapLandForMana { selection } => Some(selection.clone()),
            _ => None,
        })
        .expect("the engine authors the land's mana selection");
    runner
        .act(GameAction::TapLandForMana { selection })
        .expect("tap the land");
    runner.pass_both_players();
    let tapped = |id: ObjectId| runner.state().objects[&id].tapped;
    assert!(tapped(first) && tapped(second) && tapped(third));
    // Controle: o terreno do dono da War's Toll não é tocado.
    assert!(!tapped(mine));
}
