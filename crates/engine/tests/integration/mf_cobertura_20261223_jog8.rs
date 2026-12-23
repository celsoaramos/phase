//! Cobertura, faixa A (jog8): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

// ---------------------------------------------------------------------------
// The upkeep's player chooses what to tap (CR 608.2d + CR 609.3): Tangle Wire
// ---------------------------------------------------------------------------

const TANGLE_WIRE: &str = "Fading 4 (This artifact enters with four fade counters on it. At the beginning of your upkeep, remove a fade counter from it. If you can't, sacrifice it.)\nAt the beginning of each player's upkeep, that player taps an untapped artifact, creature, or land they control for each fade counter on this artifact.";

struct TangleResult {
    /// (chooser, how many to pick, how many offered) of each tap prompt.
    prompts: Vec<(engine::types::player::PlayerId, usize, usize)>,
    /// P1's permanents left untapped after the upkeep.
    p1_untapped: usize,
    /// Whether any of P0's permanents got tapped.
    p0_tapped: bool,
}

/// P0 controls Tangle Wire with `fade` fade counters and an untapped land;
/// P1 controls `p1_lands` lands and a creature. Runs P1's upkeep.
fn tangle_wire(fade: u32, p1_lands: usize) -> TangleResult {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let wire = scenario
        .add_artifact_from_oracle(P0, "Tangle Wire", TANGLE_WIRE)
        .id();
    scenario.with_counter(wire, CounterType::Fade, fade);
    let p0_land = scenario.add_basic_land(P0, ManaColor::Green);
    let mut p1_permanents: Vec<ObjectId> = (0..p1_lands)
        .map(|_| scenario.add_basic_land(P1, ManaColor::Blue))
        .collect();
    p1_permanents.push(scenario.add_creature(P1, "P1 Bear", 2, 2).id());
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    assert_eq!(runner.state().active_player, P1, "P1's upkeep");
    let mut prompts = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.resolve_top();
            }
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                prompts.push((player, count, cards.len()));
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    })
                    .expect("choose what to tap");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    TangleResult {
        prompts,
        p1_untapped: p1_permanents
            .iter()
            .filter(|id| !state.objects[*id].tapped)
            .count(),
        p0_tapped: state.objects[&p0_land].tapped || state.objects[&wire].tapped,
    }
}

#[test]
fn tangle_wire_makes_the_upkeep_player_tap_one_per_fade_counter() {
    let result = tangle_wire(2, 3);
    // P1 chooses two of their four untapped permanents.
    assert_eq!(result.prompts, vec![(P1, 2, 4)]);
    assert_eq!(result.p1_untapped, 2);
    assert!(!result.p0_tapped);
}

#[test]
fn tangle_wire_taps_everything_when_short() {
    // Three fade counters, but P1 has only a land and a creature: both tap.
    let result = tangle_wire(3, 1);
    assert_eq!(result.p1_untapped, 0);
    assert!(result.prompts.iter().all(|(player, ..)| *player == P1));
    assert!(!result.p0_tapped);
}
