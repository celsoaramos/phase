//! Cobertura de cartas, 02/01/2027: X definido pelas cartas de um oponente escolhido no anúncio
//! (Bargaining Table, Spoils of War).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastOpponentChoicePurpose, CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const TABLE: &str = "{X}, {T}: Draw a card. X is the number of cards in an opponent's hand.";
const SPOILS: &str = "X is the number of artifact and/or creature cards in an opponent's \
                      graveyard as you cast this spell.\nDistribute X +1/+1 counters among any \
                      number of target creatures.";

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn library(scenario: &mut GameScenario, player: PlayerId) {
    for index in 0..8 {
        scenario.add_card_to_library_top(player, &format!("Quiet Card {index}"));
    }
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|object| object.zone == Zone::Hand && object.owner == player)
        .count()
}

fn mana_left(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].mana_pool.total()
}

fn counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Responde os pedidos até a pilha esvaziar: `opponent` no anúncio, `creature` como alvo e
/// destino de todos os marcadores.
fn settle(runner: &mut GameRunner, opponent: PlayerId, creature: Option<ObjectId>) {
    let mut aimed = false;
    for _ in 0..60 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseGiftRecipient { .. } => GameAction::ChooseGiftRecipient { opponent },
            WaitingFor::TargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let target = creature.map(TargetRef::Object).filter(|target| {
                    !aimed
                        && target_slots[selection.current_slot]
                            .legal_targets
                            .contains(target)
                });
                aimed |= target.is_some();
                GameAction::ChooseTarget { target }
            }
            WaitingFor::DistributeAmong { total, targets, .. } => GameAction::DistributeAmong {
                distribution: vec![(targets[0].clone(), *total)],
            },
            // CR 601.2g + CR 601.2h: X is already locked, so the pool pays {X}{B} as it stands.
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("never settled");
}

fn table_game(players: u8, floating: usize) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(players, 7);
    scenario.at_phase(Phase::PreCombatMain);
    library(&mut scenario, P0);
    let table = scenario
        .add_artifact_from_oracle(P0, "Bargaining Table", TABLE)
        .id();
    scenario.with_cards_in_hand(P1, &["Quiet One", "Quiet Two", "Quiet Three"]);
    if players > 2 {
        scenario.with_cards_in_hand(P2, &["A", "B", "C", "D", "E"]);
    }
    scenario.with_mana_pool(P0, pool(ManaType::Colorless, floating));
    (scenario.build(), table)
}

fn activate_table(runner: &mut GameRunner, table: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: table,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 601.2b + CR 602.2b + CR 115.10a: com dois oponentes, o controlador escolhe no anúncio de
/// quem é a mão que define X, e paga esse X. Escolher a mão de 3 deixa 2 de 5; a de 5, nada.
#[test]
fn bargaining_table_names_the_opponent_whose_hand_sets_x() {
    for (opponent, left) in [(P1, 2), (P2, 0)] {
        let (mut runner, table) = table_game(3, 5);
        assert!(activate_table(&mut runner, table));
        let WaitingFor::ChooseGiftRecipient {
            candidates,
            purpose,
            ..
        } = &runner.state().waiting_for
        else {
            panic!(
                "expected the opponent choice, got {:?}",
                runner.state().waiting_for
            );
        };
        assert_eq!(candidates, &vec![P1, P2]);
        assert!(matches!(purpose, CastOpponentChoicePurpose::DefinedX));
        settle(&mut runner, opponent, None);
        assert_eq!(hand_size(&runner, P0), 1);
        assert_eq!(mana_left(&runner, P0), left);
    }
}

/// CR 601.2b + CR 602.2b: um jogador fora da lista de oponentes escolhíveis é recusado.
#[test]
fn bargaining_table_refuses_a_player_who_is_not_an_opponent() {
    let (mut runner, table) = table_game(3, 5);
    assert!(activate_table(&mut runner, table));
    assert!(runner
        .act(GameAction::ChooseGiftRecipient { opponent: P0 })
        .is_err());
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::ChooseGiftRecipient { .. }
    ));
}

/// CR 602.2b + CR 601.2f: sem mana para a mão menor de oponente, nem se chega a escolher.
#[test]
fn bargaining_table_is_refused_when_no_opponent_is_affordable() {
    let (mut runner, table) = table_game(3, 2);
    assert!(!activate_table(&mut runner, table));
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
}

/// CR 601.2b: com um só oponente, ele é o escolhido sem pergunta.
#[test]
fn bargaining_table_with_one_opponent_asks_nothing() {
    let (mut runner, table) = table_game(2, 4);
    assert!(activate_table(&mut runner, table));
    settle(&mut runner, P1, None);
    assert_eq!(hand_size(&runner, P0), 1);
    assert_eq!(mana_left(&runner, P0), 1);
}

