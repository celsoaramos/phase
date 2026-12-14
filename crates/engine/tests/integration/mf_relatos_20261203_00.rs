//! Relatos da mesa de 03/12/2026.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const PLUMB_THE_FORBIDDEN: &str = "As an additional cost to cast this spell, you may sacrifice \
one or more creatures. When you do, copy this spell for each creature sacrificed this way.\nYou \
draw a card and lose 1 life.";

/// Casts Plumb the Forbidden sacrificing `sacrifices` of the given creatures and resolves
/// everything. Returns the cards drawn and the life lost.
fn cast_plumb(sacrifices: usize) -> (usize, i32, Vec<Zone>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creatures: Vec<ObjectId> = (0..3)
        .map(|i| scenario.add_creature(P0, &format!("Zombie {i}"), 2, 2).id())
        .collect();
    let plumb = scenario
        .add_spell_to_hand_from_oracle(P0, "Plumb the Forbidden", true, PLUMB_THE_FORBIDDEN)
        .id();
    for i in 0..5 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    for _ in 0..2 {
        runner.state_mut().players[P0.0 as usize]
            .mana_pool
            .add(ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]));
    }
    let hand_before = runner.state().players[P0.0 as usize].hand.len();
    let life_before = runner.life(P0);

    let card_id = runner.state().objects[&plumb].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: plumb,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Plumb the Forbidden");
    let mut paid = 0;
    drive(&mut runner, &creatures, sacrifices, &mut paid);
    runner.advance_until_stack_empty();
    assert_eq!(
        paid, sacrifices,
        "reach-guard: every sacrifice was offered and paid"
    );

    let hand_after = runner.state().players[P0.0 as usize].hand.len();
    // The cast card left the hand; every resolution (spell and copies) draws one.
    let drawn = hand_after + 1 - hand_before;
    let zones = creatures
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect();
    (drawn, life_before - runner.life(P0), zones)
}

fn drive(runner: &mut GameRunner, creatures: &[ObjectId], sacrifices: usize, paid: &mut usize) {
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                let pay = *paid < sacrifices;
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: usize::from(!pay),
                    })
                    .expect("optional cost decision");
            }
            // Fork: v0.145 asks "one or more" as ONE selection of every
            // creature to sacrifice (an object-count requirement).
            WaitingFor::PayCost { .. } => {
                let picks = creatures[*paid..sacrifices.max(*paid + 1)].to_vec();
                *paid += picks.len();
                runner
                    .act(GameAction::SelectCards { cards: picks })
                    .expect("sacrifice the creatures");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("mana payment");
            }
            WaitingFor::OrderTriggers { triggers, .. } => {
                runner
                    .act(GameAction::OrderTriggers {
                        order: (0..triggers.len()).collect(),
                    })
                    .expect("trigger order");
            }
            _ => return,
        }
    }
}

/// Plumb the Forbidden (relato de 01/12/2026): sacrificing two creatures copies the spell
/// twice, so its controller draws three cards and loses 3 life.
#[test]
fn plumb_the_forbidden_copies_for_each_creature_sacrificed() {
    let (drawn, lost, zones) = cast_plumb(2);
    assert_eq!(
        zones,
        vec![Zone::Graveyard, Zone::Graveyard, Zone::Battlefield]
    );
    assert_eq!(drawn, 3);
    assert_eq!(lost, 3);
}

/// Declining the optional sacrifice casts Plumb the Forbidden alone: one card, 1 life.
#[test]
fn plumb_the_forbidden_without_sacrifice_resolves_once() {
    let (drawn, lost, zones) = cast_plumb(0);
    assert!(zones.iter().all(|zone| *zone == Zone::Battlefield));
    assert_eq!(drawn, 1);
    assert_eq!(lost, 1);
}
