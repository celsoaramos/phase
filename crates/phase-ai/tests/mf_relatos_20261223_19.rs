//! Report 68a44fe2 (23/12/2026): the robot cast Jace, Multiverse Architect and never
//! used him. The legend-rule charge for casting a second copy also hit the activated
//! abilities of the legendary permanent itself (`policies/anti_self_harm.rs`).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::score_candidates;

const JACE: &str =
    "[+1]: Draw two cards, then put a card from your hand on the bottom of your library.";
const KRENKO: &str =
    "{T}: Create X 1/1 red Goblin creature tokens, where X is the number of Goblins you control.";

/// `(activation, pass)` scores for a permanent with one activated ability. Easy is the
/// cheap level the table uses to prefilter forced decisions; it has no search.
fn scores(walker: bool, legendary: bool) -> (f64, f64) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let library = ["Swamp"; 30];
    scenario.with_library_top(P0, &library);
    scenario.with_library_top(P1, &library);
    let mut builder = if walker {
        scenario.add_planeswalker_from_oracle(P0, "Jace, Multiverse Architect", "Jace", 4, JACE)
    } else {
        scenario.add_creature_from_oracle(P0, "Krenko, Mob Boss", 3, 3, KRENKO)
    };
    if legendary {
        builder.as_legendary();
    }
    let source = builder.id();
    scenario
        .add_creature_to_hand(P0, "Uncastable", 6, 6)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 6,
        });
    scenario.add_creature(P1, "Six", 2, 4);
    let state = scenario.build().state().clone();
    let config = create_config(AiDifficulty::Easy, Platform::Native);
    let scored = score_candidates(&state, P0, &config);
    let of = |wanted: &dyn Fn(&GameAction) -> bool| {
        scored
            .iter()
            .find(|(action, _)| wanted(action))
            .map(|(_, score)| *score)
            .unwrap_or_else(|| panic!("missing candidate in {scored:?}"))
    };
    (
        of(&|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == source)),
        of(&|a| matches!(a, GameAction::PassPriority)),
    )
}

#[test]
fn a_legendary_permanents_own_ability_is_not_charged_as_a_second_copy() {
    for walker in [true, false] {
        let (legendary, pass) = scores(walker, true);
        let (ordinary, _) = scores(walker, false);
        assert!(
            (legendary - ordinary).abs() < 1e-6,
            "walker={walker}: legendary {legendary} vs ordinary {ordinary}"
        );
        if walker {
            assert!(legendary > pass, "Jace +1 {legendary} vs pass {pass}");
        }
    }
}
