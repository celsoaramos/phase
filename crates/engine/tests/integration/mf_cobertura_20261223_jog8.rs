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

// ---------------------------------------------------------------------------
// The topmost card of a graveyard (CR 404.1 + CR 404.2): Soldevi Digger,
// Shallow Grave
// ---------------------------------------------------------------------------

const SOLDEVI_DIGGER: &str =
    "{2}: Put the top card of your graveyard on the bottom of your library.";
const SHALLOW_GRAVE: &str = "Return the top creature card of your graveyard to the battlefield. That creature gains haste until end of turn. Exile it at the beginning of the next end step.";

#[test]
fn soldevi_digger_moves_only_the_top_card_of_the_graveyard() {
    use engine::types::mana::ManaColor;
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let digger = scenario
        .add_artifact_from_oracle(P0, "Soldevi Digger", SOLDEVI_DIGGER)
        .id();
    scenario.add_basic_land(P0, ManaColor::Red);
    scenario.add_basic_land(P0, ManaColor::Red);
    // Bottom to top: Old Bear, Middle Shock, Newest Ogre.
    let old = scenario
        .add_creature_to_graveyard(P0, "Old Bear", 2, 2)
        .id();
    let middle = scenario
        .add_spell_to_graveyard(P0, "Middle Shock", true)
        .id();
    let newest = scenario
        .add_creature_to_graveyard(P0, "Newest Ogre", 3, 3)
        .id();
    let mut runner = scenario.build();
    runner.activate(digger, 0).resolve();
    let state = runner.state();
    assert_eq!(state.objects[&newest].zone, Zone::Library);
    assert_eq!(
        state.library_of(P0).back(),
        Some(&newest),
        "the top card goes to the bottom of the library"
    );
    assert_eq!(state.objects[&old].zone, Zone::Graveyard);
    assert_eq!(state.objects[&middle].zone, Zone::Graveyard);
}

/// P0 casts Shallow Grave over a graveyard holding, bottom to top, the given
/// cards (`true` = creature). Returns which of them ended on the battlefield.
fn shallow_grave(pile: &[(&str, bool)]) -> Vec<String> {
    use engine::types::mana::ManaColor;
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    scenario.add_basic_land(P0, ManaColor::Black);
    scenario.add_basic_land(P0, ManaColor::Black);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Shallow Grave", true, SHALLOW_GRAVE)
        .id();
    let ids: Vec<ObjectId> = pile
        .iter()
        .map(|(name, creature)| {
            if *creature {
                scenario.add_creature_to_graveyard(P0, name, 2, 2).id()
            } else {
                scenario.add_spell_to_graveyard(P0, name, false).id()
            }
        })
        .collect();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    let state = runner.state();
    ids.iter()
        .filter(|id| state.objects[*id].zone == Zone::Battlefield)
        .map(|id| state.objects[id].name.clone())
        .collect()
}

#[test]
fn shallow_grave_returns_the_topmost_creature_card() {
    // A noncreature card on top is skipped; of the two creatures, the upper one
    // returns.
    assert_eq!(
        shallow_grave(&[
            ("Low Bear", true),
            ("High Ogre", true),
            ("Top Sorcery", false)
        ]),
        vec!["High Ogre".to_string()]
    );
}

#[test]
fn shallow_grave_finds_nothing_without_a_creature_card() {
    assert!(shallow_grave(&[("Spent Sorcery", false), ("Spent Instant", false)]).is_empty());
}

// ---------------------------------------------------------------------------
// Untargeted choice of creatures with different powers (CR 608.2d +
// CR 115.10a + CR 201.2b): Sigardian Zealot
// ---------------------------------------------------------------------------

const SIGARDIAN_ZEALOT: &str = "At the beginning of combat on your turn, choose any number of creatures with different powers. Each of them gets +X/+X and gains vigilance until end of turn, where X is this creature's power.";

struct ZealotResult {
    /// Whether the selection of two creatures with equal power was refused.
    equal_powers_refused: bool,
    /// Whether the AI's candidate answers all had different powers.
    candidates_distinct: bool,
    /// (power, has vigilance) of the two creatures with power 2, then of the
    /// opponent's hexproof creature with power 1.
    bear_a: (i32, bool),
    bear_b: (i32, bool),
    hexproof: (i32, bool),
}

