//! Cartas cujo pagamento ou grimório tem regra própria.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::mana::{ManaCost, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, cast, colorless, give, libraries, offered, pool, settle, zone, P2,
};

/// CR 601.2h: o X só aceita mana colorida, uma de cada cor; o resto do custo aceita qualquer uma.
#[test]
fn emblazoned_golem_takes_one_mana_of_each_color_for_x() {
    use ManaType::{Blue, Green, Red, White};
    for (mana, most) in [
        (vec![Red, Red, Red], 1),
        (vec![Red, Blue, Blue], 2),
        (vec![Red, Blue, White, Green], 4),
        (vec![], 0),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let golem = scenario
            .add_creature_to_hand(P0, "Emblazoned Golem", 1, 2)
            .as_artifact_creature()
            .from_oracle_text_with_keywords(
                &["kicker"],
                "Kicker {X}\nSpend only colored mana on X. No more than one mana of each color may be spent this way.\nIf this creature was kicked, it enters with X +1/+1 counters on it.",
            )
            .with_mana_cost(ManaCost::generic(2))
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(4));
        for color in &mana {
            give(&mut runner, P0, pool(*color, 1));
        }
        cast(&mut runner, golem);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                Some(GameAction::DecideOptionalCost { index: 0 })
            }
            WaitingFor::ChooseXValue { max, .. } => {
                assert_eq!(*max, most, "{mana:?}");
                Some(GameAction::ChooseX { value: most })
            }
            _ => None,
        });
        let counters = runner.state().objects[&golem]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0);
        assert_eq!(counters, most, "{mana:?}");
    }
}

const APERTURE: &str = "{5}, {T}: Shuffle your library, then reveal the top card. Until end of turn, for as long as that card remains on top of your library, play with the top card of your library revealed and you may play that card without paying its mana cost. (If it has X in its mana cost, X is 0.)";

/// CR 401.5 + CR 118.9: a carta revelada sai de graça enquanto está no topo e só neste turno;
/// coberta por outra, não.
#[test]
fn temporal_aperture_offers_only_the_card_still_on_top() {
    for covered in [false, true] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P1, P2]);
        let aperture = scenario
            .add_artifact_from_oracle(P0, "Temporal Aperture", APERTURE)
            .id();
        for name in ["Heavy Giant", "Heavy Wurm", "Heavy Drake"] {
            scenario
                .add_creature_to_library_top(P0, name, 7, 7)
                .with_mana_cost(ManaCost::generic(7));
        }
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(5));
        assert!(activate(&mut runner, aperture, 0));
        settle(&mut runner, |_| None);
        let card = runner.state().players[0].library[0];
        let castable = |runner: &engine::game::scenario::GameRunner, card| {
            offered(runner, |action| {
                matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == card)
            })
            .is_some()
        };
        assert!(runner.state().revealed_cards.contains(&card));
        assert!(castable(&runner, card));
        if covered {
            let library = &mut runner.state_mut().players[0].library;
            let below = library.remove(1);
            library.insert(0, below);
            assert!(!castable(&runner, card) && !castable(&runner, below));
            continue;
        }
        cast(&mut runner, card);
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, card), Zone::Battlefield);
        let next = runner.state().players[0].library[0];
        assert!(!castable(&runner, next));
    }
}
