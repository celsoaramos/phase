//! MagicFinder "jogada ruim do robô" bd71d78f and 41e097c7, 26/12/2026
//! (`tactical_gate/mf_flags_1226b.rs`): Collective Resistance cast on the opponent's only
//! creature, and Scrapshooter's gift promised with nothing to destroy.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

fn considers(state: &GameState, player: PlayerId, wanted: impl Fn(&GameAction) -> bool) -> bool {
    assert!(legal_actions(state).iter().any(&wanted), "it is legal");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && wanted(action))
}

fn casts(state: &GameState, player: PlayerId, spell: ObjectId) -> bool {
    considers(
        state,
        player,
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell),
    )
}

const RESISTANCE: &str = "Escalate {G} (Pay this cost for each mode chosen beyond the first.)\n\
Choose one or more —\n\
• Destroy target artifact.\n\
• Destroy target enchantment.\n\
• Target creature gains hexproof and indestructible until end of turn.";

/// The recorded position: the robot is seat 1 and the only creature is the player's.
#[test]
fn flag_bd71d78f_collective_resistance_does_not_protect_the_opponent() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-bd71d78f-collective-resistance.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(!casts(&state, P1, ObjectId(129)));
}

fn resistance(more: impl FnOnce(&mut GameScenario)) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    scenario.add_creature(P1, "Their Creature", 2, 2);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Collective Resistance", true, RESISTANCE)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    more(&mut scenario);
    casts(scenario.build().state(), P0, spell)
}

#[test]
fn collective_resistance_is_kept_when_a_mode_helps_the_robot() {
    assert!(!resistance(|_| {}));
    assert!(resistance(|scenario| {
        scenario.add_artifact_from_oracle(P1, "Their Artifact", "{T}: Add {C}{C}.");
    }));
}

const SCRAPSHOOTER: &str = "Gift a card (You may promise an opponent a gift as you cast this \
spell. If you do, when it enters, they draw a card.)\n\
Reach\n\
When this creature enters, if the gift was promised, destroy target artifact or enchantment an \
opponent controls.";

/// Whether the robot, asked for the promise, still considers making it.
fn promises(artifact: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    if artifact {
        scenario.add_artifact_from_oracle(P1, "Their Artifact", "{T}: Add {C}{C}.");
    }
    let spell = scenario
        .add_creature_to_hand(P0, "Scrapshooter", 4, 4)
        .from_oracle_text_with_keywords(&["Gift", "Reach"], SCRAPSHOOTER)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let mut runner: GameRunner = scenario.build();
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id: runner.state().objects[&spell].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is accepted");
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::OptionalCostChoice { .. }
        ),
        "the promise is asked, got {:?}",
        runner.state().waiting_for
    );
    considers(runner.state(), P0, |action| {
        matches!(action, GameAction::DecideOptionalCost { index: 0 })
    })
}

#[test]
fn flag_41e097c7_a_gift_is_promised_only_for_something() {
    assert!(!promises(false));
    assert!(promises(true));
}
