//! MagicFinder, 31/12/2026: life and mana the robot threw away, by class, measured in nine
//! days of games against people (4,561 games on Hard).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const TOXIC_DELUGE: &str = "As an additional cost to cast this spell, pay X life.\n\
     All creatures get -X/-X until end of turn.";
const VICIOUS_RIVALRY: &str = "As an additional cost to cast this spell, pay X life.\n\
     Destroy all artifacts and creatures with mana value X or less.";
const MUTAVAULT: &str = "{T}: Add {C}.\n{1}: This land becomes a 2/2 creature with all \
     creature types until end of turn. It's still a land.";
const LATHLISS: &str = "Flying\n{1}{R}: Dragons you control get +1/+0 until end of turn.";
const GINGERBRUTE: &str = "Haste\n{1}: This creature can't be blocked this turn except by \
     creatures with haste.";
const WAR_ROOM: &str = "{T}: Add {C}.\n{3}, {T}, Pay 5 life: Draw a card.";
const PATH: &str = "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle.";

fn board(phase: Phase, lands: usize, color: ManaColor) -> GameScenario {
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    scenario.with_library_top(P0, &["Swamp"; 30]);
    scenario.with_library_top(P1, &["Swamp"; 30]);
    for _ in 0..lands {
        scenario.add_basic_land(P0, color);
    }
    scenario
}

fn considered(state: &GameState) -> Vec<(GameAction, f64)> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, P0, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .collect()
}

fn acts_with(state: &GameState, id: ObjectId) -> bool {
    considered(state).iter().any(|(action, _)| match action {
        GameAction::CastSpell { object_id, .. } => *object_id == id,
        GameAction::ActivateAbility { source_id, .. } => *source_id == id,
        _ => false,
    })
}

/// The engine offers the play: a refusal in the test is the robot's, not the rules'.
fn offered(state: &GameState, id: ObjectId) -> bool {
    engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .any(|candidate| match &candidate.action {
            GameAction::CastSpell { object_id, .. } => *object_id == id,
            GameAction::ActivateAbility { source_id, .. } => *source_id == id,
            _ => false,
        })
}

/// Same board, in the opponent's turn, the robot holding priority.
fn in_the_opponents_turn(runner: &mut GameRunner) {
    let state = runner.state_mut();
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
}

fn chosen_x(life: i32, creatures: &[(PlayerId, i32, i32)], text: &str) -> Vec<u32> {
    let mut scenario = board(Phase::PreCombatMain, 4, ManaColor::Black);
    scenario.with_life(P0, life);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Sweeper", false, text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 2,
        })
        .id();
    for (index, (owner, power, toughness)) in creatures.iter().enumerate() {
        scenario
            .add_creature(*owner, &format!("Body {index}"), *power, *toughness)
            .with_mana_cost(ManaCost::generic(*toughness as u32));
    }
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("announce the sweeper");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::ChooseXValue { .. }
    ));
    considered(runner.state())
        .into_iter()
        .filter_map(|(action, _)| match action {
            GameAction::ChooseX { value } => Some(value),
            _ => None,
        })
        .collect()
}

/// The report: 39 life paid for two creatures with toughness 1.
#[test]
fn toxic_deluge_pays_the_toughness_and_not_a_point_more() {
    assert_eq!(chosen_x(40, &[(P1, 2, 1), (P1, 2, 1)], TOXIC_DELUGE), [1]);
    assert_eq!(chosen_x(40, &[(P1, 5, 5), (P1, 2, 2)], TOXIC_DELUGE), [5]);
    // The 1/9 is not worth seven more life; the two attackers are worth two.
    assert_eq!(
        chosen_x(20, &[(P1, 3, 2), (P1, 3, 2), (P1, 1, 9)], TOXIC_DELUGE),
        [2]
    );
    // The robot's own 6/6 stays when a smaller X already clears the other side.
    assert_eq!(
        chosen_x(30, &[(P1, 4, 3), (P1, 4, 3), (P0, 6, 6)], TOXIC_DELUGE),
        [3]
    );
}

#[test]
fn a_life_paid_destroy_reads_mana_values() {
    assert_eq!(
        chosen_x(40, &[(P1, 4, 2), (P1, 4, 3)], VICIOUS_RIVALRY),
        [3]
    );
}

#[test]
fn a_life_paid_sweep_needs_something_to_sweep() {
    let cast = |creatures: &[(PlayerId, i32, i32)]| {
        let mut scenario = board(Phase::PreCombatMain, 4, ManaColor::Black);
        scenario.with_life(P0, 30);
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Toxic Deluge", false, TOXIC_DELUGE)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Black],
                generic: 2,
            })
            .id();
        for (owner, power, toughness) in creatures {
            scenario.add_creature(*owner, "Body", *power, *toughness);
        }
        let state = scenario.build().state().clone();
        assert!(offered(&state, spell));
        acts_with(&state, spell)
    };
    assert!(!cast(&[]));
    assert!(!cast(&[(P0, 4, 4), (P1, 1, 5)]));
    assert!(cast(&[(P1, 4, 4), (P1, 4, 4), (P1, 3, 3)]));
}