fn spoils_game() -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let spoils = scenario
        .add_spell_to_hand_from_oracle(P0, "Spoils of War", false, SPOILS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Black],
            generic: 0,
        })
        .id();
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    scenario.add_creature(P1, "Late Rival", 1, 1);
    scenario.add_creature_to_graveyard(P1, "Fallen One", 1, 1);
    scenario.add_artifact_to_graveyard(P1, "Broken Relic");
    scenario.add_land_to_graveyard(P1, "Lost Field");
    for index in 0..4 {
        scenario.add_creature_to_graveyard(P2, &format!("Fallen {index}"), 1, 1);
    }
    scenario.with_mana_pool(P0, pool(ManaType::Black, 6));
    (scenario.build(), spoils, bear)
}

/// CR 601.2b + CR 107.3: X é contado no cemitério do oponente escolhido ao conjurar (só
/// artefatos e criaturas), e os marcadores são esse X; a mágica custa X mais {B}.
#[test]
fn spoils_of_war_counts_the_named_opponents_graveyard() {
    for (opponent, x) in [(P1, 2u32), (P2, 4)] {
        let (mut runner, spoils, bear) = spoils_game();
        let card_id = runner.state().objects[&spoils].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spoils,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("casts");
        let WaitingFor::ChooseGiftRecipient {
            candidates,
            purpose,
            ..
        } = &runner.state().waiting_for
        else {
            panic!(
                "expected the opponent choice, got {:?}",
                runner.state().waiting_for
            );
        };
        assert_eq!(candidates, &vec![P1, P2]);
        assert!(matches!(purpose, CastOpponentChoicePurpose::DefinedX));
        settle(&mut runner, opponent, Some(bear));
        assert_eq!(counters(&runner, bear), x);
        assert_eq!(mana_left(&runner, P0), 6 - 1 - x as usize);
        assert_eq!(runner.state().objects[&spoils].zone, Zone::Graveyard);
    }
}

/// CR 601.2b: X é fixado ao conjurar; uma criatura que chega ao cemitério do oponente com a
/// mágica já na pilha não o muda.
#[test]
fn spoils_of_war_keeps_the_x_it_was_cast_with() {
    let (mut runner, spoils, bear) = spoils_game();
    let card_id = runner.state().objects[&spoils].card_id;
    let late = runner
        .state()
        .objects
        .values()
        .find(|object| object.name == "Late Rival")
        .map(|object| object.id)
        .expect("rival");
    runner
        .act(GameAction::CastSpell {
            object_id: spoils,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
    runner
        .act(GameAction::ChooseGiftRecipient { opponent: P1 })
        .expect("names P1");
    settle_until_on_stack(&mut runner, bear);
    assert_eq!(runner.state().objects[&spoils].zone, Zone::Stack);
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), late, Zone::Graveyard, &mut events);
    settle(&mut runner, P1, Some(bear));
    assert_eq!(counters(&runner, bear), 2);
}

/// Declara o alvo e paga, parando com a mágica na pilha.
fn settle_until_on_stack(runner: &mut GameRunner, bear: ObjectId) {
    let mut aimed = false;
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => return,
            WaitingFor::TargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let target = Some(TargetRef::Object(bear)).filter(|target| {
                    !aimed
                        && target_slots[selection.current_slot]
                            .legal_targets
                            .contains(target)
                });
                aimed |= target.is_some();
                GameAction::ChooseTarget { target }
            }
            WaitingFor::DistributeAmong { total, targets, .. } => GameAction::DistributeAmong {
                distribution: vec![(targets[0].clone(), *total)],
            },
            // CR 601.2g + CR 601.2h: X is already locked, so the pool pays {X}{B} as it stands.
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("never reached the stack");
}

/// CR 601.2b + CR 107.3c: com um só oponente não há pergunta; X vem do cemitério dele e o
/// {X} do custo é pago com esse valor.
#[test]
fn spoils_of_war_with_one_opponent_pays_x_from_its_graveyard() {
    let mut scenario = GameScenario::new_n_player(2, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let spoils = scenario
        .add_spell_to_hand_from_oracle(P0, "Spoils of War", false, SPOILS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Black],
            generic: 0,
        })
        .id();
    let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    scenario.add_creature_to_graveyard(P1, "Fallen One", 1, 1);
    scenario.add_artifact_to_graveyard(P1, "Broken Relic");
    scenario.with_mana_pool(P0, pool(ManaType::Black, 6));
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spoils].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spoils,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ));
    settle(&mut runner, P1, Some(bear));
    assert_eq!(counters(&runner, bear), 2);
    assert_eq!(mana_left(&runner, P0), 3);
}
