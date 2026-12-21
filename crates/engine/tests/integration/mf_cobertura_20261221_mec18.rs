//! Cobertura (MEC, bloco mec18): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{CastingPermission, PlayPermissionStart};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Pass priority (and decline attacks) until the stack is empty again.
fn settle(runner: &mut GameRunner) {
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the stack never emptied");
}

/// Try to cast `spell` (free, no targets) for whoever holds priority. `true`
/// when the cast was accepted; the spell then resolves.
fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: Vec::new(),
        payment_mode: Default::default(),
    });
    if cast.is_err() {
        return false;
    }
    settle(runner);
    true
}

/// End the current turn, declining every attack.
fn pass_to_next_turn(runner: &mut GameRunner) {
    let turn = runner.state().turn_number;
    for _ in 0..120 {
        if runner.state().turn_number > turn {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("ending the turn");
    }
    panic!("the turn never ended");
}

/// Hand priority to `player` within the current step (the other player passes
/// first when needed).
fn give_priority_to(runner: &mut GameRunner, player: PlayerId) {
    for _ in 0..4 {
        match runner.state().waiting_for {
            WaitingFor::Priority { player: holder } if holder == player => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            ref other => panic!("expected a priority window, got {other:?}"),
        }
    }
    panic!("{player:?} never received priority");
}

const GALVANIC_RELAY: &str = "Exile the top card of your library. During your next turn, you may play that card.\nStorm (When you cast this spell, copy it for each spell cast before it this turn.)";

/// Galvanic Relay exiles P0's top card, an instant that draws a card.
fn galvanic_relay_setup() -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    let insight = sc
        .add_spell_to_library_top(P0, "Quick Insight", true)
        .with_mana_cost(free())
        .from_oracle_text("Draw a card.")
        .id();
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let relay = sc
        .add_spell_to_hand_from_oracle(P0, "Galvanic Relay", false, GALVANIC_RELAY)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    assert!(try_cast(&mut runner, relay), "Galvanic Relay is cast");
    (runner, insight)
}

/// CR 611.2a: "During your next turn, you may play that card." The exiled
/// card is unplayable for the rest of this turn and through the opponent's
/// turn, and becomes playable once P0's next turn begins.
#[test]
fn galvanic_relay_plays() {
    let (mut runner, insight) = galvanic_relay_setup();
    let state = runner.state();
    assert_eq!(state.objects[&insight].zone, Zone::Exile);
    assert!(
        state.objects[&insight]
            .casting_permissions
            .iter()
            .any(|p| matches!(
                p,
                CastingPermission::PlayFromExile {
                    starts: PlayPermissionStart::GranteeNextTurn,
                    granted_to,
                    ..
                } if *granted_to == P0
            )),
        "the exiled card carries a dormant play permission for P0"
    );
    assert!(
        !try_cast(&mut runner, insight),
        "the window has not opened during the turn Galvanic Relay resolved"
    );

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P1);
    give_priority_to(&mut runner, P0);
    assert!(
        !try_cast(&mut runner, insight),
        "the opponent's turn is not P0's next turn"
    );

    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    give_priority_to(&mut runner, P0);
    let hand_before = runner.state().players[0].hand.len();
    assert!(
        try_cast(&mut runner, insight),
        "the card is playable during P0's next turn"
    );
    assert_eq!(runner.state().objects[&insight].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 1);
}

/// CR 514.2 control: the window is that one turn. Left unplayed, the card
/// cannot be played once P0's next turn has ended.
#[test]
fn galvanic_relay_window_closes_after_that_turn() {
    let (mut runner, insight) = galvanic_relay_setup();
    pass_to_next_turn(&mut runner);
    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P0);
    pass_to_next_turn(&mut runner);
    assert_eq!(runner.state().active_player, P1);
    give_priority_to(&mut runner, P0);
    assert!(
        !try_cast(&mut runner, insight),
        "the permission ended with P0's next turn"
    );
    assert!(
        runner.state().objects[&insight]
            .casting_permissions
            .is_empty(),
        "the expired grant is pruned"
    );
}
