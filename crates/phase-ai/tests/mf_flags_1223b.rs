//! `tactical_gate/mf_flags_1223b.rs` (MagicFinder flag b8bac02f, 23/12/2026).
//! Solitude evoked in the opponent's first upkeep against an empty battlefield.
//! `mf_flags_1223c.rs` (6d73a1eb, 738d5744): removal on a dominated textless creature.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const ROBOT: PlayerId = PlayerId(1);
const SOLITUDE: &str = "Flash\nLifelink\nWhen this creature enters, exile up to one other target creature. That creature's controller gains life equal to its power.\nEvoke—Exile a white card from your hand.";

fn casts(state: &GameState, player: PlayerId) -> Vec<ObjectId> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .filter_map(|(action, _)| match action {
            GameAction::CastSpell { object_id, .. } => Some(object_id),
            _ => None,
        })
        .collect()
}

fn offered_casts(state: &GameState) -> usize {
    engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .filter(|c| matches!(c.action, GameAction::CastSpell { .. }))
        .count()
}

#[test]
fn flag_b8bac02f_solitude_is_not_evoked_on_an_empty_board() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-b8bac02f-solitude.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(
        offered_casts(&state) > 0,
        "the engine offers the evoke cast"
    );
    assert!(
        casts(&state, ROBOT).is_empty(),
        "the robot keeps both cards"
    );
}

fn board(opponent_creature: bool) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let solitude = scenario
        .add_creature_to_hand_from_oracle(P0, "Solitude", 3, 2, SOLITUDE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 3,
        })
        .with_color(vec![ManaColor::White])
        .id();
    scenario
        .add_creature_to_hand(P0, "White Card", 1, 1)
        .with_color(vec![ManaColor::White])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        });
    if opponent_creature {
        scenario.add_creature(P1, "Big Threat", 6, 6);
    }
    let state = scenario.build().state().clone();
    assert!(state.objects[&solitude]
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Evoke(_))));
    (state, solitude)
}

#[test]
fn evoke_stays_available_with_a_creature_to_exile() {
    let (empty, solitude) = board(false);
    assert!(offered_casts(&empty) > 0);
    assert!(!casts(&empty, P0).contains(&solitude));
    let (threat, solitude) = board(true);
    assert!(casts(&threat, P0).contains(&solitude));
}

fn removal_targets(better_text: &str) -> (Vec<ObjectId>, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let murder = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", true, "Destroy target creature.")
        .id();
    let plain = scenario.add_creature(P1, "Plain Body", 2, 2).id();
    let better = scenario
        .add_creature_from_oracle(P1, "Better Body", 2, 3, better_text)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&murder].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: murder,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the removal is announced");
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let targets = score_candidates(runner.state(), P0, &config)
        .into_iter()
        .filter_map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some(id),
            _ => None,
        })
        .collect();
    (targets, plain, better)
}

#[test]
fn removal_skips_a_textless_creature_another_target_dominates() {
    let (targets, plain, better) = removal_targets("{T}: Add {G}.");
    assert!(targets.contains(&better));
    assert!(!targets.contains(&plain));
}

#[test]
fn removal_keeps_both_when_the_better_one_pays_for_dying() {
    let (targets, plain, better) = removal_targets("When this creature dies, draw two cards.");
    assert!(targets.contains(&better) && targets.contains(&plain));
}
