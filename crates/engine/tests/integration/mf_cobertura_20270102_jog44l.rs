//! CR 701.8a + CR 608.2h: Builder's Bane — "Destroy X target artifacts.
//! Builder's Bane deals damage to each player equal to the number of artifacts
//! they controlled that were put into a graveyard this way." Each player takes
//! damage equal to the destroyed artifacts they controlled that reached a
//! graveyard; an indestructible target is not counted.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const BUILDERS_BANE: &str = "Destroy X target artifacts. Builder's Bane deals damage to each player equal to the number of artifacts they controlled that were put into a graveyard this way.";

/// Three players. P1 controls two artifacts (the second indestructible when
/// `shielded`), P2 one, P0 one that is not targeted. P0 casts Builder's Bane
/// with X = 3 at P1's two and P2's one.
fn builders_bane(shielded: bool) -> GameRunner {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let a = sc
        .add_artifact_from_oracle(P1, "Relic A", "{T}: You gain 1 life.")
        .id();
    let mut b_builder = sc.add_artifact_from_oracle(P1, "Relic B", "{T}: You gain 1 life.");
    if shielded {
        b_builder.with_keyword(Keyword::Indestructible);
    }
    let b = b_builder.id();
    let c = sc
        .add_artifact_from_oracle(P2, "Relic C", "{T}: You gain 1 life.")
        .id();
    sc.add_artifact_from_oracle(P0, "My Relic", "{T}: You gain 1 life.");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Builder's Bane", true, BUILDERS_BANE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    // {X}{X}{R} with X = 3: seven red mana.
    for _ in 0..7 {
        let unit = ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]);
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    let targets: [ObjectId; 3] = [a, b, c];
    runner.cast(spell).x(3).target_objects(&targets).commit();
    for _ in 0..30 {
        if runner.state().stack.is_empty() {
            break;
        }
        assert!(
            matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
            "unexpected prompt {:?}",
            runner.state().waiting_for
        );
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert!(runner.state().stack.is_empty(), "Builder's Bane resolved");
    runner
}

/// Two of P1's artifacts and one of P2's go to the graveyard: P1 takes 2,
/// P2 takes 1 and P0, whose artifact was not destroyed, takes none.
#[test]
fn builders_bane_damages_each_player_by_their_destroyed_artifacts() {
    let runner = builders_bane(false);
    assert_eq!(runner.life(P1), 18);
    assert_eq!(runner.life(P2), 19);
    assert_eq!(runner.life(P0), 20);
}

/// Control: an indestructible artifact is not put into a graveyard, so it is
/// not counted for its controller.
#[test]
fn builders_bane_does_not_count_an_indestructible_artifact() {
    let runner = builders_bane(true);
    assert_eq!(runner.life(P1), 19);
    assert_eq!(runner.life(P2), 19);
    assert_eq!(runner.life(P0), 20);
}
