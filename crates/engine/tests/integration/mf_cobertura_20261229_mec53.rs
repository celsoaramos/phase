//! Faixa C cobertura (mec53): defects found by the marcadas-C triage, each card
//! played through the production reducer with its printed Oracle text beside a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::{CoreType, Supertype};
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, RandomDraw, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

use engine::types::zones::Zone;
use rand::Rng;

const P2: PlayerId = PlayerId(2);

/// Pin the run's RNG so the coin flips come out as `outcomes`, in order.
fn pin_outcomes(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("bounded seed search finds the requested outcome sequence");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// Hand the turn and priority to `player` in the precombat main phase.
fn give_turn(runner: &mut GameRunner, player: PlayerId) {
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = WaitingFor::Priority { player };
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

// ---------------------------------------------------------------- Planar Chaos

const PLANAR_CHAOS: &str = "At the beginning of your upkeep, flip a coin. If you lose the flip, sacrifice this enchantment.\nWhenever a player casts a spell, that player flips a coin. If they lose the flip, counter that spell.";

/// P0 controls Planar Chaos; on P1's turn, P1 casts "You gain 3 life." with the
/// caster's flip pinned to `won`. Returns P1's life gain, the zone of the spell
/// and who flipped.
fn planar_chaos_cast(won: bool) -> (i32, Zone, Vec<PlayerId>) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Planar Chaos", PLANAR_CHAOS);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Gift of Life", false, "You gain 3 life.")
        .id();
    let mut runner = scenario.build();
    give_turn(&mut runner, P1);
    pin_outcomes(&mut runner, &[won]);
    let before = life(&runner, P1);
    let outcome = runner.cast(spell).resolve();
    let flippers = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, .. } => Some(*player_id),
            _ => None,
        })
        .collect();
    (life(&runner, P1) - before, outcome.zone_of(spell), flippers)
}

/// CR 705.2 + CR 608.2c + CR 701.6a: the caster flips; losing the flip counters
/// the spell, so its effect never happens.
#[test]
fn planar_chaos_counters_the_spell_when_its_caster_loses_the_flip() {
    let (gain, zone, flippers) = planar_chaos_cast(false);
    assert_eq!(
        flippers,
        vec![P1],
        "the caster flips, not Planar Chaos' controller"
    );
    assert_eq!(gain, 0, "the countered spell gains no life");
    assert_eq!(zone, Zone::Graveyard);
}

/// Control: winning the flip leaves the spell alone and it resolves.
#[test]
fn planar_chaos_lets_the_spell_resolve_when_its_caster_wins_the_flip() {
    let (gain, zone, flippers) = planar_chaos_cast(true);
    assert_eq!(flippers, vec![P1]);
    assert_eq!(gain, 3, "the uncountered spell resolves");
    assert_eq!(zone, Zone::Graveyard);
}

// ------------------------------------------------------------- The Ninth Doctor

const NINTH_DOCTOR: &str = "Haste\nInto the TARDIS \u{2014} Whenever The Ninth Doctor becomes untapped during your untap step, you get an additional upkeep step after this step.";

/// Pass from P2's end step through P0's next turn up to its draw step,
/// counting the upkeep steps P0's turn begins.
fn upkeeps_of_p0_next_turn(runner: &mut GameRunner) -> usize {
    let mut upkeeps = 0;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::Draw {
            return upkeeps;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt before P0's draw step: {other:?}"),
        };
        let result = runner.act(action).expect("passing priority is legal");
        upkeeps += result
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    GameEvent::PhaseChanged {
                        phase: Phase::Upkeep
                    }
                )
            })
            .count();
    }
    panic!("P0's draw step was never reached");
}

/// P0's Ninth Doctor, `tapped` or not, at the end of P2's turn (P0 is next).
fn ninth_doctor_board(tapped: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::End);
    let doctor = scenario
        .add_creature_from_oracle(P0, "The Ninth Doctor", 3, 3, NINTH_DOCTOR)
        .id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    give_turn(&mut runner, P2);
    runner.state_mut().objects.get_mut(&doctor).unwrap().tapped = tapped;
    (runner, doctor)
}

/// CR 502.3 + CR 603.2 + CR 500.9: untapping in P0's untap step triggers, and
/// P0's turn gets a second upkeep step.
#[test]
fn ninth_doctor_untapping_in_your_untap_step_adds_an_upkeep() {
    let (mut runner, doctor) = ninth_doctor_board(true);
    assert_eq!(upkeeps_of_p0_next_turn(&mut runner), 2);
    assert!(!runner.state().objects[&doctor].tapped);
}

/// Control: nothing to untap, so the turn has its one upkeep.
#[test]
fn ninth_doctor_already_untapped_adds_no_upkeep() {
    let (mut runner, _) = ninth_doctor_board(false);
    assert_eq!(upkeeps_of_p0_next_turn(&mut runner), 1);
}

