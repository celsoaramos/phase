//! CR 706.3b + CR 608.2c: reach guard for Journey to the Lost City's `1—9` row.
//!
//! PR #11706 lets a search's found cards reach a later die roll's results-table
//! rows (Druid of the Emerald Grove). An earlier revision did that by teaching
//! the GENERIC producer predicate to look inside every inline branch, which made
//! Journey's top-four exile start publishing its cards to the rows while the
//! `1—9` row still lowered "a land card from among those cards" to a mass move,
//! so accepting put EVERY exiled land onto the battlefield instead of one.
//!
//! The row now lowers to a one-card pick from the exiled set (CR 608.2d), and a
//! filtered single pick reads the rows' incoming set. This file drives the
//! printed card through its real upkeep trigger, with two lands among the
//! exiled cards, and pins that accepting moves exactly the chosen land and
//! declining moves none.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Verbatim Oracle text, including the printed em-dash result rows.
const JOURNEY_TO_THE_LOST_CITY: &str = "At the beginning of your upkeep, exile the top four cards of your library, then roll a d20.\n1\u{2014}9 | You may put a land card from among those cards onto the battlefield.\n10\u{2014}19 | Create a 2/2 green Wolf creature token, then put a +1/+1 counter on it for each creature card among those cards.\n20 | Put all permanent cards exiled with this enchantment onto the battlefield, then sacrifice it.";

struct JourneyRun {
    runner: GameRunner,
    face: Option<u8>,
    forest: ObjectId,
    plains: ObjectId,
    /// Whether an optional "you may" prompt surfaced and was answered.
    prompted: bool,
    /// Whether the land pick was offered, and with which cards.
    offered: Option<Vec<ObjectId>>,
}

fn drive(seed: u64, accept: bool) -> JourneyRun {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.add_enchantment_from_oracle(P0, "Journey to the Lost City", JOURNEY_TO_THE_LOST_CITY);
    // Spare cards below the exiled four so the draw step that follows has a card.
    for _ in 0..3 {
        scenario.add_card_to_library_top(P0, "Spare Card");
    }
    let forest = scenario
        .add_land_to_library_top(P0, "Forest")
        .with_subtypes(vec!["Forest"])
        .id();
    let plains = scenario
        .add_land_to_library_top(P0, "Plains")
        .with_subtypes(vec!["Plains"])
        .id();
    scenario.add_card_to_library_top(P0, "Exiled Spare A");
    scenario.add_card_to_library_top(P0, "Exiled Spare B");

    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    assert_eq!(
        runner.state().stack.len(),
        1,
        "reach guard: Journey's upkeep trigger must be on the stack"
    );

    // Reset the RNG immediately before resolution so the seed -> face mapping
    // belongs to the documented seed rather than to setup activity.
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);

    let mut events: Vec<GameEvent> = Vec::new();
    for _ in 0..2 {
        events.extend(runner.act(GameAction::PassPriority).unwrap().events);
    }
    let mut prompted = false;
    if matches!(
        runner.state().waiting_for,
        WaitingFor::OptionalEffectChoice { .. }
    ) {
        prompted = true;
        events.extend(
            runner
                .act(GameAction::DecideOptionalEffect { accept })
                .unwrap()
                .events,
        );
    }
    // CR 608.2d: the accepted pick chooses one land among the exiled cards.
    let mut offered = None;
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                offered = Some(cards.clone());
                GameAction::SelectCards {
                    cards: vec![forest],
                }
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => break,
        };
        events.extend(runner.act(action).unwrap().events);
    }
    let face = events.iter().find_map(|event| match event {
        GameEvent::DieRolled {
            sides: 20,
            result: Some(result),
            ..
        } => Some(*result),
        _ => None,
    });
    JourneyRun {
        runner,
        face,
        forest,
        plains,
        prompted,
        offered,
    }
}

fn low_band_run(accept: bool) -> JourneyRun {
    for seed in 1..=500 {
        let run = drive(seed, accept);
        if run.face.is_some_and(|face| (1..=9).contains(&face)) {
            return run;
        }
    }
    panic!("no seed in 1..=500 rolled the 1-9 band");
}

fn zone_of(run: &JourneyRun, id: ObjectId) -> Zone {
    run.runner.state().objects[&id].zone
}

