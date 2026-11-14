//! Burn ability paid with a card from hand (`tactical_gate/mf_flags_1201.rs`,
//! MagicFinder flag 2d05afc8): in the opponent's upkeep, with no artifact to
//! sacrifice, the robot discarded a creature card to Bullseye, Death Dealer to
//! deal 2 damage to a player at 32 life.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const BULLSEYE: &str = "{3}, {T}, Sacrifice an artifact or discard a nonland card: This creature deals 2 damage to any target.";

fn scored(state: &GameState, player: PlayerId) -> Vec<GameAction> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .into_iter()
        .map(|(action, _)| action)
        .collect()
}

fn offers_activation(actions: &[GameAction], source: ObjectId) -> bool {
    actions
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source))
}

fn engine_offers(state: &GameState, source: ObjectId) -> bool {
    let actions: Vec<GameAction> = engine::ai_support::build_decision_context(state)
        .candidates
        .iter()
        .map(|c| c.action.clone())
        .collect();
    offers_activation(&actions, source)
}

/// The robot (P0) with Bullseye, three lands and a creature card in hand, in the
/// opponent's upkeep; the opponent with a 3/3. `opponent_life` sets the
/// opponent's life; `small_foe` adds an opponent 1/2 that 2 damage kills.
fn board(opponent_life: i32, small_foe: bool) -> (GameState, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    let bullseye = scenario
        .add_creature_from_oracle(P0, "Bullseye, Death Dealer", 2, 3, BULLSEYE)
        .id();
    for _ in 0..3 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    scenario.add_creature_to_hand(P0, "Stark Industries Executive", 2, 2);
    scenario.add_creature(P1, "Opponent Bear", 3, 3);
    if small_foe {
        scenario.add_creature(P1, "Opponent Elf", 1, 2);
    }
    scenario.add_basic_land(P1, ManaColor::Green);
    let runner = scenario.build();
    let mut state = runner.state().clone();
    for player in state.players.iter_mut() {
        if player.id == P1 {
            player.life = opponent_life;
        }
    }
    state.active_player = P1;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    (state, bullseye)
}

#[test]
fn robot_does_not_discard_a_card_to_ping_the_face() {
    let (state, bullseye) = board(32, false);
    assert!(
        engine_offers(&state, bullseye),
        "o motor oferece a ativação"
    );
    assert!(
        !offers_activation(&scored(&state, P0), bullseye),
        "descartar uma carta por 2 de dano num jogador a 32 não vale a carta"
    );
}

#[test]
fn robot_may_discard_for_lethal_damage() {
    let (state, bullseye) = board(2, false);
    assert!(engine_offers(&state, bullseye));
    assert!(
        offers_activation(&scored(&state, P0), bullseye),
        "o oponente está a 2: o dano é letal e o gate não recusa"
    );
}

#[test]
fn robot_may_discard_to_kill_a_creature() {
    let (state, bullseye) = board(32, true);
    assert!(engine_offers(&state, bullseye));
    assert!(
        offers_activation(&scored(&state, P0), bullseye),
        "2 de dano matam o 1/2 do oponente: o gate não recusa"
    );
}
