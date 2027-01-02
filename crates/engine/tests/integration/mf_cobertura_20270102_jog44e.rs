//! CR 305.6 + CR 608.2c + CR 608.2d + CR 701.8a: Sundering Titan — "When this
//! creature enters or leaves the battlefield, choose a land of each basic land
//! type, then destroy those lands." One land is chosen for each of Plains,
//! Island, Swamp, Mountain and Forest among every player's lands; a land with
//! two basic land types serves both, and lands with no basic land type are
//! never chosen.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const SUNDERING_TITAN: &str = "When this creature enters or leaves the battlefield, choose a land of each basic land type, then destroy those lands.";

struct Board {
    plains: ObjectId,
    island_a: ObjectId,
    island_b: ObjectId,
    swamp: ObjectId,
    taiga: ObjectId,
    wasteland: ObjectId,
}

/// Three players: P0 a Plains, P1 two Islands and a land with no basic land
/// type, P2 a Swamp and a Mountain Forest.
fn board(sc: &mut GameScenario) -> Board {
    let plains = sc.add_basic_land(P0, ManaColor::White);
    let island_a = sc.add_basic_land(P1, ManaColor::Blue);
    let island_b = sc.add_basic_land(P1, ManaColor::Blue);
    let wasteland = sc.add_land(P1, "Plain Land").id();
    let swamp = sc.add_basic_land(P2, ManaColor::Black);
    let taiga = {
        let mut land = sc.add_land(P2, "Dual Land");
        land.with_subtypes(vec!["Mountain", "Forest"]);
        land.id()
    };
    Board {
        plains,
        island_a,
        island_b,
        swamp,
        taiga,
        wasteland,
    }
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// Drives priority until the stack is empty, answering the single Island
/// choice with `island`.
fn resolve_all(runner: &mut GameRunner, island: ObjectId, candidates: &[ObjectId]) -> usize {
    let mut prompts = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return prompts,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the Titan's controller chooses");
                let mut offered = cards.clone();
                offered.sort();
                let mut expected = candidates.to_vec();
                expected.sort();
                assert_eq!(offered, expected, "only the Islands are offered");
                prompts += 1;
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![island],
                    })
                    .expect("choose the Island");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("stack did not resolve");
}

fn assert_destroyed(runner: &GameRunner, b: &Board, kept_island: ObjectId, lost_island: ObjectId) {
    for (id, what) in [
        (b.plains, "Plains"),
        (lost_island, "chosen Island"),
        (b.swamp, "Swamp"),
        (b.taiga, "Mountain Forest"),
    ] {
        assert_eq!(zone(runner, id), Zone::Graveyard, "{what} is destroyed");
    }
    assert_eq!(
        zone(runner, kept_island),
        Zone::Battlefield,
        "other Island stays"
    );
    assert_eq!(
        zone(runner, b.wasteland),
        Zone::Battlefield,
        "a land with no basic land type is never chosen"
    );
}

/// The enters trigger: one prompt (two Islands), the other members have a
/// single candidate each; the Mountain Forest serves both of its types.
#[test]
fn sundering_titan_enters_and_destroys_a_land_of_each_basic_type() {
    let mut sc = GameScenario::new_n_player(3, 43);
    sc.at_phase(Phase::PreCombatMain);
    let b = board(&mut sc);
    let titan = sc
        .add_creature_to_hand_from_oracle(P0, "Sundering Titan", 10, 10, SUNDERING_TITAN)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(titan).commit();
    let prompts = resolve_all(&mut runner, b.island_b, &[b.island_a, b.island_b]);
    assert_eq!(prompts, 1);
    assert_eq!(zone(&runner, titan), Zone::Battlefield);
    assert_destroyed(&runner, &b, b.island_a, b.island_b);
}

/// The leaves trigger: destroying the Titan chooses and destroys again.
#[test]
fn sundering_titan_leaving_the_battlefield_destroys_a_land_of_each_basic_type() {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let b = board(&mut sc);
    let titan = sc
        .add_creature_from_oracle(P0, "Sundering Titan", 10, 10, SUNDERING_TITAN)
        .id();
    let kill = sc
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(kill).target_object(titan).commit();
    let prompts = resolve_all(&mut runner, b.island_a, &[b.island_a, b.island_b]);
    assert_eq!(prompts, 1);
    assert_eq!(zone(&runner, titan), Zone::Graveyard);
    assert_destroyed(&runner, &b, b.island_b, b.island_a);
}

/// Control: with no land of a basic land type on the battlefield at all,
/// nothing is chosen and nothing is destroyed.
#[test]
fn sundering_titan_without_basic_typed_lands_destroys_nothing() {
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::PreCombatMain);
    let other = sc.add_land(P1, "Plain Land").id();
    let titan = sc
        .add_creature_to_hand_from_oracle(P0, "Sundering Titan", 10, 10, SUNDERING_TITAN)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(titan).commit();
    assert_eq!(resolve_all(&mut runner, other, &[]), 0);
    assert_eq!(zone(&runner, other), Zone::Battlefield);
}
