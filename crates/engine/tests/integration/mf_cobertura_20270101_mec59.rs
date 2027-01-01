//! MagicFinder coverage, lane C (mec59): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, PlayerManaAbilityRef};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Channel
// ---------------------------------------------------------------------------

const CHANNEL: &str = "Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.";

/// Three players, P0 active in its first main phase with Channel in hand and
/// two Forests.
fn channel_board() -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    s.add_basic_land(P0, ManaColor::Green);
    s.add_basic_land(P0, ManaColor::Green);
    let channel = s
        .add_spell_to_hand_from_oracle(P0, "Channel", false, CHANNEL)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        })
        .id();
    (s.build(), channel)
}

fn channel_resolved() -> GameRunner {
    let (mut runner, channel) = channel_board();
    runner.cast(channel).resolve();
    assert_eq!(
        runner.state().waiting_for,
        WaitingFor::Priority { player: P0 },
        "Channel resolved and P0 holds priority again"
    );
    runner
}

fn player_mana_offers(state: &GameState) -> Vec<PlayerManaAbilityRef> {
    legal_actions(state)
        .into_iter()
        .filter_map(|action| match action {
            GameAction::ActivatePlayerManaAbility { ability } => Some(ability),
            _ => None,
        })
        .collect()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn colorless(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize]
        .mana_pool
        .count_color(ManaType::Colorless)
}

#[test]
fn channel_lets_its_caster_pay_one_life_for_colorless_mana_any_number_of_times() {
    let mut runner = channel_resolved();
    let offers = player_mana_offers(runner.state());
    assert_eq!(
        offers.len(),
        1,
        "P0 has the granted mana ability: {offers:?}"
    );
    let ability = offers[0];

    for paid in 1..=3 {
        runner
            .act(GameAction::ActivatePlayerManaAbility { ability })
            .expect("P0 pays 1 life for {C}");
        assert_eq!(life(&runner, P0), 20 - paid);
        assert_eq!(colorless(&runner, P0), paid as usize);
        // CR 605.3b: the mana ability does not use the stack; P0 keeps priority.
        assert_eq!(
            runner.state().waiting_for,
            WaitingFor::Priority { player: P0 }
        );
        assert!(runner.state().stack.is_empty());
    }
    assert_eq!(life(&runner, P1), 20, "no other player pays");
    assert_eq!(life(&runner, P2), 20, "no other player pays");
}

#[test]
fn channel_mana_is_activated_while_paying_a_cost() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.enter_mana_payment(P0, None);
    assert!(
        player_mana_offers(runner.state()).contains(&ability),
        "CR 605.3a: offered in the mana payment window"
    );
    runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .expect("P0 activates it while paying");
    assert_eq!(life(&runner, P0), 19);
    assert_eq!(colorless(&runner, P0), 1);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::ManaPayment { player, .. } if player == P0
        ),
        "the payment window stays open"
    );
}

#[test]
fn channel_grants_nothing_to_the_other_players() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    {
        let st = runner.state_mut();
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "control: P1 has no granted mana ability"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(life(&runner, P1), 20);
    assert_eq!(life(&runner, P0), 20);
    assert_eq!(colorless(&runner, P1), 0);
}

#[test]
fn channel_ends_at_end_of_turn() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.advance_to_end_step();
    if runner.state().waiting_for == (WaitingFor::Priority { player: P0 }) {
        assert!(
            !player_mana_offers(runner.state()).is_empty(),
            "still offered in P0's own end step"
        );
    }
    // Cross into the next player's turn.
    for _ in 0..30 {
        if runner.state().active_player != P0 {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass toward the next turn");
    }
    assert_ne!(runner.state().active_player, P0);
    {
        let st = runner.state_mut();
        st.priority_player = P0;
        st.waiting_for = WaitingFor::Priority { player: P0 };
    }
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "CR 514.2: the until-end-of-turn grant is gone"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(life(&runner, P0), 20);
}

#[test]
fn channel_cannot_be_paid_without_life() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.state_mut().players[0].life = 0;
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "CR 119.4: 1 life can't be paid from 0 life"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(colorless(&runner, P0), 0);
}
