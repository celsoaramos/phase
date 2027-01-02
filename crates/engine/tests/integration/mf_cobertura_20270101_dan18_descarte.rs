//! CR 514.1: o descarte da limpeza é oferecido sem jogar o resto do turno uma vez para cada
//! combinação, e a lista continua a mesma.

use engine::ai_support::legal_actions;
use engine::game::engine::apply;
use engine::game::perf_counters::snapshot;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;

/// Nove cartas na mão, uma com loucura, e um gatilho de descarte na mesa: as 36 duplas, todas e só
/// elas, e cada uma é aceita pelo motor.
#[test]
fn the_cleanup_discard_offers_every_pair_without_playing_it_out() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for index in 0..12 {
            scenario.add_card_to_library_top(player, &format!("Quiet Card {index}"));
        }
    }
    scenario.add_enchantment_from_oracle(
        P0,
        "Quiet Regret",
        "Whenever you discard a card, each opponent loses 1 life.",
    );
    scenario
        .add_creature_to_hand(P0, "Quiet Rager", 2, 2)
        .from_oracle_text_with_keywords(&["madness"], "Madness {1}");
    scenario.with_cards_in_hand(P0, &["A", "B", "C", "D", "E", "F", "G", "H"]);
    let mut runner = scenario.build();
    for _ in 0..200 {
        let action = match &runner.state().waiting_for {
            WaitingFor::DiscardToHandSize { .. } => break,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("legal");
    }
    let WaitingFor::DiscardToHandSize { cards, count, .. } = runner.state().waiting_for.clone()
    else {
        panic!("{:?}", runner.state().waiting_for);
    };
    assert_eq!((cards.len(), count), (9, 2));
    let before = snapshot().state_clone_for_legality;
    let offers = legal_actions(runner.state());
    assert_eq!(snapshot().state_clone_for_legality, before);

    let mut offered: Vec<Vec<_>> = offers
        .iter()
        .map(|offer| match offer {
            GameAction::SelectCards { cards } => cards.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    offered.iter_mut().for_each(|pair| pair.sort());
    offered.sort();
    let mut pairs: Vec<Vec<_>> = (0..cards.len())
        .flat_map(|first| (first + 1..cards.len()).map(move |second| (first, second)))
        .map(|(first, second)| vec![cards[first], cards[second]])
        .collect();
    pairs.iter_mut().for_each(|pair| pair.sort());
    pairs.sort();
    assert_eq!(offered, pairs);
    for offer in offers {
        apply(&mut runner.state().clone(), P0, offer).expect("offered, so accepted");
    }
}
