//! Relatos da mesa de 28/12/2026 (rodada das 19h UTC).

use engine::game::combat::AttackTarget;
use engine::game::effects::attach;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const GODSEND: &str = "Equipped creature gets +3/+3.\n\
Whenever equipped creature blocks or becomes blocked by one or more creatures, you may exile one of those creatures.\n\
Your opponents can't cast spells with the same name as a card exiled with Godsend.\n\
Equip {3}";
const DWARVEN_SOLDIER: &str = "Whenever this creature blocks or becomes blocked by one or more Orcs, this creature gets +0/+2 until end of turn.";

/// Ataque de P0 com `attacker`, bloqueado por `blockers`; para na primeira
/// espera que não é de rotina depois dos bloqueios.
fn block(runner: &mut GameRunner, attacker: ObjectId, blockers: &[ObjectId]) {
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![(attacker, AttackTarget::Player(P1))],
                        bands: vec![],
                    })
                    .expect("ataque");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: blockers.iter().map(|b| (*b, attacker)).collect(),
                    })
                    .expect("bloqueio");
                return;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            other => panic!("espera inesperada: {other:?}"),
        }
    }
    panic!("não chegou aos bloqueios");
}

/// Passa até a pergunta "você pode" e responde. Devolve quem respondeu.
fn answer_may(runner: &mut GameRunner, accept: bool) -> PlayerId {
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("resposta");
                return player;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            other => panic!("espera inesperada: {other:?}"),
        }
    }
    panic!("a Godsend não perguntou");
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

struct Board {
    runner: GameRunner,
    attacker: ObjectId,
    blockers: [ObjectId; 2],
    bystander: ObjectId,
    in_hand: ObjectId,
}

/// `holder` controla a Godsend, anexada ao atacante (P0) ou ao 1º bloqueador (P1).
fn godsend_board(holder: PlayerId) -> Board {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let attacker = scenario.add_creature(P0, "Hill Giant", 3, 3).id();
    let first = scenario.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let second = scenario.add_creature(P1, "Runeclaw Bear", 2, 2).id();
    let bystander = scenario.add_creature(P1, "Silvercoat Lion", 2, 2).id();
    let godsend = scenario
        .add_artifact_from_oracle(holder, "Godsend", GODSEND)
        .with_subtypes(vec!["Equipment"])
        .id();
    let in_hand = scenario
        .add_spell_to_hand_from_oracle(P1, "Runeclaw Bear", true, "Draw a card.")
        .id();
    let mut runner = scenario.build();
    let host = if holder == P0 { attacker } else { first };
    attach::attach_to(runner.state_mut(), godsend, host);
    Board {
        runner,
        attacker,
        blockers: [first, second],
        bystander,
        in_hand,
    }
}

/// Relato: a Godsend exilou a criatura equipada. Com dois bloqueadores, o dono
/// escolhe qual dos dois sai; a equipada e quem não bloqueou nem são opção.
#[test]
fn godsend_exiles_a_chosen_blocker_not_the_equipped_creature() {
    let mut b = godsend_board(P0);
    block(&mut b.runner, b.attacker, &b.blockers);
    assert_eq!(answer_may(&mut b.runner, true), P0);
    let WaitingFor::EffectZoneChoice { player, cards, .. } = b.runner.state().waiting_for.clone()
    else {
        panic!("esperava escolher, veio {:?}", b.runner.state().waiting_for);
    };
    assert_eq!(player, P0);
    let mut offered = cards.clone();
    offered.sort();
    let mut expected = b.blockers.to_vec();
    expected.sort();
    assert_eq!(offered, expected, "só os bloqueadores são opção");
    b.runner
        .act(GameAction::SelectCards {
            cards: vec![b.blockers[1]],
        })
        .expect("escolher o segundo bloqueador");
    assert_eq!(zone(&b.runner, b.blockers[1]), Zone::Exile);
    assert_eq!(zone(&b.runner, b.blockers[0]), Zone::Battlefield);
    assert_eq!(zone(&b.runner, b.attacker), Zone::Battlefield);
    assert_eq!(zone(&b.runner, b.bystander), Zone::Battlefield);

    // A carta exilada fica ligada à Godsend: o oponente não conjura outra igual.
    for _ in 0..8 {
        if matches!(b.runner.state().waiting_for, WaitingFor::Priority { player } if player == P1) {
            break;
        }
        b.runner.act(GameAction::PassPriority).expect("passar");
    }
    let offered = engine::ai_support::legal_actions(b.runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == b.in_hand));
    assert!(!offered, "mesmo nome da carta exilada: proibida");
}

