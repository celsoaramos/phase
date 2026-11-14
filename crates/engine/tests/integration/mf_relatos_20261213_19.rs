//! Relatos da mesa, rodada de 13/12/2026 19h.
//!
//! Mirror Box: "Each nontoken creature you control gets +1/+1 for each other
//! creature you control with the same name as that creature." In the layer
//! evaluation there is no selected target, so "that creature" is the
//! recipient (CR 613.4c), and the count compares names (CR 201.2). Before the
//! fix `SameNameAsParentTarget` read only a resolving ability's target and the
//! nontoken commander with four token copies got only the legendary +1/+1.

use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::game_state::LayersDirty;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

const MIRROR_BOX: &str = "The \"legend rule\" doesn't apply to permanents you control.\nEach legendary creature you control gets +1/+1.\nEach nontoken creature you control gets +1/+1 for each other creature you control with the same name as that creature.";

fn pt(runner: &GameRunner, id: ObjectId) -> (i32, i32) {
    let obj = &runner.state().objects[&id];
    (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0))
}

#[test]
fn mirror_box_counts_same_name_creatures_for_each_nontoken_recipient() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Mirror Box", MIRROR_BOX);
    let commander = scenario
        .add_creature(P0, "Council of Reeds", 2, 2)
        .as_legendary()
        .id();
    let token_a = scenario
        .add_creature(P0, "Council of Reeds", 2, 2)
        .as_legendary()
        .id();
    let token_b = scenario
        .add_creature(P0, "Council of Reeds", 2, 2)
        .as_legendary()
        .id();
    let bear_a = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let bear_b = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let lone = scenario.add_creature(P0, "Hill Giant", 3, 3).id();
    // Control: a same-name creature the opponent controls is not counted.
    scenario.add_creature(P1, "Grizzly Bears", 2, 2);

    let mut runner = scenario.build();
    for id in [token_a, token_b] {
        runner.state_mut().objects.get_mut(&id).unwrap().is_token = true;
    }
    runner.state_mut().layers_dirty = LayersDirty::full();
    evaluate_layers(runner.state_mut());

    // Nontoken legendary: +1/+1 (legendary) + 2 (the two token copies).
    assert_eq!(pt(&runner, commander), (5, 5));
    // Tokens: only the legendary bonus; the count is for nontoken creatures.
    assert_eq!(pt(&runner, token_a), (3, 3));
    assert_eq!(pt(&runner, token_b), (3, 3));
    // Two nontoken nonlegendary copies: each counts the other, not itself.
    assert_eq!(pt(&runner, bear_a), (3, 3));
    assert_eq!(pt(&runner, bear_b), (3, 3));
    // No other creature with its name: no bonus.
    assert_eq!(pt(&runner, lone), (3, 3));
}
