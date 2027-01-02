//! CR 701.6a + CR 207.2c + CR 701.23a + CR 201.2a: Invasive Surgery — "search
//! the graveyard, hand, and library of that spell's controller for any number
//! of cards with the same name as that spell". The post-noun "of <player>"
//! names the countered spell's controller, the same owner axis as Counterbore's
//! "its controller's graveyard, hand, and library".

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const INVASIVE_SURGERY: &str = "Counter target sorcery spell.\nDelirium — If there are four or more card types among cards in your graveyard, search the graveyard, hand, and library of that spell's controller for any number of cards with the same name as that spell, exile those cards, then that player shuffles.";

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Three players, P1's turn. P1 casts the sorcery "Lento" and holds another in
/// hand, one in the library and one in the graveyard; P2 holds a "Lento" too.
/// P0 answers with Invasive Surgery and takes every card the search offers.
/// With `delirium` P0's graveyard holds a creature, a land, an artifact and an
/// instant. Returns the runner and `[spell, hand, library, graveyard, p2_hand]`.
fn invasive_surgery(delirium: bool) -> (GameRunner, [ObjectId; 5]) {
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P1, "Lento", false, "Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let hand = sc.add_card_to_hand(P1, "Lento");
    sc.with_library_top(P1, &["B1", "B2"]);
    let library = sc.add_card_to_library_top(P1, "Lento");
    let graveyard = sc.add_creature_to_graveyard(P1, "Lento", 1, 1).id();
    let p2_hand = sc.add_card_to_hand(P2, "Lento");
    if delirium {
        sc.add_creature_to_graveyard(P0, "Morto", 1, 1);
        sc.add_land_to_graveyard(P0, "Terra");
        sc.add_artifact_to_graveyard(P0, "Sucata");
        sc.add_spell_to_graveyard(P0, "Raio", true);
    }
    let surgery = sc
        .add_spell_to_hand_from_oracle(P0, "Invasive Surgery", true, INVASIVE_SURGERY)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.cast(spell).commit();
    // CR 117.3d: priority passes in turn order (P1, P2, then P0) with the
    // sorcery still on the stack.
    for _ in 0..2 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
        "P0 gets priority with the sorcery on the stack: {:?}",
        runner.state().waiting_for
    );
    runner.cast(surgery).target_object(spell).commit();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::SearchChoice { cards, .. } => {
                act(&mut runner, GameAction::SelectCards { cards })
            }
            other => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| panic!("no legal answer to {other:?}"));
                act(&mut runner, action);
            }
        }
    }
    (runner, [spell, hand, library, graveyard, p2_hand])
}

/// CR 701.6a: the sorcery is countered. CR 207.2c (delirium) + CR 701.23a: every
/// card named like it in its controller's graveyard, hand and library is
/// exiled; the other player's copy stays.
#[test]
fn invasive_surgery_with_delirium_exiles_every_copy_of_the_countered_spell() {
    let (runner, [spell, hand, library, graveyard, p2_hand]) = invasive_surgery(true);
    let state = runner.state();
    for id in [spell, hand, library, graveyard] {
        assert_eq!(state.objects[&id].zone, Zone::Exile, "{id:?}");
    }
    assert_eq!(
        state.objects[&p2_hand].zone,
        Zone::Hand,
        "only the spell's controller's cards are searched"
    );
    assert_eq!(
        runner.state().players[1].hand.len(),
        0,
        "P1 drew nothing: Lento was countered"
    );
}

/// Control case: without delirium the sorcery is only countered.
#[test]
fn invasive_surgery_without_delirium_only_counters() {
    let (runner, [spell, hand, library, graveyard, p2_hand]) = invasive_surgery(false);
    let state = runner.state();
    assert_eq!(
        state.objects[&spell].zone,
        Zone::Graveyard,
        "countered into the graveyard"
    );
    assert_eq!(state.objects[&hand].zone, Zone::Hand);
    assert_eq!(state.objects[&library].zone, Zone::Library);
    assert_eq!(state.objects[&graveyard].zone, Zone::Graveyard);
    assert_eq!(state.objects[&p2_hand].zone, Zone::Hand);
}