/// O outro lado: a equipada bloqueia, e quem sai é o atacante.
#[test]
fn godsend_exiles_the_attacker_its_bearer_blocks() {
    let mut b = godsend_board(P1);
    let blockers = b.blockers;
    block(&mut b.runner, b.attacker, &blockers);
    assert_eq!(answer_may(&mut b.runner, true), P1);
    if let WaitingFor::EffectZoneChoice { cards, .. } = b.runner.state().waiting_for.clone() {
        assert_eq!(cards, vec![b.attacker]);
        b.runner
            .act(GameAction::SelectCards { cards })
            .expect("escolher o atacante");
    }
    assert_eq!(zone(&b.runner, b.attacker), Zone::Exile);
    assert_eq!(zone(&b.runner, blockers[0]), Zone::Battlefield);
    assert_eq!(zone(&b.runner, blockers[1]), Zone::Battlefield);
}

/// "You may": recusar não exila ninguém.
#[test]
fn godsend_declined_exiles_nothing() {
    let mut b = godsend_board(P0);
    let blockers = b.blockers;
    block(&mut b.runner, b.attacker, &blockers);
    answer_may(&mut b.runner, false);
    for id in [b.attacker, blockers[0], blockers[1]] {
        assert_eq!(zone(&b.runner, id), Zone::Battlefield);
    }
}

/// A equipada sai de campo com o gatilho na pilha: "those creatures" ainda são
/// os bloqueadores dela (CR 608.2h).
#[test]
fn godsend_still_names_the_blockers_after_its_bearer_left() {
    let mut b = godsend_board(P0);
    let blockers = b.blockers;
    block(&mut b.runner, b.attacker, &blockers);
    assert!(!b.runner.state().stack.is_empty(), "gatilho na pilha");
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(
        b.runner.state_mut(),
        b.attacker,
        Zone::Graveyard,
        &mut events,
    );
    answer_may(&mut b.runner, true);
    let WaitingFor::EffectZoneChoice { cards, .. } = b.runner.state().waiting_for.clone() else {
        panic!("esperava escolher, veio {:?}", b.runner.state().waiting_for);
    };
    assert_eq!(cards.len(), 2);
    assert!(blockers.iter().all(|id| cards.contains(id)));
}

/// "Blocks or becomes blocked by one or more Orcs": só com um Orc no bloqueio,
/// e uma vez só com dois.
#[test]
fn block_trigger_by_one_or_more_reads_the_creature_type() {
    let toughness_after = |types: [&str; 2]| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let soldier = scenario
            .add_creature_from_oracle(P0, "Dwarven Soldier", 2, 1, DWARVEN_SOLDIER)
            .id();
        let blockers = types.map(|kind| {
            scenario
                .add_creature(P1, kind, 0, 4)
                .with_subtypes(vec![kind])
                .id()
        });
        let mut runner = scenario.build();
        block(&mut runner, soldier, &blockers);
        runner.advance_until_stack_empty();
        runner.state().objects[&soldier].toughness
    };
    assert_eq!(toughness_after(["Goblin", "Elf"]), Some(1), "sem Orc");
    assert_eq!(toughness_after(["Goblin", "Orc"]), Some(3), "um Orc");
    assert_eq!(
        toughness_after(["Orc", "Orc"]),
        Some(3),
        "dois Orcs, um gatilho"
    );
}
