//! Cobertura (faixa A, bloco jog3): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::events::GameEvent;
use engine::types::game_state::GameRng;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Natural die results (CR 706.2): Critical Hit, Netherese Puzzle-Ward
// ---------------------------------------------------------------------------

const CRITICAL_HIT: &str = "Target creature gains double strike until end of turn.\nWhen you roll a natural 20, return this card from your graveyard to your hand. (A natural 20 is a roll that displays 20 on the die.)";

const NETHERESE_PUZZLE_WARD: &str = "Focus Beam — At the beginning of your upkeep, roll a d4. Scry X, where X is the result.\nPerfect Illumination — Whenever you roll a die's highest natural result, draw a card.";

/// Outcome of one constructed roll: the natural and final results the engine
/// emitted, the zone Critical Hit ended in (when staged) and the cards P0 drew.
struct Roll {
    natural: u8,
    result: u8,
    critical_hit_zone: Option<Zone>,
    drawn: usize,
}

/// P0 casts a constructed sorcery whose text is `roll` (a die roll, perhaps
/// with a modifier), with the RNG reset to `seed` right before it resolves, so
/// the natural face is a property of the seed. Optionally stages Critical Hit
/// in P0's graveyard and Netherese Puzzle-Ward on P0's battlefield.
fn roll(seed: u64, die: Die, critical_hit: bool, puzzle_ward: bool) -> Roll {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for index in 0..die.hand {
        scenario.add_card_to_hand(P0, &format!("Hand Filler {index}"));
    }
    scenario.with_library_top(P0, &["Top A", "Top B", "Top C"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let critical = critical_hit.then(|| {
        scenario
            .add_spell_to_graveyard(P0, "Critical Hit", true)
            .from_oracle_text(CRITICAL_HIT)
            .id()
    });
    if puzzle_ward {
        scenario.add_artifact_from_oracle(P0, "Netherese Puzzle-Ward", NETHERESE_PUZZLE_WARD);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Die Probe", false, die.text)
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    let mut committed = runner.cast(spell).commit();
    let state = committed.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
    let outcome = committed.resolve();
    let (natural, result) = outcome
        .events()
        .iter()
        .find_map(|event| match event {
            GameEvent::DieRolled {
                natural: Some(natural),
                result: Some(result),
                ..
            } => Some((*natural, *result)),
            _ => None,
        })
        .expect("the probe rolls a die");
    assert!(
        runner.state().stack.is_empty(),
        "the roll and its triggers resolved"
    );
    let state = runner.state();
    Roll {
        natural,
        result,
        critical_hit_zone: critical.map(|id| state.objects[&id].zone),
        drawn: state.players[0].hand.len() + 1 - hand_before,
    }
}

/// The first seed whose roll of `die` shows `natural` on the die.
fn seed_for(die: Die, natural: u8) -> u64 {
    (0..2000)
        .find(|&seed| roll(seed, die, false, false).natural == natural)
        .unwrap_or_else(|| panic!("no seed rolls a natural {natural}"))
}

/// A constructed roll: its text and how many other cards P0 holds while it
/// resolves (the modifier, when there is one, counts them).
#[derive(Clone, Copy)]
struct Die {
    text: &'static str,
    hand: usize,
}

const D20: Die = Die {
    text: "Roll a d20.",
    hand: 0,
};
const D20_MINUS_ONE: Die = Die {
    text: "Roll a d20 and subtract the number of cards in your hand.",
    hand: 1,
};
const D20_PLUS_FIVE: Die = Die {
    text: "Roll a d20 and add the number of cards in your hand.",
    hand: 5,
};

/// CR 706.2: a natural 20 returns Critical Hit from the graveyard to its
/// owner's hand.
#[test]
fn critical_hit_returns_on_a_natural_twenty() {
    let seed = seed_for(D20, 20);
    let outcome = roll(seed, D20, true, false);
    assert_eq!((outcome.natural, outcome.result), (20, 20));
    assert_eq!(outcome.critical_hit_zone, Some(Zone::Hand));
}

/// Control: any other natural face leaves Critical Hit in the graveyard.
#[test]
fn critical_hit_stays_on_another_face() {
    let seed = seed_for(D20, 7);
    let outcome = roll(seed, D20, true, false);
    assert_eq!(outcome.natural, 7);
    assert_eq!(outcome.critical_hit_zone, Some(Zone::Graveyard));
}

/// CR 706.2: the trigger reads the natural face, not the modified result — a
/// natural 20 lowered to 19 still returns the card.
#[test]
fn critical_hit_reads_the_natural_face_under_a_modifier() {
    let seed = seed_for(D20_MINUS_ONE, 20);
    let outcome = roll(seed, D20_MINUS_ONE, true, false);
    assert_eq!((outcome.natural, outcome.result), (20, 19));
    assert_eq!(outcome.critical_hit_zone, Some(Zone::Hand));
}

/// Control: a natural 15 raised to a result of 20 is not a natural 20.
#[test]
fn critical_hit_ignores_a_modified_twenty() {
    let seed = seed_for(D20_PLUS_FIVE, 15);
    let outcome = roll(seed, D20_PLUS_FIVE, true, false);
    assert_eq!((outcome.natural, outcome.result), (15, 20));
    assert_eq!(outcome.critical_hit_zone, Some(Zone::Graveyard));
}

const D6: Die = Die {
    text: "Roll a d6.",
    hand: 0,
};
const D6_PLUS_ONE: Die = Die {
    text: "Roll a d6 and add the number of cards in your hand.",
    hand: 1,
};

/// CR 706.1a + CR 706.2: a d6 showing 6 is its highest natural result, so
/// Netherese Puzzle-Ward draws a card.
#[test]
fn puzzle_ward_draws_on_the_highest_natural_face() {
    let seed = seed_for(D6, 6);
    let outcome = roll(seed, D6, false, true);
    assert_eq!(outcome.natural, 6);
    assert_eq!(outcome.drawn, 1);
}

/// Control: a lower face draws nothing.
#[test]
fn puzzle_ward_draws_nothing_on_a_lower_face() {
    let seed = seed_for(D6, 3);
    let outcome = roll(seed, D6, false, true);
    assert_eq!(outcome.natural, 3);
    assert_eq!(outcome.drawn, 0);
}

/// Control: a natural 5 raised to 6 is not the die's highest natural result.
#[test]
fn puzzle_ward_ignores_a_modified_highest_result() {
    let seed = seed_for(D6_PLUS_ONE, 5);
    let outcome = roll(seed, D6_PLUS_ONE, false, true);
    assert_eq!((outcome.natural, outcome.result), (5, 6));
    assert_eq!(outcome.drawn, 0);
}

/// The highest face follows the die: a d20 needs a natural 20, so a natural 6
/// on a d20 draws nothing.
#[test]
fn puzzle_ward_highest_face_follows_the_die() {
    let seed = seed_for(D20, 6);
    assert_eq!(roll(seed, D20, false, true).drawn, 0);
    let seed = seed_for(D20, 20);
    assert_eq!(roll(seed, D20, false, true).drawn, 1);
}
