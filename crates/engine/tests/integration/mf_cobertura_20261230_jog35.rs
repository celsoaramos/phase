//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 35: cartas da triagem
//! que pediam peça nova no motor. Cada teste joga a carta pelo motor com o
//! texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn tokens_named(state: &GameState, name: &str) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].is_token && state.objects[id].name == name)
        .collect()
}

// ---------------------------------------------------------------------------
// Night Soil: an exile cost paid from a single graveyard
// ---------------------------------------------------------------------------

const NIGHT_SOIL: &str = "{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token.";

/// A three-player table where Night Soil's controller has one creature card in
/// their graveyard and each opponent has the given number, plus a land card.
fn night_soil_table(
    p1_creatures: usize,
    p2_creatures: usize,
) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 4111);
    sc.at_phase(Phase::PreCombatMain);
    let soil = sc
        .add_enchantment_from_oracle(P0, "Night Soil", NIGHT_SOIL)
        .id();
    let own = sc.add_creature_to_graveyard(P0, "Own Corpse", 2, 2).id();
    let p1 = (0..p1_creatures)
        .map(|i| {
            sc.add_creature_to_graveyard(P1, &format!("First Corpse {i}"), 2, 2)
                .id()
        })
        .collect();
    let p2 = (0..p2_creatures)
        .map(|i| {
            sc.add_creature_to_graveyard(P2, &format!("Second Corpse {i}"), 2, 2)
                .id()
        })
        .collect();
    sc.add_land_to_graveyard(P1, "Dead Land");
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    (sc.build(), soil, own, p1, p2)
}

fn activate_soil(runner: &mut GameRunner, soil: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: soil,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok()
}

fn exile_cost_choices(runner: &GameRunner) -> Vec<ObjectId> {
    match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, count, .. } => {
            assert_eq!(*count, 2, "the cost exiles two cards");
            let mut choices = choices.clone();
            choices.sort();
            choices
        }
        other => panic!("expected the exile cost choice, got {other:?}"),
    }
}

/// CR 118.3 + CR 400.3 + CR 404.1: "Exile two creature cards from a single
/// graveyard" is paid with two creature cards out of one player's graveyard,
/// any player's. Only a graveyard holding two creature cards can pay it, and
/// the two cards can't come from different graveyards.
#[test]
fn night_soil_exiles_two_creature_cards_from_one_graveyard() {
    // Control: no graveyard holds two creature cards, so the cost can't be paid.
    let (mut runner, soil, own, _, p2) = night_soil_table(1, 1);
    assert!(
        !activate_soil(&mut runner, soil),
        "one creature card in each graveyard doesn't pay the cost"
    );
    assert!(tokens_named(runner.state(), "Saproling").is_empty());
    assert_eq!(zone(&runner, own), Zone::Graveyard);
    assert_eq!(zone(&runner, p2[0]), Zone::Graveyard);

    // An opponent's graveyard with two creature cards pays it; the lone
    // creature cards in the other graveyards are never offered.
    let (mut runner, soil, own, mut p1, p2) = night_soil_table(2, 1);
    assert!(
        activate_soil(&mut runner, soil),
        "the opponent's graveyard can pay"
    );
    p1.sort();
    assert_eq!(
        exile_cost_choices(&runner),
        p1,
        "only that graveyard's creature cards"
    );
    act(&mut runner, GameAction::SelectCards { cards: p1.clone() });
    settle(&mut runner);
    assert!(p1.iter().all(|&card| zone(&runner, card) == Zone::Exile));
    assert_eq!(zone(&runner, own), Zone::Graveyard);
    assert_eq!(zone(&runner, p2[0]), Zone::Graveyard);
    assert_eq!(tokens_named(runner.state(), "Saproling").len(), 1);

    // Two graveyards that can each pay: a pair split across them is refused,
    // and a pair out of one of them pays.
    let (mut runner, soil, _, p1, p2) = night_soil_table(2, 2);
    assert!(activate_soil(&mut runner, soil), "either graveyard can pay");
    assert_eq!(exile_cost_choices(&runner).len(), 4);
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![p1[0], p2[0]],
            })
            .is_err(),
        "two cards from different graveyards don't pay the cost"
    );
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    assert!(p1
        .iter()
        .chain(&p2)
        .all(|&card| zone(&runner, card) == Zone::Graveyard));
    act(&mut runner, GameAction::SelectCards { cards: p2.clone() });
    settle(&mut runner);
    assert!(p2.iter().all(|&card| zone(&runner, card) == Zone::Exile));
    assert!(p1
        .iter()
        .all(|&card| zone(&runner, card) == Zone::Graveyard));
    assert_eq!(tokens_named(runner.state(), "Saproling").len(), 1);
}
