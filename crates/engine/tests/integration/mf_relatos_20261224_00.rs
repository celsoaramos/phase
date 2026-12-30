//! Relatos da mesa, rodada de 24/12/2026 00h.

use super::support::shared_card_db;
use engine::ai_support::legal_actions_full;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Relato f084b541: Hawkeye's draw counts the damage it dealt to a token. Shoots a 1/1.
fn hand_after_hawkeye_kills(token: bool) -> usize {
    let db = shared_card_db().expect("fixture loads");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let hawkeye = scenario.add_real_card(P0, "Hawkeye, Avenging Archer", Zone::Battlefield, db);
    let victim = scenario.add_creature(P1, "Sculpture Treasure", 1, 1).id();
    scenario.with_library_top(P0, &["Card A", "Card B"]);
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&victim)
        .unwrap()
        .is_token = token;
    runner.activate(hawkeye, 0).target_object(victim).resolve();
    runner.advance_until_stack_empty();
    assert!(!runner
        .battlefield_names()
        .contains(&"Sculpture Treasure".to_string()));
    runner.state().players[0].hand.len()
}

#[test]
fn a_nontoken_killed_by_hawkeye_draws() {
    assert_eq!(hand_after_hawkeye_kills(false), 1);
}

#[test]
fn a_token_killed_by_hawkeye_draws() {
    assert_eq!(hand_after_hawkeye_kills(true), 1);
}

const LETHAL_SCHEME: &str = "Convoke (Your creatures can help cast this spell. Each creature you tap while casting this spell pays for {1} or one mana of that creature's color.)\nDestroy target creature or planeswalker. Each creature that convoked this spell connives. (Draw a card, then discard a card. If you discarded a nonland card, put a +1/+1 counter on that creature.)";

/// Relato bd8676ba: Lethal Scheme was never castable ("each creature that convoked this
/// spell connives" announced a target nothing could be). Returns whether the victim died
/// and the +1/+1 counters on the two convokers and on the creature that stayed out.
fn cast_lethal_scheme(convoke: bool) -> (bool, [u32; 3]) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scheme = scenario
        .add_spell_to_hand_from_oracle(P0, "Lethal Scheme", true, LETHAL_SCHEME)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 2,
        })
        .id();
    let own: Vec<_> = (0..3).map(|_| scenario.add_vanilla(P0, 2, 2)).collect();
    let victim = scenario.add_creature(P1, "Victim", 3, 3).id();
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let floating = if convoke { 2 } else { 4 };
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, scheme, false, vec![]); floating],
    );
    let mut runner = scenario.build();
    let (_, _, by_object) = legal_actions_full(runner.state());
    assert!(by_object.contains_key(&scheme), "the spell is offered");
    let convokers = if convoke { &own[..2] } else { &[] };
    runner
        .cast(scheme)
        .target_object(victim)
        .convoke_with(convokers)
        .resolve();
    // CR 101.4: which convoker connives first may be asked.
    for _ in 0..4 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => break,
            _ => legal_actions_full(runner.state())
                .0
                .first()
                .cloned()
                .expect("the prompt has an answer"),
        };
        runner.act(action).expect("listed actions are legal");
    }
    runner.advance_until_stack_empty();
    let counters = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (
        !runner.state().battlefield.contains(&victim),
        [counters(own[0]), counters(own[1]), counters(own[2])],
    )
}

#[test]
fn lethal_scheme_convokers_connive() {
    assert_eq!(cast_lethal_scheme(true), (true, [1, 1, 0]));
}

#[test]
fn lethal_scheme_paid_with_mana_only_destroys() {
    assert_eq!(cast_lethal_scheme(false), (true, [0, 0, 0]));
}

/// Relato 8a2bccb8: the opponent's library is halved once Ulamog is cast.
#[test]
fn ulamog_exiles_half_the_library_on_cast() {
    let db = shared_card_db().expect("fixture loads");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ulamog = scenario.add_real_card(P0, "Ulamog, the Defiler", Zone::Hand, db);
    scenario.with_library_top(P1, &["A", "B", "C", "D", "E"]);
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Colorless, ulamog, false, vec![]); 10],
    );
    let mut runner = scenario.build();
    runner.cast(ulamog).target_player(P1).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[1].library.len(), 2);
}