#[test]
fn journey_low_band_puts_exactly_the_chosen_exiled_land_onto_the_battlefield() {
    for accept in [true, false] {
        let run = low_band_run(accept);
        // REACH GUARD: the trigger resolved through the 1-9 row with both lands
        // exiled first, so the census below describes the row, not a run that
        // never exiled anything.
        assert!(
            matches!(run.runner.state().waiting_for, WaitingFor::Priority { .. }),
            "the trigger must finish resolving, got {:?}",
            run.runner.state().waiting_for
        );
        assert!(run.runner.state().stack.is_empty());
        assert!(run.prompted, "accept={accept}: \"you may\" is asked");
        if accept {
            let offered = run.offered.as_ref().expect("the land pick is offered");
            assert!(
                offered.contains(&run.forest) && offered.contains(&run.plains),
                "both exiled lands are candidates: {offered:?}"
            );
            assert_eq!(offered.len(), 2, "only the lands among the exiled cards");
            assert_eq!(
                (zone_of(&run, run.forest), zone_of(&run, run.plains)),
                (Zone::Battlefield, Zone::Exile),
                "exactly the chosen land enters"
            );
        } else {
            assert_eq!(run.offered, None);
            assert_eq!(
                (zone_of(&run, run.forest), zone_of(&run, run.plains)),
                (Zone::Exile, Zone::Exile),
                "declined: both lands stay exiled"
            );
        }
    }
}

/// The four exiled cards of a mixed library: a creature card, two lands and an
/// instant, so every row has something to read.
struct MixedRun {
    runner: GameRunner,
    face: u8,
    bear: ObjectId,
    forest: ObjectId,
    plains: ObjectId,
    bolt: ObjectId,
}

fn drive_mixed(seed: u64) -> Option<MixedRun> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.add_enchantment_from_oracle(P0, "Journey to the Lost City", JOURNEY_TO_THE_LOST_CITY);
    for _ in 0..3 {
        scenario.add_card_to_library_top(P0, "Spare Card");
    }
    let bear = scenario
        .add_creature_to_library_top(P0, "Exiled Bear", 2, 2)
        .id();
    let forest = scenario
        .add_land_to_library_top(P0, "Forest")
        .with_subtypes(vec!["Forest"])
        .id();
    let bolt = scenario
        .add_spell_to_library_top(P0, "Exiled Bolt", true)
        .id();
    let plains = scenario
        .add_land_to_library_top(P0, "Plains")
        .with_subtypes(vec!["Plains"])
        .id();

    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);

    let mut events: Vec<GameEvent> = Vec::new();
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, .. } => GameAction::SelectCards {
                cards: vec![cards[0]],
            },
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => break,
        };
        events.extend(runner.act(action).unwrap().events);
    }
    let face = events.iter().find_map(|event| match event {
        GameEvent::DieRolled {
            sides: 20,
            result: Some(result),
            ..
        } => Some(*result),
        _ => None,
    })?;
    Some(MixedRun {
        runner,
        face,
        bear,
        forest,
        plains,
        bolt,
    })
}

fn mixed_run_in(band: std::ops::RangeInclusive<u8>) -> MixedRun {
    for seed in 1..=2000 {
        if let Some(run) = drive_mixed(seed) {
            if band.contains(&run.face) {
                return run;
            }
        }
    }
    panic!("no seed in 1..=2000 rolled {band:?}");
}

/// CR 706.3b + CR 608.2c + CR 111.1: the 10—19 row creates a Wolf and puts one
/// +1/+1 counter on it for each creature card among the four exiled cards —
/// here exactly one (the Wolf itself is not one of "those cards").
#[test]
fn journey_middle_band_counts_the_exiled_creature_cards_on_the_wolf() {
    let run = mixed_run_in(10..=19);
    let state = run.runner.state();
    assert!(matches!(state.waiting_for, WaitingFor::Priority { .. }));
    assert!(state.stack.is_empty());
    let wolves: Vec<_> = state
        .battlefield
        .iter()
        .filter(|id| state.objects[*id].name == "Wolf")
        .collect();
    assert_eq!(wolves.len(), 1, "one Wolf token is created");
    let wolf = &state.objects[wolves[0]];
    assert_eq!(
        wolf.counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        1,
        "one creature card was exiled"
    );
    for id in [run.bear, run.forest, run.plains, run.bolt] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Exile,
            "the exiled cards stay exiled"
        );
    }
}

/// CR 706.3b + CR 110.1: the 20 row puts every permanent card exiled with the
/// enchantment onto the battlefield, leaves the instant in exile, and the
/// enchantment ("it" — no singular object precedes) is sacrificed.
#[test]
fn journey_top_face_returns_the_exiled_permanents_and_sacrifices_itself() {
    let run = mixed_run_in(20..=20);
    let state = run.runner.state();
    assert!(state.stack.is_empty());
    for id in [run.bear, run.forest, run.plains] {
        assert_eq!(state.objects[&id].zone, Zone::Battlefield, "{id:?} enters");
    }
    assert_eq!(state.objects[&run.bolt].zone, Zone::Exile);
    let journey = state
        .objects
        .values()
        .find(|obj| obj.name == "Journey to the Lost City")
        .expect("the enchantment exists");
    assert_eq!(
        journey.zone,
        Zone::Graveyard,
        "the enchantment is sacrificed"
    );
}
