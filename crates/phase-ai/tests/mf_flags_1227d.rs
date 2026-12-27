//! `tactical_gate/mf_flags_1227d.rs` (MagicFinder flag bbde4f0d, 27/12/2026): the weakest
//! creature named as the source of "deals damage equal to its power".

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::keywords::{Keyword, ProtectionTarget};
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const BITE: &str = "Target creature you control deals damage equal to its power to target creature an opponent controls.";

/// The names the robot still considers at the current target choice, sorted.
fn considered(state: &GameState, player: PlayerId) -> Vec<String> {
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    let mut names: Vec<_> = score_candidates(state, player, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .filter_map(|(action, _)| match action {
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(id)),
            } => Some(state.objects[&id].name.clone()),
            _ => None,
        })
        .collect();
    names.sort();
    names
}

/// The recorded position, moved back one choice: the report is about the token that got the
/// damage, but with a 2/2 as the source nothing bigger could die.
#[test]
fn flag_bbde4f0d_the_strongest_creature_deals_the_damage() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-bbde4f0d-bite-source.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    let WaitingFor::TargetSelection { selection, .. } = &state.waiting_for else {
        panic!("not a target choice");
    };
    assert_eq!(selection.current_legal_targets.len(), 3);
    assert_eq!(considered(&state, P1), ["Evercoat Ursine"]);
}

/// P0 casts the bite with `own` creatures against `theirs`, and is choosing the source.
fn sources(own: &[(&str, i32, i32)], theirs: &[(&str, i32, i32)], shielded: bool) -> Vec<String> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::Green);
    for _ in 0..10 {
        scenario.add_card_to_library_top(P0, "Library card");
        scenario.add_card_to_library_top(P1, "Library card");
    }
    for (name, power, toughness) in own {
        scenario.add_creature(P0, name, *power, *toughness);
    }
    for (name, power, toughness) in theirs {
        let mut creature = scenario.add_creature(P1, name, *power, *toughness);
        if shielded {
            creature.with_keyword(Keyword::Protection(ProtectionTarget::Color(
                ManaColor::Black,
            )));
        }
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Bite", false, BITE)
        .id();
    let mut runner = scenario.build();
    let object = runner.state_mut().objects.get_mut(&spell).unwrap();
    object.mana_cost = ManaCost::generic(1);
    let card_id = object.card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("the bite is castable");
    assert!(
        matches!(&runner.state().waiting_for, WaitingFor::TargetSelection { selection, .. } if selection.current_slot == 0 && selection.current_legal_targets.len() == own.len())
    );
    considered(runner.state(), P0)
}

#[test]
fn a_source_that_kills_less_is_not_named() {
    let theirs = [("Giant", 5, 5), ("Rat", 1, 1)];
    assert_eq!(
        sources(&[("Elf", 1, 1), ("Beast", 5, 4)], &theirs, false),
        ["Beast"]
    );
}

#[test]
fn sources_with_the_same_best_kill_stay_open() {
    let theirs = [("Bear", 2, 2)];
    assert_eq!(
        sources(&[("Ogre", 3, 3), ("Beast", 5, 4)], &theirs, false),
        ["Beast", "Ogre"]
    );
}

#[test]
fn a_kill_the_gate_cannot_read_keeps_every_source() {
    let theirs = [("Giant", 5, 5), ("Rat", 1, 1)];
    assert_eq!(
        sources(&[("Elf", 1, 1), ("Beast", 5, 4)], &theirs, true),
        ["Beast", "Elf"]
    );
}
