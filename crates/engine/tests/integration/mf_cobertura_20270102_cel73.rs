//! MagicFinder coverage block cel73: Season's Beatings — each creature the target player
//! controls deals damage equal to its power to another creature that player controls, picked
//! at random for that creature (CR 120.1 + CR 608.2c). No player chooses the recipient, and a
//! creature with no other creature to hit deals nothing.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::events::GameEvent;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const SEASONS_BEATINGS: &str = "Family gathering — Each creature target player controls deals \
                                damage equal to its power to another random creature that \
                                player controls.";

/// A three-player game in P0's precombat main phase with Season's Beatings in P0's hand and
/// {R}{R}{R}{R} floating. `creatures` are (controller, power, toughness).
fn game(creatures: &[(PlayerId, i32, i32)]) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    seeded_game(creatures, 11)
}

fn seeded_game(
    creatures: &[(PlayerId, i32, i32)],
    seed: u64,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, seed);
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Season's Beatings", false, SEASONS_BEATINGS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red; 4],
            generic: 0,
        })
        .id();
    let ids = creatures
        .iter()
        .enumerate()
        .map(|(index, (controller, power, toughness))| {
            scenario
                .add_creature(*controller, &format!("Guest {index}"), *power, *toughness)
                .id()
        })
        .collect();
    scenario.with_mana_pool(
        P0,
        (0..4)
            .map(|_| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
            .collect(),
    );
    (scenario.build(), spell, ids)
}

/// Cast Season's Beatings at `player` and resolve it; returns every damage event it made as
/// (source, recipient, amount).
fn cast_at(
    runner: &mut GameRunner,
    spell: ObjectId,
    player: PlayerId,
) -> Vec<(ObjectId, ObjectId, u32)> {
    runner.cast(spell).target_player(player).commit();
    let mut damage = Vec::new();
    for _ in 0..16 {
        if runner.state().stack.is_empty() {
            break;
        }
        let result = runner
            .act(engine::types::actions::GameAction::PassPriority)
            .expect("priority passes");
        for event in result.events {
            if let GameEvent::DamageDealt {
                source_id,
                target: engine::types::ability::TargetRef::Object(recipient),
                amount,
                ..
            } = event
            {
                damage.push((source_id, recipient, amount));
            }
        }
    }
    assert!(runner.state().stack.is_empty(), "the spell resolved");
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    damage
}

fn marked(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// CR 120.1 + CR 608.2c: with two creatures, "another random creature" can only be the
/// other one, so each deals its power to the other. Only the target player's creatures deal
/// or take damage; the other players' creatures are untouched, and no one is asked anything.
#[test]
fn seasons_beatings_trades_power_between_the_target_players_creatures() {
    let (mut runner, spell, ids) = game(&[(P1, 3, 5), (P1, 1, 4), (P0, 4, 4), (P2, 2, 2)]);
    let mut damage = cast_at(&mut runner, spell, P1);
    damage.sort();
    assert_eq!(damage, vec![(ids[0], ids[1], 3), (ids[1], ids[0], 1)]);
    assert_eq!(marked(&runner, ids[0]), 1);
    assert_eq!(marked(&runner, ids[1]), 3);
    assert_eq!(
        marked(&runner, ids[2]),
        0,
        "P0's creature is not the target player's"
    );
    assert_eq!(
        marked(&runner, ids[3]),
        0,
        "P2's creature is not the target player's"
    );
}

/// CR 120.1: each creature deals its own damage exactly once, to a creature other than
/// itself that the target player controls. Over many seeds every other creature is picked,
/// so the pick is random rather than a fixed choice.
#[test]
fn seasons_beatings_picks_another_creature_at_random_for_each_source() {
    let mut hit_by_first = std::collections::HashSet::new();
    for seed in 0..24u64 {
        let guests = [(P2, 2, 9), (P2, 3, 9), (P2, 4, 9), (P1, 5, 5)];
        let (mut runner, spell, ids) = seeded_game(&guests, seed);
        let damage = cast_at(&mut runner, spell, P2);
        assert_eq!(
            damage.len(),
            3,
            "each of P2's three creatures deals damage once"
        );
        for (source, recipient, amount) in &damage {
            let index = ids
                .iter()
                .position(|id| id == source)
                .expect("a P2 creature");
            assert!(index < 3, "only the target player's creatures deal damage");
            assert_ne!(source, recipient, "another creature, never itself");
            assert!(
                ids[..3].contains(recipient),
                "a creature the target player controls"
            );
            assert_eq!(*amount, [2, 3, 4][index], "equal to its power");
            if index == 0 {
                hit_by_first.insert(*recipient);
            }
        }
        assert_eq!(marked(&runner, ids[3]), 0);
    }
    assert_eq!(
        hit_by_first.len(),
        2,
        "both other creatures are picked across seeds"
    );
}

/// CR 120.1: a creature with no other creature its controller controls has nothing to hit,
/// so it deals no damage.
#[test]
fn seasons_beatings_lone_creature_deals_nothing() {
    let (mut runner, spell, ids) = game(&[(P1, 6, 6), (P2, 2, 2), (P2, 2, 2)]);
    let damage = cast_at(&mut runner, spell, P1);
    assert!(
        damage.is_empty(),
        "no other creature of P1's, got {damage:?}"
    );
    assert_eq!(marked(&runner, ids[0]), 0);
    assert_eq!(marked(&runner, ids[1]), 0);
}
