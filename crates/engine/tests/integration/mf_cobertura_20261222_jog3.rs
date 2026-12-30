//! Cobertura (faixa A, bloco jog3): cartas da fila jogadas pelo motor.

use engine::game::keywords::has_keyword;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::card_type::CoreType;
use engine::types::events::GameEvent;
use engine::types::game_state::GameRng;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaType, ManaUnit};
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

// ---------------------------------------------------------------------------
// Farideh, Devil's Chosen
// ---------------------------------------------------------------------------

const FARIDEH: &str = "Dark One's Own Luck — Whenever you roll one or more dice, Farideh gains flying and menace until end of turn. If any of those results was 10 or higher, draw a card.";

/// What one roll did with Farideh on the battlefield.
struct FaridehRoll {
    results: Vec<u8>,
    drawn: usize,
    flying_and_menace: bool,
}

/// P0 controls Farideh and casts a constructed sorcery reading `text`, with the
/// RNG reset to `seed` right before it resolves.
fn farideh_roll(seed: u64, text: &str) -> FaridehRoll {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B", "Top C"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let farideh = scenario
        .add_creature_from_oracle(P0, "Farideh, Devil's Chosen", 3, 3, FARIDEH)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dice Probe", false, text)
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    let mut committed = runner.cast(spell).commit();
    let state = committed.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
    let outcome = committed.resolve();
    let results = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::DieRolled {
                result: Some(result),
                ..
            } => Some(*result),
            _ => None,
        })
        .collect();
    assert!(runner.state().stack.is_empty(), "everything resolved");
    let state = runner.state();
    let farideh = &state.objects[&farideh];
    FaridehRoll {
        results,
        drawn: state.players[0].hand.len() + 1 - hand_before,
        flying_and_menace: has_keyword(farideh, &Keyword::Flying)
            && has_keyword(farideh, &Keyword::Menace),
    }
}

/// The first seed whose roll of `text` gives results satisfying `wanted`.
fn farideh_seed(text: &str, wanted: impl Fn(&[u8]) -> bool) -> u64 {
    (0..2000)
        .find(|&seed| wanted(&farideh_roll(seed, text).results))
        .expect("a seed with the wanted results")
}

/// CR 706.2: one die showing 10 or more — Farideh gains flying and menace and
/// her controller draws.
#[test]
fn farideh_draws_when_a_result_reaches_ten() {
    let seed = farideh_seed("Roll a d20.", |r| r == [14]);
    let roll = farideh_roll(seed, "Roll a d20.");
    assert!(roll.flying_and_menace);
    assert_eq!(roll.drawn, 1);
}

/// Control: a result under 10 still grants flying and menace, but draws
/// nothing.
#[test]
fn farideh_does_not_draw_under_ten() {
    let seed = farideh_seed("Roll a d20.", |r| r == [9]);
    let roll = farideh_roll(seed, "Roll a d20.");
    assert!(roll.flying_and_menace);
    assert_eq!(roll.drawn, 0);
}

/// CR 603.2c: two dice rolled at once are one trigger; "any of those results"
/// is satisfied by either of them, and the draw happens once.
#[test]
fn farideh_reads_every_die_of_the_batch() {
    const TWO: &str = "Roll two d20.";
    let seed = farideh_seed(TWO, |r| {
        r.len() == 2 && r.iter().filter(|&&x| x >= 10).count() == 1
    });
    let roll = farideh_roll(seed, TWO);
    assert_eq!(roll.drawn, 1, "results {:?}", roll.results);

    let seed = farideh_seed(TWO, |r| r.len() == 2 && r.iter().all(|&x| x < 10));
    let roll = farideh_roll(seed, TWO);
    assert_eq!(roll.drawn, 0, "results {:?}", roll.results);
    assert!(roll.flying_and_menace);
}

// ---------------------------------------------------------------------------
// Ebony Fly
// ---------------------------------------------------------------------------

const EBONY_FLY: &str = "This artifact enters tapped.\n{T}: Add {C}.\n{4}: Roll a d6. Until end of turn, you may have this artifact become an X/X Insect artifact creature with flying, where X is the result.\nWhenever this artifact attacks, another target attacking creature gains flying until end of turn.";

/// P0 pays {4} for Ebony Fly's roll and accepts or declines the animation.
/// Returns the roll's result and the fly's (power, toughness, is a flying
/// creature) afterwards.
fn ebony_fly(accept: bool) -> (u8, Option<i32>, Option<i32>, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let fly = scenario
        .add_artifact_from_oracle(P0, "Ebony Fly", EBONY_FLY)
        .id();
    let mut state = scenario.build().state().clone();
    for index in 0..4 {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(
                ManaType::Colorless,
                ObjectId(96_000 + index),
                false,
                Vec::new(),
            ),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let activation = runner.activate(fly, 1);
    let activation = if accept {
        activation.accept_optional()
    } else {
        activation.decline_optional()
    };
    let outcome = activation.resolve();
    let rolled = outcome
        .events()
        .iter()
        .find_map(|event| match event {
            GameEvent::DieRolled {
                sides: 6,
                result: Some(result),
                ..
            } => Some(*result),
            _ => None,
        })
        .expect("Ebony Fly rolls a d6");
    let state = runner.state();
    let fly = &state.objects[&fly];
    (
        rolled,
        fly.power,
        fly.toughness,
        fly.card_types.core_types.contains(&CoreType::Creature)
            && has_keyword(fly, &Keyword::Flying),
    )
}

/// CR 706.2 + CR 611.2a: accepting turns Ebony Fly into an X/X flying Insect
/// creature, X being the d6's result.
#[test]
fn ebony_fly_becomes_an_x_x_of_the_result() {
    let (rolled, power, toughness, flying_creature) = ebony_fly(true);
    assert!(flying_creature, "Ebony Fly is a flying creature");
    assert_eq!(power, Some(i32::from(rolled)));
    assert_eq!(toughness, Some(i32::from(rolled)));
}

/// Control: declining the "you may" leaves it a noncreature artifact.
#[test]
fn ebony_fly_stays_an_artifact_when_declined() {
    let (_, _, _, flying_creature) = ebony_fly(false);
    assert!(!flying_creature);
}