#[test]
fn life_is_not_paid_for_a_card_near_the_end() {
    let activates = |life: i32| {
        let mut scenario = board(Phase::PreCombatMain, 4, ManaColor::Black);
        scenario.with_life(P0, life);
        let room = scenario.add_land_from_oracle(P0, "War Room", WAR_ROOM).id();
        let state = scenario.build().state().clone();
        assert!(offered(&state, room));
        acts_with(&state, room)
    };
    assert!(!activates(10));
    assert!(!activates(15));
    assert!(activates(40));
}

#[test]
fn a_man_land_waits_for_combat() {
    let animates = |phase: Phase, opponents_turn: bool| {
        let mut scenario = board(phase, 4, ManaColor::White);
        let land = scenario
            .add_land_from_oracle(P0, "Mutavault", MUTAVAULT)
            .id();
        scenario.add_creature(P1, "Bear", 2, 2);
        let mut runner = scenario.build();
        if opponents_turn {
            in_the_opponents_turn(&mut runner);
        }
        assert!(offered(runner.state(), land), "{phase:?}");
        acts_with(runner.state(), land)
    };
    for phase in [Phase::Upkeep, Phase::Draw, Phase::End] {
        assert!(!animates(phase, false), "own {phase:?}");
    }
    for phase in [
        Phase::Upkeep,
        Phase::Draw,
        Phase::PreCombatMain,
        Phase::PostCombatMain,
        Phase::End,
    ] {
        assert!(!animates(phase, true), "opponent's {phase:?}");
    }
    assert!(animates(Phase::BeginCombat, false));
}

#[test]
fn a_team_pump_waits_for_combat() {
    let pumps = |phase: Phase, opponents_turn: bool| {
        let mut scenario = board(phase, 4, ManaColor::Red);
        let dragon = scenario
            .add_creature_from_oracle(P0, "Dragon", 6, 6, LATHLISS)
            .with_subtypes(vec!["Dragon"])
            .id();
        let mut runner = scenario.build();
        if opponents_turn {
            in_the_opponents_turn(&mut runner);
        }
        assert!(offered(runner.state(), dragon), "{phase:?}");
        acts_with(runner.state(), dragon)
    };
    assert!(!pumps(Phase::Upkeep, false));
    assert!(!pumps(Phase::PreCombatMain, false));
    assert!(!pumps(Phase::End, false));
    assert!(!pumps(Phase::Upkeep, true));
    assert!(pumps(Phase::BeginCombat, false));
}

#[test]
fn evasion_is_granted_once_and_only_before_blocks() {
    let mut scenario = board(Phase::PreCombatMain, 5, ManaColor::Red);
    let brute = scenario
        .add_creature_from_oracle(P0, "Gingerbrute", 1, 1, GINGERBRUTE)
        .id();
    scenario.add_creature(P1, "Bear", 2, 2);
    let mut runner = scenario.build();
    assert!(acts_with(runner.state(), brute));
    let activate = GameAction::ActivateAbility {
        source_id: brute,
        ability_index: 0,
        payment_mode: CastPaymentMode::Auto,
    };
    runner.act(activate).expect("activate once");
    assert!(offered(runner.state(), brute));
    assert!(!acts_with(runner.state(), brute), "already on the stack");
    runner.advance_until_stack_empty();
    assert!(offered(runner.state(), brute));
    assert!(!acts_with(runner.state(), brute), "already granted");

    let mut idle = {
        let mut scenario = board(Phase::Upkeep, 5, ManaColor::Red);
        scenario.add_creature_from_oracle(P0, "Gingerbrute", 1, 1, GINGERBRUTE);
        scenario.add_creature(P1, "Bear", 2, 2);
        scenario.build()
    };
    in_the_opponents_turn(&mut idle);
    let brute = *idle
        .state()
        .battlefield
        .iter()
        .find(|id| idle.state().objects[id].name == "Gingerbrute")
        .unwrap();
    assert!(offered(idle.state(), brute));
    assert!(!acts_with(idle.state(), brute));
}

#[test]
fn removal_waits_for_the_main_phase_of_the_same_turn() {
    let casts = |phase: Phase, opponents_turn: bool| {
        let mut scenario = board(phase, 2, ManaColor::White);
        let path = scenario
            .add_spell_to_hand_from_oracle(P0, "Path to Exile", true, PATH)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::White],
                generic: 0,
            })
            .id();
        scenario.add_creature(P1, "Ogre", 4, 3);
        let mut runner = scenario.build();
        if opponents_turn {
            in_the_opponents_turn(&mut runner);
        }
        assert!(offered(runner.state(), path));
        acts_with(runner.state(), path)
    };
    assert!(!casts(Phase::Upkeep, false));
    assert!(!casts(Phase::Draw, false));
    assert!(casts(Phase::PreCombatMain, false));
    assert!(casts(Phase::Upkeep, true));
}
