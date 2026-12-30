//! Older MagicFinder "jogada ruim do robô" flags, revisited on 25/12/2026
//! (`tactical_gate/mf_flags_1225c.rs`): Spawning Pit fed for a counter nothing needed yet
//! (d9e2c5a6, recorded position) and with the robot's commander (1e9bd33a), Lava Dart on
//! the lesser mana Elf (7871705e) and Mind Stone before the four-drop (e74c7277, recorded
//! position). In both positions the robot is seat 1, and `spells_cast_last_turn` was set to
//! zero (and the Pit's per-turn activation tallies emptied): the build that recorded them
//! wrote both in a form this engine refuses to restore.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

fn position(gz: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

/// The robot keeps `wanted` among its options; the engine must offer it.
fn considers(state: &GameState, player: PlayerId, wanted: impl Fn(&GameAction) -> bool) -> bool {
    assert!(
        engine::ai_support::legal_actions(state).iter().any(&wanted),
        "the play is legal"
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

fn feeds_the_pit(state: &GameState, player: PlayerId) -> bool {
    considers(state, player, |action| {
        matches!(action, GameAction::ActivateAbility { source_id, ability_index: 0, .. }
            if state.objects[source_id].name == "Spawning Pit")
    })
}

#[test]
fn flag_d9e2c5a6_the_pit_is_not_fed_in_the_opponents_upkeep() {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-d9e2c5a6-spawning-pit.json.gz"
    ));
    assert!(!feeds_the_pit(&state, P1));
}

const PIT: &str = "Sacrifice a creature: Put a charge counter on this artifact.\n{1}, Remove two charge counters from this artifact: Create a 2/2 colorless Spawn artifact creature token.";
const OMNATH: &str =
    "Whenever Omnath or another Elemental you control dies, Omnath deals 3 damage to any target.";

/// The Pit and the 5/5 Omnath as the robot's commander, plus what `more` adds.
fn pit_and_commander(more: impl FnOnce(&mut GameScenario)) -> GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.add_artifact_from_oracle(P0, "Spawning Pit", PIT);
    scenario
        .add_creature_from_oracle(P0, "Omnath, Locus of Rage", 5, 5, OMNATH)
        .with_subtypes(vec!["Elemental"])
        .commander();
    scenario.add_creature(P1, "Spider", 1, 2);
    more(&mut scenario);
    scenario.build().state().clone()
}

#[test]
fn flag_1e9bd33a_the_commander_is_not_fed_for_three_damage() {
    assert!(!feeds_the_pit(&pit_and_commander(|_| {}), P0));
}

#[test]
fn another_elemental_may_still_be_fed_for_the_damage() {
    let state = pit_and_commander(|scenario| {
        scenario
            .add_creature(P0, "Ember", 1, 1)
            .with_subtypes(vec!["Elemental"]);
    });
    assert!(feeds_the_pit(&state, P0));
}

#[test]
fn three_damage_that_wins_keeps_the_sacrifice() {
    let state = pit_and_commander(|scenario| {
        scenario.with_life(P1, 3);
    });
    assert!(feeds_the_pit(&state, P0));
}

/// The Elves the robot considers for one damage, as `true` for Priest of Titania.
fn elves_burned(priest_toughness: i32) -> Vec<bool> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut elf = |name: &str, toughness: i32, text: &str| {
        scenario
            .add_creature_from_oracle(P1, name, 1, toughness, text)
            .with_subtypes(vec!["Elf"])
            .id()
    };
    let lesser = elf("Elves of Llanowar", 1, "{T}: Add {G}.");
    let priest = elf(
        "Priest of Titania",
        priest_toughness,
        "{T}: Add {G} for each Elf on the battlefield.",
    );
    let dart = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Lava Dart",
            true,
            "Lava Dart deals 1 damage to any target.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&dart].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: dart,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("casts the Dart");
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let chosen = |id: ObjectId| {
        score_candidates(runner.state(), P0, &config)
            .iter()
            .any(|(action, score)| {
                score.is_finite()
                    && *action
                        == GameAction::ChooseTarget {
                            target: Some(TargetRef::Object(id)),
                        }
            })
    };
    [(lesser, false), (priest, true)]
        .into_iter()
        .filter_map(|(id, is_priest)| chosen(id).then_some(is_priest))
        .collect()
}

#[test]
fn flag_7871705e_the_dart_goes_to_the_elf_that_makes_more_mana() {
    assert_eq!(elves_burned(1), [true]);
}

#[test]
fn the_lesser_elf_stays_a_target_when_the_priest_would_survive() {
    assert!(elves_burned(2).contains(&false));
}

fn casts_the_rock(state: &GameState, player: PlayerId) -> bool {
    considers(state, player, |action| {
        matches!(action, GameAction::CastSpell { object_id, .. }
            if state.objects[object_id].name == "Mind Stone")
    })
}

#[test]
fn flag_e74c7277_the_four_drop_comes_before_mind_stone() {
    let state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-e74c7277-mind-stone.json.gz"
    ));
    assert!(!casts_the_rock(&state, P1));
}

/// Mind Stone and a creature of mana value 4 in hand, with `lands` untapped Plains.
fn rock_or_creature(lands: usize) -> GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..lands {
        scenario.add_basic_land(P0, ManaColor::White);
    }
    scenario
        .add_creature_to_hand_from_oracle(P0, "Mind Stone", 0, 0, "{T}: Add {C}.")
        .as_artifact()
        .with_mana_cost(ManaCost::generic(2));
    scenario
        .add_creature_to_hand(P0, "Knight", 4, 4)
        .with_mana_cost(ManaCost::generic(4));
    scenario.build().state().clone()
}

#[test]
fn the_rock_waits_for_the_creature_it_would_strand() {
    assert!(!casts_the_rock(&rock_or_creature(4), P0));
}

#[test]
fn the_rock_is_cast_when_it_strands_nothing() {
    assert!(casts_the_rock(&rock_or_creature(3), P0));
    assert!(casts_the_rock(&rock_or_creature(5), P0));
}
