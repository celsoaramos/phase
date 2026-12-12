//! Relatos da mesa de 12/12/2026, rodada das 19h UTC (MagicFinder).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const LAVINIA: &str = "Protection from red\nWhen Lavinia enters, detain each nonland permanent your opponents control with mana value 4 or less.";

/// Lavinia of the Tenth (relato 6a7933a0): "detain EACH nonland permanent your opponents
/// control with mana value 4 or less" was read as one target — only one of the two
/// small creatures was detained. CR 701.35a: every matching permanent is detained, none
/// is targeted, and a permanent above the threshold is not.
#[test]
fn lavinia_detains_each_small_nonland_permanent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lavinia = {
        let b =
            scenario.add_creature_to_hand_from_oracle(P0, "Lavinia of the Tenth", 4, 4, LAVINIA);
        b.id()
    };
    let small_a = {
        let mut b = scenario.add_creature(P1, "Battlewise Hoplite", 2, 3);
        b.with_mana_cost(ManaCost::generic(2));
        b.id()
    };
    let small_b = {
        let mut b = scenario.add_creature(P1, "Setessan Battle Priest", 1, 3);
        b.with_mana_cost(ManaCost::generic(2));
        b.id()
    };
    let big = {
        let mut b = scenario.add_creature(P1, "Big Dragon", 5, 5);
        b.with_mana_cost(ManaCost::generic(5));
        b.id()
    };
    let mine = {
        let mut b = scenario.add_creature(P0, "My Bear", 2, 2);
        b.with_mana_cost(ManaCost::generic(2));
        b.id()
    };
    let mut runner = scenario.build();
    let _ = runner.cast(lavinia).resolve();
    runner.advance_until_stack_empty();

    let state = runner.state();
    assert_eq!(
        state.objects[&lavinia].zone,
        Zone::Battlefield,
        "Lavinia resolved"
    );
    for id in [small_a, small_b] {
        assert!(
            state.objects[&id].detained_by.contains(&P0),
            "{} (mana value 2) is detained; waiting_for={:?}",
            state.objects[&id].name,
            state.waiting_for
        );
    }
    assert!(
        state.objects[&big].detained_by.is_empty(),
        "mana value 5 is not detained"
    );
    assert!(
        state.objects[&mine].detained_by.is_empty(),
        "own permanents are not detained"
    );
}

const GISA: &str = "If a creature an opponent controls would die, exile it instead.\nAt the beginning of your upkeep, put all creature cards exiled with Gisa onto the battlefield under your control. They gain decayed. (A creature with decayed can't block. When it attacks, sacrifice it at end of combat.)";

/// Gisa, Glorious Resurrector (relato f71874c5, "decay bug"): the creature Gisa brings
/// back must have decayed.
#[test]
fn gisa_returned_creature_gains_decayed() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Gisa, Glorious Resurrector", 4, 4, GISA);
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("P0 Card {i}"));
        scenario.add_card_to_library_top(P1, &format!("P1 Card {i}"));
    }
    let victim = {
        let mut b = scenario.add_creature(P1, "Lyra Stand-in", 3, 3);
        b.with_damage_marked(5);
        b.id()
    };
    let mut runner = scenario.build();
    // CR 704.3: state-based actions run when a player would receive priority.
    runner.act(GameAction::PassPriority).expect("pass");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&victim].zone,
        Zone::Exile,
        "Gisa exiled it"
    );
    // P1's turn, then P0's upkeep.
    pass_to_upkeep_of(&mut runner, P0);
    let state = runner.state();
    let back = state
        .battlefield
        .iter()
        .find(|id| state.objects[id].name == "Lyra Stand-in")
        .copied()
        .expect("Gisa returned the creature");
    let obj = &state.objects[&back];
    assert_eq!(obj.controller, P0);
    assert!(
        obj.has_keyword(&Keyword::Decayed),
        "returned creature has decayed: {:?}",
        obj.keywords
    );
}

const GIADA: &str = "Flying, vigilance\nEach other Angel you control enters with an additional +1/+1 counter on it for each Angel you already control.";

/// Same relato: the opponent's Gisa returned the relator's Angel under the OPPONENT's
/// control, and the relator's Giada, Font of Hope still put two +1/+1 counters on it.
/// CR 614.12: an "enters" replacement looks at the permanent as it would exist on the
/// battlefield — its controller is the player it enters under, not Giada's controller.
#[test]
fn giada_does_not_count_angel_entering_under_opponent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P1, "Gisa, Glorious Resurrector", 4, 4, GISA);
    {
        let mut b = scenario.add_creature_from_oracle(P0, "Giada, Font of Hope", 2, 2, GIADA);
        b.with_subtypes(vec!["Angel"]);
    }
    {
        let mut b = scenario.add_creature(P0, "Other Angel", 2, 2);
        b.with_subtypes(vec!["Angel"]);
    }
    let angel = {
        let mut b = scenario.add_creature(P0, "Lyra Stand-in", 3, 3);
        b.with_subtypes(vec!["Angel"]);
        b.with_damage_marked(5);
        b.id()
    };
    let mut runner = scenario.build();
    // CR 704.3: state-based actions run when a player would receive priority.
    runner.act(GameAction::PassPriority).expect("pass");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&angel].zone,
        Zone::Exile,
        "Gisa exiled it"
    );
    pass_to_upkeep_of(&mut runner, P1);
    let state = runner.state();
    let back = state
        .battlefield
        .iter()
        .find(|id| state.objects[id].name == "Lyra Stand-in")
        .copied()
        .expect("Gisa returned the Angel");
    let obj = &state.objects[&back];
    assert_eq!(obj.controller, P1, "it enters under Gisa's controller");
    assert!(
        obj.counters.values().all(|n| *n == 0),
        "Giada only counts Angels entering under ITS controller: {:?}",
        obj.counters
    );
}

/// Pass the turn (declaring no attackers or blockers) until `player`'s upkeep, then
/// resolve what triggered there.
fn pass_to_upkeep_of(runner: &mut GameRunner, player: PlayerId) {
    let start_turn = runner.state().turn_number;
    for _ in 0..200 {
        let s = runner.state();
        if s.turn_number > start_turn && s.active_player == player && s.phase == Phase::Upkeep {
            break;
        }
        let action = match &s.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("turn advances");
    }
    runner.advance_until_stack_empty();
}
