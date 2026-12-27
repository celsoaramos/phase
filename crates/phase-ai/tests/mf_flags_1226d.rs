//! MagicFinder report 534c555f (26/12/2026): the robot cast its commander, Giada, Font of Hope
//! (2/2), with the opponent's Elesh Norn, Grand Cenobite on the battlefield. It entered as a
//! 0/0 and died (CR 704.5f), and the commander tax went up for nothing.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const ELESH_NORN: &str = "Vigilance\nOther creatures you control get +2/+2.\n\
     Creatures your opponents control get -2/-2.";
const GIADA: &str = "Flying, vigilance\nEach other Angel you control enters with an additional \
     +1/+1 counter on it for each Angel you already control.\n\
     {T}: Add {W}. Spend this mana only to cast an Angel spell.";

struct Setup {
    toughness: i32,
    text: &'static str,
    command_zone: bool,
    norn: bool,
    /// Extra permanent of the robot's.
    helper: Option<&'static str>,
}

const REPORT: Setup = Setup {
    toughness: 2,
    text: GIADA,
    command_zone: true,
    norn: true,
    helper: None,
};

/// (the engine offers the cast, the robot still considers it)
fn cast_is_considered(setup: &Setup, difficulty: AiDifficulty) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let library = ["Plains"; 30];
    scenario.with_library_top(P0, &library);
    scenario.with_library_top(P1, &library);
    for _ in 0..4 {
        scenario.add_basic_land(P0, engine::types::mana::ManaColor::White);
    }
    let spell: ObjectId = scenario
        .add_creature_to_hand_from_oracle(P0, "Test Angel", 2, setup.toughness, setup.text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 1,
        })
        .id();
    if setup.command_zone {
        scenario.with_commander(spell);
    }
    if setup.norn {
        scenario.add_creature_from_oracle(P1, "Elesh Norn, Grand Cenobite", 4, 7, ELESH_NORN);
    }
    if let Some(text) = setup.helper {
        scenario.add_creature_from_oracle(P0, "Helper", 1, 5, text);
    }
    let mut runner = scenario.build();
    if setup.command_zone {
        runner.state_mut().format_config = engine::types::format::FormatConfig::commander();
    }
    let state = runner.state().clone();
    let is_cast = |a: &GameAction| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell);
    let offered = engine::ai_support::build_decision_context(&state)
        .candidates
        .iter()
        .any(|c| is_cast(&c.action));
    let config = create_config(difficulty, Platform::Native);
    let considered = score_candidates(&state, P0, &config)
        .iter()
        .any(|(a, _)| is_cast(a));
    (offered, considered)
}

#[test]
fn a_creature_the_opposing_static_kills_on_entry_is_held() {
    for command_zone in [true, false] {
        for difficulty in [AiDifficulty::Easy, AiDifficulty::VeryHard] {
            let setup = Setup {
                command_zone,
                ..REPORT
            };
            assert_eq!(
                cast_is_considered(&setup, difficulty),
                (true, false),
                "enters as a 0/0 and dies (command zone: {command_zone}, {difficulty:?})"
            );
        }
    }
}

#[test]
fn another_permanents_own_enters_trigger_does_not_open_the_gate() {
    let setup = Setup {
        helper: Some("When this creature enters, draw a card."),
        ..REPORT
    };
    assert_eq!(
        cast_is_considered(&setup, AiDifficulty::VeryHard),
        (true, false)
    );
}

#[test]
fn creatures_that_survive_or_pay_for_themselves_are_still_cast() {
    let cases = [
        (
            "no Elesh Norn",
            Setup {
                norn: false,
                ..REPORT
            },
        ),
        (
            "toughness 3 survives",
            Setup {
                toughness: 3,
                ..REPORT
            },
        ),
        (
            "own anthem keeps it alive",
            Setup {
                helper: Some("Other creatures you control get +1/+1."),
                ..REPORT
            },
        ),
        (
            "own enters trigger",
            Setup {
                text: "When this creature enters, draw a card.",
                ..REPORT
            },
        ),
        (
            "own dies trigger",
            Setup {
                text: "When this creature dies, draw a card.",
                ..REPORT
            },
        ),
        (
            "death payoff on the battlefield",
            Setup {
                helper: Some("Whenever another creature you control dies, draw a card."),
                ..REPORT
            },
        ),
        (
            "enters with a counter",
            Setup {
                text: "This creature enters with a +1/+1 counter on it.",
                ..REPORT
            },
        ),
    ];
    for (name, setup) in &cases {
        assert_eq!(
            cast_is_considered(setup, AiDifficulty::VeryHard),
            (true, true),
            "{name}"
        );
    }
}
