//! MagicFinder flags 1fe895a9 and 9d79208d (30/12/2026), each on the recorded position:
//! `tactical_gate::mf_flags_1230b`.

use engine::game::casting::ability_condition_currently_met;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{DamageRecord, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const HUMAN: PlayerId = PlayerId(0);
const ROBOT: PlayerId = PlayerId(1);

fn position(bytes: &[u8]) -> GameState {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut raw)
        .expect("fixture inflates");
    load_saved_game_state(&raw).expect("position restores")
}

fn considers(state: &GameState, wanted: impl Fn(&GameAction) -> bool) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, ROBOT, &config)
        .into_iter()
        .any(|(action, score)| score.is_finite() && wanted(&action))
}

#[test]
fn flag_1fe895a9_spinerock_knoll_needs_the_damage() {
    const KNOLL: ObjectId = ObjectId(124);
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-1fe895a9-spinerock-knoll.json.gz"
    ));
    assert_eq!(state.objects[&KNOLL].name, "Spinerock Knoll");
    let plays_the_exiled_card = |action: &GameAction| matches!(action, GameAction::ActivateAbility { source_id, ability_index: 1, .. } if *source_id == KNOLL);
    assert!(!considers(&state, plays_the_exiled_card));

    state.damage_dealt_this_turn.push_back(DamageRecord {
        source_id: KNOLL,
        source_controller: ROBOT,
        target: TargetRef::Player(HUMAN),
        target_controller: HUMAN,
        amount: 7,
        ..Default::default()
    });
    assert!(
        considers(&state, plays_the_exiled_card),
        "with 7 damage dealt the exiled card is free"
    );
}

/// The other hideaway lands' conditions are read before the activation too.
#[test]
fn hideaway_conditions_are_read_before_the_activation() {
    let met = |text: &str, cards_in_hand: usize| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for i in 0..cards_in_hand {
            scenario.add_spell_to_hand_from_oracle(P1, &format!("Card {i}"), false, "Draw a card.");
        }
        for i in 0..21 {
            scenario.add_card_to_library_top(P0, &format!("Mine {i}"));
            scenario.add_card_to_library_top(P1, &format!("Theirs {i}"));
        }
        let land = scenario
            .add_land_from_oracle(P0, "Hideaway Land", text)
            .id();
        let runner = scenario.build();
        ability_condition_currently_met(runner.state(), land, 0)
    };
    const PLAY: &str = "{T}: You may play the exiled card without paying its mana cost if";
    let attacked = format!("{PLAY} you attacked with three or more creatures this turn.");
    assert_eq!(met(&attacked, 0), Some(false));
    let empty_hands = format!("{PLAY} each player has no cards in hand.");
    assert_eq!(met(&empty_hands, 1), Some(false));
    assert_eq!(met(&empty_hands, 0), Some(true));
    let small_library = format!("{PLAY} a library has twenty or fewer cards in it.");
    assert_eq!(met(&small_library, 0), Some(false));
}

const VAULT: ObjectId = ObjectId(162);
const BLOOD: ObjectId = ObjectId(22);

/// The recorded board wound back to the end of the human's turn, before the loop: the robot
/// at `life` with its lands untapped, then played forward to Mana Vault's question.
fn vault_question(life: i32, loop_in_play: bool) -> GameState {
    let mut state = position(include_bytes!(
        "fixtures/scenarios/mf-flag-9d79208d-mana-vault.json.gz"
    ));
    assert_eq!(state.objects[&VAULT].name, "Mana Vault");
    assert_eq!(state.objects[&BLOOD].name, "Exquisite Blood");
    state.stack.clear();
    state.auto_pass.clear();
    state.players[1].life = life;
    state.players[0].life = 15;
    if !loop_in_play {
        state.objects.get_mut(&BLOOD).unwrap().trigger_definitions = Default::default();
        state
            .objects
            .get_mut(&BLOOD)
            .unwrap()
            .base_trigger_definitions = Default::default();
    }
    state.active_player = HUMAN;
    state.priority_player = HUMAN;
    state.phase = Phase::End;
    state.waiting_for = WaitingFor::Priority { player: HUMAN };
    let mut runner = GameRunner::from_state(state);
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice {
                player, source_id, ..
            } => {
                assert_eq!((player, source_id), (ROBOT, VAULT));
                return runner.state().clone();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected wait {other:?}"),
        }
    }
    panic!("Mana Vault never asked");
}

#[test]
fn flag_9d79208d_mana_vault_is_untapped_when_its_damage_kills() {
    let declines =
        |action: &GameAction| *action == GameAction::DecideOptionalEffect { accept: false };
    let accepts =
        |action: &GameAction| *action == GameAction::DecideOptionalEffect { accept: true };

    let facing_the_loop = vault_question(40, true);
    assert!(!considers(&facing_the_loop, declines));
    assert!(considers(&facing_the_loop, accepts));

    let no_loop = vault_question(40, false);
    assert!(considers(&no_loop, declines), "1 damage alone is a choice");

    let last_point = vault_question(1, false);
    assert!(!considers(&last_point, declines), "1 damage at 1 life");
}
