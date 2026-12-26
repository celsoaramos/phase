//! MagicFinder "jogada ruim do robô" flags handled on 25/12/2026.
//!
//! - 86613c0d: Glóin, Dwarf Emissary goaded the only opponent's 10/10.
//! - 7d09a1da: Axgard Cavalry tapped to give haste, facing a lethal crackback (recorded
//!   position, robot = seat 1).
//! - fd7e9778, 01ceb3ea: Chaos Warp and Curse of the Swine on the robot's own commander.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::GameState;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const GLOIN: &str = "{T}, Sacrifice a Treasure: Goad target creature.";
const CHAOS_WARP: &str = "The owner of target permanent shuffles it into their library, then reveals the top card of their library. If it's a permanent card, they put it onto the battlefield.";
const CURSE_OF_THE_SWINE: &str = "Exile X target creatures. For each creature exiled this way, its controller creates a 2/2 green Boar creature token.";

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .map(|(action, _)| action)
        .collect()
}

fn activates(state: &GameState, player: PlayerId, name: &str) -> bool {
    scored(state, player).iter().any(|action| {
        matches!(action, GameAction::ActivateAbility { source_id, .. }
            if state.objects[source_id].name == name)
    })
}

/// Whether Glóin's goad is considered: `theirs` is the opponent's creature, `blocker` the
/// robot's other untapped creature, `players` the size of the table.
fn considers_the_goad(theirs: (i32, i32), blocker: (i32, i32), players: u8) -> bool {
    let mut scenario = GameScenario::new_n_player(players, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Glóin", 3, 3, GLOIN)
        .as_legendary();
    scenario.add_creature(P0, "Golem", blocker.0, blocker.1);
    scenario
        .add_artifact_from_oracle(P0, "Treasure", "")
        .with_subtypes(vec!["Treasure"]);
    scenario.add_creature(P1, "Chief", theirs.0, theirs.1);
    let state = scenario.build().state().clone();
    assert!(
        engine::ai_support::legal_actions(&state)
            .iter()
            .any(|action| matches!(action, GameAction::ActivateAbility { .. })),
        "the goad is legal"
    );
    activates(&state, P0, "Glóin")
}

#[test]
fn a_duel_goad_on_a_creature_nothing_can_block_is_not_paid_for() {
    assert!(!considers_the_goad((10, 10), (3, 2), 2));
}

#[test]
fn a_goad_stays_available_when_the_block_kills_or_another_opponent_exists() {
    assert!(considers_the_goad((2, 2), (3, 2), 2));
    assert!(considers_the_goad((10, 10), (3, 2), 3));
}

fn axgard() -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-7d09a1da-axgard.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

#[test]
fn flag_7d09a1da_the_blocker_is_kept_under_a_lethal_crackback() {
    assert!(!activates(&axgard(), P1, "Axgard Cavalry"));
}

#[test]
fn the_haste_grant_stays_available_out_of_lethal_range() {
    let mut state = axgard();
    state.players[1].life = 60;
    assert!(activates(&state, P1, "Axgard Cavalry"));
}

/// The robot (P0) holds `text`, controls a legendary 2/3 and a 5/5, and faces `theirs` 4/4s.
fn removal_board(
    name: &str,
    text: &str,
    cost: ManaCost,
    instant: bool,
    theirs: usize,
) -> GameRunner {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..7 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    scenario.add_creature(P0, "Zaxara", 2, 3).as_legendary();
    scenario.add_creature(P0, "Hydra", 5, 5);
    for _ in 0..theirs {
        scenario.add_creature(P1, "Giant", 4, 4);
    }
    scenario.with_library_top(P0, &["Island"; 5]);
    scenario.with_library_top(P1, &["Island"; 5]);
    scenario
        .add_spell_to_hand_from_oracle(P0, name, instant, text)
        .with_mana_cost(cost);
    scenario.build()
}

fn chaos_warp(theirs: usize) -> GameRunner {
    let cost = ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 2,
    };
    removal_board("Chaos Warp", CHAOS_WARP, cost, true, theirs)
}

fn curse_of_the_swine(theirs: usize) -> GameRunner {
    let cost = ManaCost::Cost {
        shards: vec![ManaCostShard::X, ManaCostShard::Blue, ManaCostShard::Blue],
        generic: 0,
    };
    removal_board("Curse", CURSE_OF_THE_SWINE, cost, false, theirs)
}

fn cast_offer(runner: &GameRunner) -> Option<GameAction> {
    scored(runner.state(), P0)
        .into_iter()
        .find(|action| matches!(action, GameAction::CastSpell { .. }))
}

#[test]
fn chaos_warp_is_aimed_at_the_opponent() {
    let mut runner = chaos_warp(2);
    let cast = cast_offer(&runner).expect("the removal is castable");
    runner.act(cast).expect("cast");
    let targets = scored(runner.state(), P0);
    assert!(!targets.is_empty());
    for action in targets {
        let GameAction::ChooseTarget {
            target: Some(TargetRef::Object(id)),
        } = action
        else {
            panic!("a target is chosen: {action:?}");
        };
        assert_eq!(runner.state().objects[&id].controller, P1);
    }
}

#[test]
fn a_removal_with_only_its_own_targets_is_held() {
    // P1 controls nothing: every legal target of Chaos Warp is the robot's.
    assert!(cast_offer(&chaos_warp(0)).is_none());
    assert!(cast_offer(&curse_of_the_swine(0)).is_none());
}

#[test]
fn curse_of_the_swine_announces_no_more_than_the_opposing_creatures() {
    for (theirs, allowed) in [(1, vec![1]), (2, vec![1, 2])] {
        let mut runner = curse_of_the_swine(theirs);
        let cast = cast_offer(&runner).expect("the removal is castable");
        runner.act(cast).expect("cast");
        let mut offered: Vec<u32> = scored(runner.state(), P0)
            .into_iter()
            .filter_map(|action| match action {
                GameAction::ChooseX { value } => Some(value),
                _ => None,
            })
            .collect();
        offered.sort_unstable();
        assert!(
            !offered.is_empty() && offered.iter().all(|x| allowed.contains(x)),
            "{offered:?}"
        );
    }
}

#[test]
fn a_blink_may_still_take_its_own_creature() {
    let mut runner = removal_board(
        "Blink",
        "Exile target creature, then return it to the battlefield under its owner's control.",
        ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        },
        true,
        1,
    );
    let state = runner.state().clone();
    let cast = engine::ai_support::legal_actions(&state)
        .into_iter()
        .find(|action| matches!(action, GameAction::CastSpell { .. }))
        .expect("castable");
    runner.act(cast).expect("cast");
    assert!(scored(runner.state(), P0).iter().any(|action| matches!(
        action,
        GameAction::ChooseTarget { target: Some(TargetRef::Object(id)) }
            if runner.state().objects[id].controller == P0
    )));
}
