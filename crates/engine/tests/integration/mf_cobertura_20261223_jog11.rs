//! Cobertura, faixa A (jog11): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::EffectKind;
use engine::types::events::GameEvent;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

/// How many effects of `kind` resolved among `events`.
fn resolved(events: &[GameEvent], kind: EffectKind) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, GameEvent::EffectResolved { kind: found, .. } if *found == kind))
        .count()
}

// ---------------------------------------------------------------------------
// "deals N damage to target player [or planeswalker] and each creature that
// player [or that planeswalker's controller] controls" is ONE damage event
// (CR 120.3 + CR 608.2c): Chandra, Bold Pyromancer; Flame Wave
// ---------------------------------------------------------------------------

const CHANDRA_BOLD_PYROMANCER: &str = "+1: Add {R}{R}. Chandra deals 2 damage to target player.\n\u{2212}3: Chandra deals 3 damage to target creature or planeswalker.\n\u{2212}7: Chandra deals 10 damage to target player and each creature and planeswalker they control.";

/// P0 activates Chandra's −7 at `victim`. Each player controls a 4/4 and a
/// planeswalker with 12 loyalty. Returns (P0 life, P1 life, P0's 4/4 alive,
/// P1's 4/4 alive, P0's walker loyalty, P1's walker loyalty, DamageAll
/// resolutions, DealDamage resolutions).
fn chandra_ultimate(
    victim: PlayerId,
) -> (i32, i32, bool, bool, Option<u32>, Option<u32>, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let chandra = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Chandra, Bold Pyromancer",
            "Chandra",
            8,
            CHANDRA_BOLD_PYROMANCER,
        )
        .id();
    let mine = scenario.add_creature(P0, "Mine", 4, 4).id();
    let theirs = scenario.add_creature(P1, "Theirs", 4, 4).id();
    let my_walker = scenario
        .add_planeswalker_from_oracle(P0, "My Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let their_walker = scenario
        .add_planeswalker_from_oracle(P1, "Their Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let ultimate = runner.state().objects[&chandra]
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a.kind, engine::types::ability::AbilityKind::Activated))
        .map(|(i, _)| i)
        .nth(2)
        .expect("Chandra has three loyalty abilities");
    let outcome = runner
        .activate(chandra, ultimate)
        .target_player(victim)
        .resolve();
    let (damage_all, deal_damage) = (
        resolved(outcome.events(), EffectKind::DamageAll),
        resolved(outcome.events(), EffectKind::DealDamage),
    );
    let state = runner.state();
    (
        state.players[0].life,
        state.players[1].life,
        state.battlefield.contains(&mine),
        state.battlefield.contains(&theirs),
        state.objects.get(&my_walker).and_then(|o| o.loyalty),
        state.objects.get(&their_walker).and_then(|o| o.loyalty),
        damage_all,
        deal_damage,
    )
}

/// 10 damage to the targeted opponent and to each creature and planeswalker
/// they control, dealt by one DamageAll; nothing of the controller's is hit.
#[test]
fn chandra_bold_pyromancer_ultimate_is_one_damage_event() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker, all, single) =
        chandra_ultimate(P1);
    assert_eq!((my_life, their_life), (20, 10));
    assert!(mine, "the controller's creature is spared");
    assert!(!theirs, "their 4/4 takes 10 and dies");
    assert_eq!((my_walker, their_walker), (Some(12), Some(2)));
    assert_eq!((all, single), (1, 0), "one damage instruction, one event");
}

/// Control: aimed at its own controller, the population follows the target.
#[test]
fn chandra_bold_pyromancer_ultimate_follows_the_target() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker, all, single) =
        chandra_ultimate(P0);
    assert_eq!((my_life, their_life), (10, 20));
    assert!(!mine);
    assert!(theirs);
    assert_eq!((my_walker, their_walker), (Some(2), Some(12)));
    assert_eq!((all, single), (1, 0));
}

const FLAME_WAVE: &str = "Flame Wave deals 4 damage to target player or planeswalker and each creature that player or that planeswalker's controller controls.";

/// P0 casts Flame Wave at P1's planeswalker (`at_walker`) or at P1. Returns
/// (P1 life, P1's walker loyalty, damage on P1's creature, damage on P0's
/// creature, DamageAll resolutions, DealDamage resolutions).
fn flame_wave(at_walker: bool) -> (i32, Option<u32>, u32, u32, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let theirs = scenario.add_creature(P1, "Theirs", 0, 9).id();
    let mine = scenario.add_creature(P0, "Mine", 0, 9).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P1, "Their Walker", "Test", 9, "+1: You gain 1 life.")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Flame Wave", false, FLAME_WAVE)
        .id();
    let mut runner = scenario.build();
    let cast = runner.cast(spell);
    let outcome = if at_walker {
        cast.target_objects(&[walker]).resolve()
    } else {
        cast.target_player(P1).resolve()
    };
    (
        runner.state().players[1].life,
        runner.state().objects.get(&walker).and_then(|o| o.loyalty),
        outcome.damage_marked(theirs),
        outcome.damage_marked(mine),
        resolved(outcome.events(), EffectKind::DamageAll),
        resolved(outcome.events(), EffectKind::DealDamage),
    )
}

/// Aimed at the planeswalker: it and its controller's creature take 4 in one
/// event; the controller's life and the caster's creature are untouched.
#[test]
fn flame_wave_at_a_planeswalker_hits_it_and_its_controllers_creatures() {
    assert_eq!(flame_wave(true), (20, Some(5), 4, 0, 1, 0));
}

/// Control: aimed at the player, the player and their creature take 4 and the
/// planeswalker is untouched.
#[test]
fn flame_wave_at_a_player_hits_the_player_and_their_creatures() {
    assert_eq!(flame_wave(false), (16, Some(9), 4, 0, 1, 0));
}
