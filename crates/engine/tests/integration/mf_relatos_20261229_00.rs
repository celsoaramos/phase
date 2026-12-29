//! Relatos da mesa de 28/12/2026 (rodada das 00h UTC).

use engine::game::combat::AttackTarget;
use engine::game::commander::{commander_tax, record_commander_cast};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const GEODE_GOLEM: &str = "Trample\n\
Whenever this creature deals combat damage to a player, you may cast your commander from the command zone without paying its mana cost. (You still pay any additional costs.)";

struct Board {
    runner: GameRunner,
    golem: ObjectId,
    commanders: Vec<ObjectId>,
}

/// Geode Golem de P0 no campo, sem mana nenhuma; `mine` comandantes de P0 e
/// um de P1 na zona de comando, todos de custo 6.
fn board(mine: usize, lands: usize) -> Board {
    board_with(mine, lands, "")
}

fn board_with(mine: usize, lands: usize, commander_text: &str) -> Board {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let golem = scenario
        .add_creature_from_oracle(P0, "Geode Golem", 5, 3, GEODE_GOLEM)
        .id();
    let mut commanders = Vec::new();
    for index in 0..mine {
        let id = scenario
            .add_creature_from_oracle(P0, ["Urza", "Mishra"][index], 4, 5, commander_text)
            .with_mana_cost(ManaCost::generic(6))
            .id();
        scenario.with_commander(id);
        commanders.push(id);
    }
    let theirs = scenario
        .add_creature(P1, "The Borg Queen", 4, 4)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    scenario.with_commander(theirs);
    for _ in 0..lands {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    Board {
        runner: scenario.build(),
        golem,
        commanders,
    }
}

/// Ataca com o Golem e passa até a primeira espera depois do dano.
fn connect(board: &mut Board) {
    let runner = &mut board.runner;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![(board.golem, AttackTarget::Player(P1))],
                        bands: vec![],
                    })
                    .expect("ataque");
            }
            WaitingFor::Priority { .. } if runner.state().phase != Phase::EndCombat => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            _ => return,
        }
    }
    panic!("o combate não terminou");
}

/// Aceita o "você pode"; devolve as cartas oferecidas.
fn accept(runner: &mut GameRunner) -> Vec<ObjectId> {
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::OptionalEffectChoice { player: P0, .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::DecideOptionalEffect { accept: true })
        .expect("aceitar");
    match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { cards, .. } => cards.clone(),
        other => panic!("faltou a escolha do comandante: {other:?}"),
    }
}

/// Relato: o Geode Golem causou 5 de dano de combate e o comandante não saiu
/// da zona de comando.
#[test]
fn geode_golem_casts_the_commander_for_free() {
    let mut board = board(1, 0);
    connect(&mut board);
    let commander = board.commanders[0];
    let runner = &mut board.runner;
    assert_eq!(accept(runner), [commander], "só o próprio comandante");
    runner
        .act(GameAction::SelectCards {
            cards: vec![commander],
        })
        .expect("escolher");
    assert_eq!(runner.state().objects[&commander].zone, Zone::Stack);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&commander].zone, Zone::Battlefield);
    assert_eq!(
        commander_tax(runner.state(), commander),
        2,
        "conta a conjuração"
    );
}

/// CR 903.8: o imposto é custo adicional, então continua sendo pago; sem mana
/// para ele, não há o que oferecer.
#[test]
fn geode_golem_still_charges_the_commander_tax() {
    for lands in [0, 2] {
        let mut board = board(1, lands);
        let commander = board.commanders[0];
        record_commander_cast(board.runner.state_mut(), commander);
        connect(&mut board);
        let runner = &mut board.runner;
        if lands == 0 {
            assert!(
                matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
                "{:?}",
                runner.state().waiting_for
            );
            assert_eq!(runner.state().objects[&commander].zone, Zone::Command);
            continue;
        }
        accept(runner);
        runner
            .act(GameAction::SelectCards {
                cards: vec![commander],
            })
            .expect("escolher");
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&commander].zone, Zone::Battlefield);
        let tapped = runner
            .state()
            .objects
            .values()
            .filter(|object| object.tapped && object.name == "Island")
            .count();
        assert_eq!(tapped, 2, "o imposto de {{2}}");
    }
}

/// A Urza do relato tem afinidade: com o Golem em campo o imposto cai para {1}.
#[test]
fn an_affinity_commander_pays_the_reduced_tax() {
    let mut board = board_with(1, 1, "Affinity for creatures");
    let commander = board.commanders[0];
    record_commander_cast(board.runner.state_mut(), commander);
    connect(&mut board);
    let runner = &mut board.runner;
    accept(runner);
    runner
        .act(GameAction::SelectCards {
            cards: vec![commander],
        })
        .expect("escolher");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&commander].zone, Zone::Battlefield);
}

/// Com dois comandantes (Partner), escolhe-se um; recusar não conjura nada.
#[test]
fn geode_golem_offers_either_partner_and_may_be_declined() {
    let mut picked = board(2, 0);
    connect(&mut picked);
    let runner = &mut picked.runner;
    assert_eq!(accept(runner).len(), 2);
    let second = picked.commanders[1];
    runner
        .act(GameAction::SelectCards {
            cards: vec![second],
        })
        .expect("escolher");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&second].zone, Zone::Battlefield);
    assert_eq!(
        runner.state().objects[&picked.commanders[0]].zone,
        Zone::Command
    );

    let mut declined = board(1, 0);
    connect(&mut declined);
    declined
        .runner
        .act(GameAction::DecideOptionalEffect { accept: false })
        .expect("recusar");
    declined.runner.advance_until_stack_empty();
    assert_eq!(
        declined.runner.state().objects[&declined.commanders[0]].zone,
        Zone::Command
    );
}
