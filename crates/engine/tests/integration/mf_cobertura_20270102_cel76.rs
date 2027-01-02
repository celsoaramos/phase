//! MagicFinder coverage block cel76: Temporal Aperture — "{5}, {T}: Shuffle your library,
//! then reveal the top card. Until end of turn, for as long as that card remains on top of
//! your library, play with the top card of your library revealed and you may play that card
//! without paying its mana cost." The effect comes from the resolved ability (CR 611.2a), so
//! it does not end when Temporal Aperture leaves the battlefield.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, cast, colorless, give, libraries, offered, settle, zone, P2,
};

const APERTURE: &str = "{5}, {T}: Shuffle your library, then reveal the top card. Until end of turn, for as long as that card remains on top of your library, play with the top card of your library revealed and you may play that card without paying its mana cost. (If it has X in its mana cost, X is 0.)";
const SHATTER: &str = "Destroy target artifact.";

fn castable(runner: &GameRunner, card: ObjectId) -> bool {
    offered(
        runner,
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == card),
    )
    .is_some()
}

/// CR 611.2a + CR 401.5: after Temporal Aperture is destroyed, the card it revealed stays
/// revealed and may still be cast for free this turn.
#[test]
fn temporal_aperture_permission_outlasts_the_aperture() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P1, P2]);
    let aperture = scenario
        .add_artifact_from_oracle(P0, "Temporal Aperture", APERTURE)
        .id();
    let shatter = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Shatter", true, SHATTER)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    for name in ["Heavy Giant", "Heavy Wurm", "Heavy Drake"] {
        scenario
            .add_creature_to_library_top(P0, name, 7, 7)
            .with_mana_cost(ManaCost::generic(7));
    }
    let mut runner = scenario.build();
    give(&mut runner, P0, colorless(6));
    assert!(activate(&mut runner, aperture, 0));
    settle(&mut runner, |_| None);
    let card = runner.state().players[0].library[0];
    assert!(castable(&runner, card));

    cast(&mut runner, shatter);
    settle(&mut runner, |runner| match runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(aperture)),
        }),
        _ => None,
    });
    assert_eq!(zone(&runner, aperture), Zone::Graveyard);
    assert_eq!(runner.state().players[0].library[0], card);
    assert!(runner.state().revealed_cards.contains(&card));
    assert!(
        castable(&runner, card),
        "the permission outlives its source"
    );

    cast(&mut runner, card);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, card), Zone::Battlefield);
    let next = runner.state().players[0].library[0];
    assert!(!castable(&runner, next));
}
