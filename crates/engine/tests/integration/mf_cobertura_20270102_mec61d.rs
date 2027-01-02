//! Cobertura (faixa C, mec61d): Hyperion, Supreme Hero — "prevent all but 1"
//! of the damage a source would deal to its controller or a Hero they control.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const HYPERION: &str = "Flash\nFlying\nIf a source would deal damage to you or a Hero you control, prevent all but 1 of that damage.";

const BLAZE: &str = "This spell deals 5 damage to any target.";

struct Board {
    runner: GameRunner,
    hero: ObjectId,
    bear: ObjectId,
    blazes: Vec<ObjectId>,
}

/// Three players; P0 in its first main phase controls Hyperion (unless
/// `with_hyperion` is false), a 6/6 Hero, a 6/6 non-Hero, and holds four free
/// "5 damage to any target" instants.
fn board(with_hyperion: bool) -> Board {
    let mut s = GameScenario::new_n_player(3, 61);
    s.at_phase(Phase::PreCombatMain);
    if with_hyperion {
        let mut hyperion = s.add_creature_from_oracle(P0, "Hyperion, Supreme Hero", 4, 4, HYPERION);
        hyperion
            .with_subtypes(vec!["Human", "Hero"])
            .with_keyword(Keyword::Flash)
            .with_keyword(Keyword::Flying);
    }
    let hero = {
        let mut hero = s.add_creature(P0, "Stalwart Ally", 6, 6);
        hero.with_subtypes(vec!["Human", "Hero"]);
        hero.id()
    };
    let bear = s.add_creature(P0, "Great Bear", 6, 6).id();
    let blazes = (0..4)
        .map(|_| {
            s.add_spell_to_hand_from_oracle(P0, "Blaze", true, BLAZE)
                .with_mana_cost(ManaCost::Cost {
                    shards: Vec::new(),
                    generic: 0,
                })
                .id()
        })
        .collect();
    Board {
        runner: s.build(),
        hero,
        bear,
        blazes,
    }
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn damage(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// CR 615.1a + CR 205.3m: 5 damage to P0 or to a Hero P0 controls becomes 1;
/// a non-Hero creature of P0's and an opponent take all 5.
#[test]
fn hyperion_prevents_all_but_one_to_you_and_your_heroes() {
    let Board {
        mut runner,
        hero,
        bear,
        blazes,
    } = board(true);
    runner.cast(blazes[0]).target_player(P0).resolve();
    runner.cast(blazes[1]).target_object(hero).resolve();
    runner.cast(blazes[2]).target_object(bear).resolve();
    runner.cast(blazes[3]).target_player(P1).resolve();
    assert_eq!(life(&runner, P0), 19, "5 damage to you becomes 1");
    assert_eq!(damage(&runner, hero), 1, "5 damage to a Hero becomes 1");
    assert_eq!(damage(&runner, bear), 5, "a non-Hero takes all of it");
    assert_eq!(life(&runner, P1), 15, "an opponent takes all of it");
    assert_eq!(life(&runner, P2), 20);
}

/// Control: without Hyperion the same spells deal their full damage.
#[test]
fn hyperion_absent_leaves_the_damage_whole() {
    let Board {
        mut runner,
        hero,
        blazes,
        ..
    } = board(false);
    runner.cast(blazes[0]).target_player(P0).resolve();
    runner.cast(blazes[1]).target_object(hero).resolve();
    assert_eq!(life(&runner, P0), 15);
    assert_eq!(damage(&runner, hero), 5);
}