/// Control: an untap outside the untap step (a spell in the main phase) does
/// not trigger.
#[test]
fn ninth_doctor_untapped_by_a_spell_does_not_trigger() {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let doctor = scenario
        .add_creature_from_oracle(P0, "The Ninth Doctor", 3, 3, NINTH_DOCTOR)
        .id();
    let untap = scenario
        .add_spell_to_hand_from_oracle(P0, "Refresh", true, "Untap target creature.")
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&doctor).unwrap().tapped = true;
    let outcome = runner.cast(untap).target_object(doctor).resolve();
    assert_eq!(outcome.zone_of(untap), Zone::Graveyard);
    assert!(
        !runner.state().objects[&doctor].tapped,
        "the spell untaps it"
    );
    assert!(
        runner.state().stack.is_empty(),
        "no Into the TARDIS trigger"
    );
    assert!(runner.state().extra_phases.is_empty());
}

#[test]
fn ninth_doctor_parses_the_untap_step_window() {
    let parsed = engine::parser::parse_oracle_text(
        NINTH_DOCTOR,
        "The Ninth Doctor",
        &["Haste".to_string()],
        &["Creature".to_string()],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(trigger.mode, engine::types::triggers::TriggerMode::Untaps);
    assert!(
        trigger.condition.is_some(),
        "the untap-step window is kept on the trigger"
    );
}

// ------------------------------------------------------------ The Eleventh Hour

const ELEVENTH_HOUR: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} Search your library for a Doctor card, reveal it, put it into your hand, then shuffle.\nII \u{2014} Create a Food token and a 1/1 white Human creature token with \"Doctor spells you cast cost {1} less to cast.\"\nIII \u{2014} Create a token that's a copy of target creature, except it's a legendary Alien named Prisoner Zero.";

/// P0's Eleventh Hour on chapter II, from P0's upkeep to its precombat main:
/// chapter III copies `target` (answering its target prompt). Returns the token.
fn eleventh_hour_copies(
    build: impl FnOnce(&mut GameScenario) -> ObjectId,
) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::Upkeep);
    let saga = scenario
        .add_creature(P0, "The Eleventh Hour", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(ELEVENTH_HOUR)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    let target = build(&mut scenario);
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    // The creature-type list is loaded from the card database in a real game;
    // the scenario starts with none, so name the ones this board uses (CR 205.3m).
    runner.state_mut().all_creature_types = vec!["Human".into(), "Soldier".into(), "Alien".into()];
    for _ in 0..200 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal action");
    }
    let token = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Prisoner Zero")
        .expect("chapter III creates Prisoner Zero");
    (runner, token)
}

/// CR 707.9b + CR 205.1a + CR 714.2b: the copy keeps the copied card types and
/// power, becomes legendary, and Alien replaces its creature types.
#[test]
fn eleventh_hour_copy_is_a_legendary_alien_named_prisoner_zero() {
    let (runner, token) = eleventh_hour_copies(|scenario| {
        scenario
            .add_creature(P1, "Veteran Soldier", 3, 2)
            .with_subtypes(vec!["Human", "Soldier"])
            .id()
    });
    let token = &runner.state().objects[&token];
    assert!(token.card_types.supertypes.contains(&Supertype::Legendary));
    assert_eq!(token.card_types.core_types, vec![CoreType::Creature]);
    assert_eq!(token.card_types.subtypes, vec!["Alien".to_string()]);
    assert_eq!((token.power, token.toughness), (Some(3), Some(2)));
    assert_eq!(token.controller, P0);
}

/// The card's ruling: the token keeps card types such as artifact but loses
/// any non-Alien subtype, Vehicle included. The original is untouched.
#[test]
fn eleventh_hour_copy_loses_non_alien_subtypes_but_keeps_card_types() {
    let mut original = ObjectId(0);
    let (runner, token) = eleventh_hour_copies(|scenario| {
        original = scenario
            .add_creature(P2, "Pilot Mech", 4, 4)
            .as_artifact_creature()
            .with_subtypes(vec!["Human", "Vehicle"])
            .id();
        original
    });
    let copy = &runner.state().objects[&token];
    assert!(copy.card_types.core_types.contains(&CoreType::Artifact));
    assert!(copy.card_types.core_types.contains(&CoreType::Creature));
    assert_eq!(copy.card_types.subtypes, vec!["Alien".to_string()]);
    let original = &runner.state().objects[&original];
    assert_eq!(original.name, "Pilot Mech");
    assert!(!original
        .card_types
        .supertypes
        .contains(&Supertype::Legendary));
    assert!(original
        .card_types
        .subtypes
        .contains(&"Vehicle".to_string()));
}
