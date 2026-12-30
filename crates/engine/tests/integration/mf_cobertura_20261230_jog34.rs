//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 34: cartas da triagem
//! que pediam peça nova no motor. Cada teste joga a carta pelo motor com o
//! texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn priority_holder(state: &GameState) -> Option<PlayerId> {
    match state.waiting_for {
        WaitingFor::Priority { player } => Some(player),
        _ => None,
    }
}

/// Passes priority until `player` holds it, then casts `spell` for them.
fn cast_as(runner: &mut GameRunner, player: PlayerId, spell: ObjectId) {
    for _ in 0..10 {
        if priority_holder(runner.state()) == Some(player) {
            break;
        }
        act(runner, GameAction::PassPriority);
    }
    assert_eq!(priority_holder(runner.state()), Some(player));
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
}

/// Passes priority (ordering any simultaneous triggers as listed) until the
/// stack is empty again.
fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if runner.state().stack.is_empty() && matches!(waiting, WaitingFor::Priority { .. }) {
            return;
        }
        let action = match &waiting {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

// ---------------------------------------------------------------------------
// Faerie Artisans
// ---------------------------------------------------------------------------

const FAERIE_ARTISANS: &str = "Flying\nWhenever a nontoken creature an opponent controls enters, create a token that's a copy of that creature except it's an artifact in addition to its other types. Then exile all other tokens created with this creature.";

fn tokens_named(state: &GameState, name: &str) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].is_token && state.objects[id].name == name)
        .collect()
}

/// CR 607.2c + CR 701.7a: each opponent's creature gives Faerie Artisans' controller
/// an artifact copy of it, and the newest copy sends every earlier copy
/// Faerie Artisans made to exile. A token it did not create stays, as does
/// the copy just made.
#[test]
fn faerie_artisans_keeps_only_its_newest_copy() {
    let mut sc = GameScenario::new_n_player(3, 4101);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Faerie Artisans", 1, 4)
        .from_oracle_text_with_keywords(&["Flying"], FAERIE_ARTISANS);
    let bystander = sc.add_creature(P0, "Ficha Avulsa", 1, 1).id();
    let first = sc
        .add_creature_to_hand_from_oracle(P1, "Urso Rapido", 2, 2, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let second = sc
        .add_creature_to_hand_from_oracle(P2, "Lobo Rapido", 3, 3, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let own = sc
        .add_creature_to_hand_from_oracle(P0, "Gato Rapido", 1, 1, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&bystander)
        .unwrap()
        .is_token = true;

    // Control: a creature of Faerie Artisans' own controller makes no copy.
    cast_as(&mut runner, P0, own);
    resolve_stack(&mut runner);
    assert!(tokens_named(runner.state(), "Gato Rapido").is_empty());

    cast_as(&mut runner, P1, first);
    resolve_stack(&mut runner);
    let bear_copies = tokens_named(runner.state(), "Urso Rapido");
    assert_eq!(
        bear_copies.len(),
        1,
        "the first opponent's creature is copied"
    );
    let bear_copy = bear_copies[0];
    {
        let state = runner.state();
        assert_eq!(state.objects[&bear_copy].controller, P0);
        assert!(state.objects[&bear_copy]
            .card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Artifact));
    }

    cast_as(&mut runner, P2, second);
    resolve_stack(&mut runner);
    let state = runner.state();
    assert_eq!(
        tokens_named(state, "Lobo Rapido").len(),
        1,
        "the second opponent's creature is copied"
    );
    assert!(
        !state.battlefield.contains(&bear_copy),
        "the earlier copy Faerie Artisans made is exiled"
    );
    assert!(
        state.battlefield.contains(&bystander),
        "a token Faerie Artisans did not create stays"
    );
    assert_eq!(state.objects[&first].zone, Zone::Battlefield);
    assert_eq!(state.objects[&second].zone, Zone::Battlefield);
}

