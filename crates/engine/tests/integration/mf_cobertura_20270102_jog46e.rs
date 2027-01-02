//! CR 601.2i + CR 608.2c + CR 120.1: Backdraft — "Choose a player who cast one
//! or more sorcery spells this turn. Backdraft deals damage to that player equal
//! to half the damage dealt by one of those sorcery spells this turn, rounded
//! down."
//!
//! Only a player who cast a sorcery this turn can be chosen; the caster then
//! picks one of that player's sorcery spells, and the damage is half of what
//! that spell dealt, rounded down. Two casts of one card are two spells, each
//! with its own damage. Three players.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const BACKDRAFT: &str = "Choose a player who cast one or more sorcery spells this turn. Backdraft deals damage to that player equal to half the damage dealt by one of those sorcery spells this turn, rounded down.";

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Three players, P0's precombat main. P1 holds Backdraft.
fn table() -> (GameScenario, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    let backdraft = sc
        .add_spell_to_hand_from_oracle(P1, "Backdraft", true, BACKDRAFT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    (sc, backdraft)
}

fn sorcery(sc: &mut GameScenario, name: &str, text: &str) -> ObjectId {
    sc.add_spell_to_hand_from_oracle(P0, name, false, text)
        .with_mana_cost(ManaCost::generic(0))
        .id()
}

/// P0 passes with an empty stack; P1 casts Backdraft and it starts resolving.
/// Returns the options of the first named choice.
fn cast_backdraft(runner: &mut GameRunner, backdraft: ObjectId) -> Vec<String> {
    runner.act(GameAction::PassPriority).expect("P0 passes");
    runner.cast(backdraft).resolve();
    named_options(runner)
}

fn named_options(runner: &GameRunner) -> Vec<String> {
    match &runner.state().waiting_for {
        WaitingFor::NamedChoice {
            player, options, ..
        } => {
            assert_eq!(*player, P1, "Backdraft's caster makes the choices");
            options.clone()
        }
        other => panic!("expected a named choice, got {other:?}"),
    }
}

fn choose(runner: &mut GameRunner, choice: &str) {
    runner
        .act(GameAction::ChooseOption {
            choice: choice.to_string(),
        })
        .expect("choice accepted");
}

/// P0 casts a 5-damage and a 1-damage sorcery; only P0 can be chosen, and the
/// 5-damage spell makes Backdraft deal 2.
#[test]
fn half_the_chosen_sorcerys_damage_rounded_down() {
    let (mut sc, backdraft) = table();
    let blast = sorcery(
        &mut sc,
        "Big Blast",
        "Big Blast deals 5 damage to target player.",
    );
    let spark = sorcery(
        &mut sc,
        "Small Spark",
        "Small Spark deals 1 damage to target player.",
    );
    let mut runner = sc.build();
    runner.cast(blast).target_player(P1).resolve();
    runner.cast(spark).target_player(P2).resolve();
    assert_eq!((life(&runner, P1), life(&runner, P2)), (15, 19));

    let players = cast_backdraft(&mut runner, backdraft);
    assert_eq!(players, vec!["0".to_string()], "only P0 cast a sorcery");
    choose(&mut runner, "0");
    let spells = named_options(&runner);
    assert_eq!(spells, vec!["#0 Big Blast", "#1 Small Spark"]);
    choose(&mut runner, "#0 Big Blast");

    assert_eq!(life(&runner, P0), 18, "half of 5, rounded down");
    assert_eq!((life(&runner, P1), life(&runner, P2)), (15, 19));
    assert_eq!(runner.state().objects[&backdraft].zone, Zone::Graveyard);
}

/// Control: the 1-damage spell halves to 0, so nobody is hurt.
#[test]
fn a_one_damage_sorcery_halves_to_nothing() {
    let (mut sc, backdraft) = table();
    let blast = sorcery(
        &mut sc,
        "Big Blast",
        "Big Blast deals 5 damage to target player.",
    );
    let spark = sorcery(
        &mut sc,
        "Small Spark",
        "Small Spark deals 1 damage to target player.",
    );
    let mut runner = sc.build();
    runner.cast(blast).target_player(P1).resolve();
    runner.cast(spark).target_player(P2).resolve();

    cast_backdraft(&mut runner, backdraft);
    choose(&mut runner, "0");
    choose(&mut runner, "#1 Small Spark");

    assert_eq!(life(&runner, P0), 20);
    assert_eq!(runner.state().objects[&backdraft].zone, Zone::Graveyard);
}

/// Control: with no sorcery cast this turn there is no player to choose, and
/// Backdraft does nothing.
#[test]
fn no_sorcery_cast_means_no_player_to_choose() {
    let (sc, backdraft) = table();
    let mut runner = sc.build();
    runner.act(GameAction::PassPriority).expect("P0 passes");
    runner.cast(backdraft).resolve();
    assert!(
        !matches!(runner.state().waiting_for, WaitingFor::NamedChoice { .. }),
        "no player qualifies"
    );
    assert_eq!(
        [life(&runner, P0), life(&runner, P1), life(&runner, P2)],
        [20, 20, 20]
    );
}

/// CR 601.2i: one card cast twice is two spells. The first cast deals 3, the
/// recast 1; each is its own option, with its own damage.
#[test]
fn two_casts_of_one_card_are_two_spells() {
    for (pick, expected) in [("#0 Growing Blast", 19), ("#1 Growing Blast", 20)] {
        let (mut sc, backdraft) = table();
        let blast = sorcery(
            &mut sc,
            "Growing Blast",
            "Growing Blast deals damage to target player equal to the number of cards in your hand.",
        );
        let fillers: Vec<ObjectId> = (0..3)
            .map(|n| sc.add_card_to_hand(P0, &format!("Filler {n}")))
            .collect();
        let mut runner = sc.build();
        runner.cast(blast).target_player(P1).resolve();
        assert_eq!(life(&runner, P1), 17, "three cards in hand");

        let mut events = Vec::new();
        for &filler in &fillers[..2] {
            engine::game::zones::move_to_zone(
                runner.state_mut(),
                filler,
                Zone::Graveyard,
                &mut events,
            );
        }
        engine::game::zones::move_to_zone(runner.state_mut(), blast, Zone::Hand, &mut events);
        runner.cast(blast).target_player(P2).resolve();
        assert_eq!(life(&runner, P2), 19, "one card in hand");

        cast_backdraft(&mut runner, backdraft);
        choose(&mut runner, "0");
        assert_eq!(
            named_options(&runner),
            vec!["#0 Growing Blast", "#1 Growing Blast"]
        );
        choose(&mut runner, pick);
        assert_eq!(life(&runner, P0), expected, "{pick}");
    }
}
