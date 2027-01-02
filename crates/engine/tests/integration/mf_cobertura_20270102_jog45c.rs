//! CR 601.2c + CR 608.2c + CR 608.2d: Scrounge — "Target opponent chooses an
//! artifact card in their graveyard. Put that card onto the battlefield under
//! your control." The announced opponent picks from their OWN graveyard, and
//! the pick enters under the caster's control.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const SCROUNGE: &str = "Target opponent chooses an artifact card in their graveyard. Put that card onto the battlefield under your control.";

const THIRD: PlayerId = PlayerId(2);

struct Table {
    runner: GameRunner,
    spell: ObjectId,
    /// P1's artifact card.
    near_relic: ObjectId,
    /// The third player's two artifact cards and one creature card.
    far_relic: ObjectId,
    far_idol: ObjectId,
    far_bear: ObjectId,
}

fn table(third_has_artifacts: bool) -> Table {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let near_relic = scenario.add_artifact_to_graveyard(P1, "Near Relic").id();
    let (far_relic, far_idol) = if third_has_artifacts {
        (
            scenario.add_artifact_to_graveyard(THIRD, "Far Relic").id(),
            scenario.add_artifact_to_graveyard(THIRD, "Far Idol").id(),
        )
    } else {
        (ObjectId(u64::MAX), ObjectId(u64::MAX - 1))
    };
    let far_bear = scenario
        .add_creature_to_graveyard(THIRD, "Far Bear", 2, 2)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Scrounge", false, SCROUNGE)
        .id();
    Table {
        runner: scenario.build(),
        spell,
        near_relic,
        far_relic,
        far_idol,
        far_bear,
    }
}

fn cast_at(table: &mut Table, target: PlayerId) {
    let card_id = table.runner.state().objects[&table.spell].card_id;
    table
        .runner
        .act(GameAction::CastSpell {
            object_id: table.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    match &table.runner.state().waiting_for {
        WaitingFor::TargetSelection { selection, .. } => assert_eq!(
            selection.current_legal_targets,
            [TargetRef::Player(P1), TargetRef::Player(THIRD)],
            "only opponents can be targeted"
        ),
        other => panic!("not choosing targets: {other:?}"),
    }
    table
        .runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Player(target)),
        })
        .expect("legal target");
}

/// Resolves the spell; the chooser picks the LAST offered card. Returns the
/// offers made, with the player who was asked.
fn settle(runner: &mut GameRunner) -> Vec<(PlayerId, Vec<ObjectId>)> {
    let mut offers = vec![];
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                offers.push((*player, cards.clone()));
                GameAction::SelectCards {
                    cards: vec![*cards.last().expect("a card to choose")],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offers,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

/// The targeted opponent chooses among the artifact cards in their own
/// graveyard; the chosen card enters under the caster's control, and the other
/// opponent's graveyard is never offered.
#[test]
fn scrounge_puts_the_targeted_opponents_chosen_artifact_under_your_control() {
    let mut table = table(true);
    cast_at(&mut table, THIRD);
    let offers = settle(&mut table.runner);
    assert_eq!(offers, [(THIRD, vec![table.far_relic, table.far_idol])]);
    let state = table.runner.state();
    let idol = &state.objects[&table.far_idol];
    assert_eq!(idol.zone, Zone::Battlefield);
    assert_eq!(idol.controller, P0, "it enters under your control");
    assert_eq!(idol.owner, THIRD, "the owner does not change");
    assert_eq!(state.objects[&table.far_relic].zone, Zone::Graveyard);
    assert_eq!(state.objects[&table.far_bear].zone, Zone::Graveyard);
    assert_eq!(state.objects[&table.near_relic].zone, Zone::Graveyard);
}

/// Control: targeting the other opponent reads THAT player's graveyard.
#[test]
fn scrounge_reads_the_graveyard_of_whichever_opponent_is_targeted() {
    let mut table = table(true);
    cast_at(&mut table, P1);
    let offers = settle(&mut table.runner);
    assert_eq!(offers, [(P1, vec![table.near_relic])]);
    let state = table.runner.state();
    assert_eq!(state.objects[&table.near_relic].zone, Zone::Battlefield);
    assert_eq!(state.objects[&table.near_relic].controller, P0);
    assert_eq!(state.objects[&table.far_idol].zone, Zone::Graveyard);
}

/// CR 608.2d: with no artifact card in that graveyard there is nothing to
/// choose, and nothing enters.
#[test]
fn scrounge_does_nothing_without_an_artifact_card_in_that_graveyard() {
    let mut table = table(false);
    cast_at(&mut table, THIRD);
    let offers = settle(&mut table.runner);
    assert!(offers.is_empty(), "nothing to offer: {offers:?}");
    let state = table.runner.state();
    assert_eq!(state.objects[&table.far_bear].zone, Zone::Graveyard);
    assert_eq!(state.objects[&table.near_relic].zone, Zone::Graveyard);
    assert!(state.battlefield.is_empty(), "nothing entered");
}
