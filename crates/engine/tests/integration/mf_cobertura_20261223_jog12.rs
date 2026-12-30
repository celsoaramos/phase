//! Cobertura, faixa A (jog12): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// "<instruction> before it fights" runs before the fight an earlier paragraph
// of the same spell describes (CR 608.2c + CR 701.14a): Savage Punch
// ---------------------------------------------------------------------------

const SAVAGE_PUNCH: &str = "Target creature you control fights target creature you don't control.\nFerocious \u{2014} The creature you control gets +2/+2 until end of turn before it fights if you control a creature with power 4 or greater.";

/// P0's 3/3 fights P1's 4/4. With `ferocious`, P0 also controls a 4/1.
/// Returns (P0's fighter zone, its power after the spell, P1's creature zone).
fn savage_punch(ferocious: bool) -> (Zone, Option<i32>, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let mine = scenario.add_creature(P0, "Mine", 3, 3).id();
    let theirs = scenario.add_creature(P1, "Theirs", 4, 4).id();
    if ferocious {
        scenario.add_creature(P0, "Big Friend", 4, 1);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Savage Punch", false, SAVAGE_PUNCH)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_objects(&[mine, theirs]).resolve();
    let state = runner.state();
    (
        state.objects[&mine].zone,
        state.objects[&mine].power,
        state.objects[&theirs].zone,
    )
}

/// Ferocious: the 3/3 is 5/5 before it fights, so it survives the 4/4's
/// damage and deals 5, and keeps the bonus until end of turn.
#[test]
fn savage_punch_ferocious_pumps_before_the_fight() {
    assert_eq!(
        savage_punch(true),
        (Zone::Battlefield, Some(5), Zone::Graveyard)
    );
}

/// Control: without a creature with power 4 or greater there is no bonus; the
/// 3/3 dies to the 4/4, which survives.
#[test]
fn savage_punch_without_ferocious_just_fights() {
    assert_eq!(
        savage_punch(false),
        (Zone::Graveyard, Some(3), Zone::Battlefield)
    );
}
