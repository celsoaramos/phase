//! MagicFinder flag aeddd6b3 (30/12/2026) on the recorded position:
//! `policies::effect_classify::only_takes_the_target_players_permanents`.

use engine::game::scenario::GameRunner;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const HUMAN: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);
const VACUUM: ObjectId = ObjectId(131);
const KEFKA: ObjectId = ObjectId(199);

/// The recorded board with Leadership Vacuum announced, waiting for its target.
fn choosing_the_target(kefka_in_play: bool) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-aeddd6b3-leadership-vacuum.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let mut state = load_saved_game_state(&raw).expect("position restores");
    assert_eq!(state.objects[&VACUUM].name, "Leadership Vacuum");
    assert_eq!(state.objects[&KEFKA].controller, HUMAN);
    if !kefka_in_play {
        state.objects.get_mut(&KEFKA).unwrap().is_commander = false;
    }
    let mut runner = GameRunner::from_state(state);
    let card_id = runner.state().objects[&VACUUM].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: VACUUM,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Leadership Vacuum is castable");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { player: ROBOT, .. }
    ));
    runner.state().clone()
}

fn targets_on_offer(state: &GameState) -> Vec<PlayerId> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut players: Vec<PlayerId> = score_candidates(state, ROBOT, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .filter_map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Player(player)),
            } => Some(player),
            _ => None,
        })
        .collect();
    players.sort();
    players
}

#[test]
fn flag_aeddd6b3_leadership_vacuum_takes_the_opposing_commander() {
    assert_eq!(targets_on_offer(&choosing_the_target(true)), vec![HUMAN]);
}

/// With nothing to take, the robot still has a target to offer: the spell draws a card.
#[test]
fn without_an_opposing_commander_the_opponent_is_still_the_target() {
    assert_eq!(targets_on_offer(&choosing_the_target(false)), vec![HUMAN]);
}