/// P0 controls Sigardian Zealot (3/3) and two 2/2s; P1 controls a hexproof
/// 1/1. At P0's beginning of combat P0 tries both 2/2s, then picks one 2/2
/// and P1's hexproof creature.
fn sigardian_zealot() -> ZealotResult {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    scenario.add_creature_from_oracle(P0, "Sigardian Zealot", 3, 3, SIGARDIAN_ZEALOT);
    let bear_a = scenario.add_creature(P0, "Bear A", 2, 2).id();
    let bear_b = scenario.add_creature(P0, "Bear B", 2, 2).id();
    let hexproof = scenario
        .add_creature(P1, "Veiled Sprite", 1, 1)
        .with_keyword(Keyword::Hexproof)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::BeginCombat);
    let mut equal_powers_refused = false;
    let mut candidates_distinct = false;
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.resolve_top();
            }
            WaitingFor::ChooseObjectsSelection { eligible, .. } => {
                use engine::types::ability::TargetRef;
                assert!(
                    eligible.contains(&TargetRef::Object(hexproof)),
                    "a choice is not a target: hexproof does not stop it"
                );
                let state = runner.state();
                candidates_distinct = engine::ai_support::legal_actions(state).into_iter().all(
                    |action| match action {
                        GameAction::SelectTargets { targets } => {
                            let powers: Vec<i32> = targets
                                .iter()
                                .filter_map(|target| match target {
                                    TargetRef::Object(id) => state.objects[id].power,
                                    TargetRef::Player(_) => None,
                                })
                                .collect();
                            let mut unique = powers.clone();
                            unique.sort_unstable();
                            unique.dedup();
                            unique.len() == powers.len()
                        }
                        _ => true,
                    },
                );
                equal_powers_refused = runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(bear_a), TargetRef::Object(bear_b)],
                    })
                    .is_err();
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(bear_a), TargetRef::Object(hexproof)],
                    })
                    .expect("creatures with different powers");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    let read = |id: ObjectId| {
        let obj = &state.objects[&id];
        (
            obj.power.unwrap_or_default(),
            obj.has_keyword(&Keyword::Vigilance),
        )
    };
    ZealotResult {
        equal_powers_refused,
        candidates_distinct,
        bear_a: read(bear_a),
        bear_b: read(bear_b),
        hexproof: read(hexproof),
    }
}

#[test]
fn sigardian_zealot_pumps_chosen_creatures_with_different_powers() {
    let result = sigardian_zealot();
    assert!(result.equal_powers_refused, "two creatures with power 2");
    assert!(
        result.candidates_distinct,
        "the AI is offered only legal sets"
    );
    // X is Zealot's power, 3.
    assert_eq!(result.bear_a, (5, true));
    assert_eq!(result.hexproof, (4, true));
    // The creature left out is unchanged.
    assert_eq!(result.bear_b, (2, false));
}

const SIGARDAS_VANGUARD: &str = "Flash\nFlying\nWhenever this creature enters or attacks, choose any number of creatures with different powers. Those creatures gain double strike until end of turn.";

#[test]
fn sigardas_vanguard_attack_grants_double_strike_to_the_chosen_set() {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let vanguard = scenario
        .add_creature_from_oracle(P0, "Sigarda's Vanguard", 3, 3, SIGARDAS_VANGUARD)
        .id();
    let twin_a = scenario.add_creature(P0, "Twin A", 3, 3).id();
    let small = scenario.add_creature(P0, "Small Elf", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(vanguard, AttackTarget::Player(P1))])
        .expect("Vanguard attacks");
    let mut prompted = false;
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection { .. } => {
                prompted = true;
                // Vanguard and Twin A both have power 3: not together.
                assert!(runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(vanguard), TargetRef::Object(twin_a)],
                    })
                    .is_err());
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(vanguard), TargetRef::Object(small)],
                    })
                    .expect("powers 3 and 1");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.resolve_top();
            }
            _ => break,
        }
    }
    assert!(prompted, "the attack trigger asks for the creatures");
    let state = runner.state();
    assert!(state.objects[&vanguard].has_keyword(&Keyword::DoubleStrike));
    assert!(state.objects[&small].has_keyword(&Keyword::DoubleStrike));
    assert!(!state.objects[&twin_a].has_keyword(&Keyword::DoubleStrike));
}
