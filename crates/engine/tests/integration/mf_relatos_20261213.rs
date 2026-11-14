//! Relatos da mesa de 13/12/2026, rodada das 00h UTC (MagicFinder).

use engine::game::ability_utils::build_resolved_from_def_with_targets;
use engine::game::effects::resolve_ability_chain;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::parser::oracle_effect::parse_effect_chain;
use engine::types::ability::AbilityKind;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const ELDER_DRAGON_WAR: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\n\
I — This Saga deals 2 damage to each creature and each opponent.\n\
II — Discard any number of cards, then draw that many cards.\n\
III — Create a 4/4 red Dragon creature token with flying.";

fn hand_len(runner: &GameRunner) -> usize {
    runner.state().players[0].hand.len()
}

/// The Elder Dragon War chapter II (relato 4897f2f1, checked: the engine was right): discarding
/// two cards draws two.
#[test]
fn elder_dragon_war_chapter_two_draws_that_many() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let saga = {
        let mut b =
            scenario.add_enchantment_from_oracle(P0, "The Elder Dragon War", ELDER_DRAGON_WAR);
        b.with_subtypes(vec!["Saga"]);
        b.id()
    };
    for i in 0..4 {
        scenario.add_card_to_hand(P0, &format!("Hand Card {i}"));
    }
    for i in 0..8 {
        scenario.add_card_to_library_top(P0, &format!("P0 Library {i}"));
        scenario.add_card_to_library_top(P1, &format!("P1 Library {i}"));
    }
    let mut runner = scenario.build();
    let def = parse_effect_chain(
        "Discard any number of cards, then draw that many cards.",
        AbilityKind::Spell,
    );
    let resolved = build_resolved_from_def_with_targets(&def, saga, P0, vec![]);
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &resolved, &mut events, 0).expect("chapter II");
    let WaitingFor::DiscardChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "chapter II asks for the discard: {:?}",
            runner.state().waiting_for
        );
    };
    let before = hand_len(&runner);
    let chosen: Vec<_> = cards.iter().take(2).copied().collect();
    runner
        .act(GameAction::SelectCards {
            cards: chosen.clone(),
        })
        .expect("discard two");
    runner.advance_until_stack_empty();
    for id in &chosen {
        assert_eq!(runner.state().objects[id].zone, Zone::Graveyard);
    }
    assert_eq!(hand_len(&runner), before, "discarded two, drew two");
}

const NICANZIL: &str = "Whenever a creature you control explores a land card, you may put a land card from your hand onto the battlefield tapped.\n\
Whenever a creature you control explores a nonland card, put a +1/+1 counter on Nicanzil.";

const EXPLORER: &str = "When this creature enters, it explores.";

fn plus_one(runner: &GameRunner, id: engine::types::identifiers::ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Answer the explore's nonland DigChoice (put it back) and any optional prompt, until
/// the stack is empty. `accept` answers "you may" prompts.
fn settle(runner: &mut GameRunner, accept: bool) {
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice { cards, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(1).collect(),
                    })
                    .expect("keep on top");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("optional");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(1).collect(),
                    })
                    .expect("choose land");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
}

/// Nicanzil, Current Conductor (relato 63efbd8a): a creature that explores a NONLAND
/// card puts a +1/+1 counter on Nicanzil; a land card does not.
#[test]
fn nicanzil_counter_when_creature_explores_nonland() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nicanzil = scenario
        .add_creature_from_oracle(P0, "Nicanzil, Current Conductor", 2, 3, NICANZIL)
        .id();
    let explorer = scenario
        .add_creature_to_hand_from_oracle(P0, "Explorer Merfolk", 1, 1, EXPLORER)
        .id();
    for i in 0..3 {
        scenario.add_card_to_library_top(P1, &format!("P1 Library {i}"));
    }
    scenario.add_card_to_library_top(P0, "Nonland Spell");
    let mut runner = scenario.build();
    let _ = runner.cast(explorer).resolve();
    settle(&mut runner, true);
    assert_eq!(
        plus_one(&runner, explorer),
        1,
        "the explorer got its explore counter"
    );
    assert_eq!(
        plus_one(&runner, nicanzil),
        1,
        "Nicanzil got a counter for the nonland explore"
    );
}

/// Exploring a LAND card triggers the other ability (put a land from hand), not the counter.
#[test]
fn nicanzil_land_explore_offers_land_from_hand() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nicanzil = scenario
        .add_creature_from_oracle(P0, "Nicanzil, Current Conductor", 2, 3, NICANZIL)
        .id();
    let explorer = scenario
        .add_creature_to_hand_from_oracle(P0, "Explorer Merfolk", 1, 1, EXPLORER)
        .id();
    let hand_land = scenario.add_land_to_hand(P0, "Hand Forest").id();
    for i in 0..3 {
        scenario.add_card_to_library_top(P1, &format!("P1 Library {i}"));
    }
    let top_land = scenario.add_land_to_library_top(P0, "Top Forest").id();
    let mut runner = scenario.build();
    let _ = runner.cast(explorer).accept_optional().resolve();
    settle(&mut runner, true);
    assert_eq!(
        runner.state().objects[&top_land].zone,
        Zone::Hand,
        "explored land went to hand"
    );
    assert_eq!(
        plus_one(&runner, nicanzil),
        0,
        "no counter for a land explore"
    );
    assert_eq!(
        runner.state().objects[&hand_land].zone,
        Zone::Battlefield,
        "a land card from hand was put onto the battlefield"
    );
}
