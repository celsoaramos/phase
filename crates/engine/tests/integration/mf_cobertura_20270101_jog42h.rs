//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: uma permanente
//! escolhida vira um Veículo com P/R base iguais ao seu valor de mana e ganha
//! tripular 2 e um gatilho precedido de flavor word, jogado pelo motor com o
//! texto Oracle verbatim.

use std::collections::BTreeSet;

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const CAPTAIN_REX_NEBULA: &str = "At the beginning of combat on your turn, choose target nonland permanent you control. Until end of turn, it becomes a Vehicle artifact with base power and toughness each equal to its mana value, and it gains crew 2 and \"Crash Land — Whenever this Vehicle deals damage, roll a six-sided die. If the result is equal to this Vehicle's mana value, sacrifice this Vehicle, then it deals that much damage to any target.\"";

const PINGER: &str = "{T}: This artifact deals 1 damage to any target.";

struct Table {
    runner: GameRunner,
    relic: ObjectId,
    other: ObjectId,
}

/// Three players. P0 controls Captain Rex Nebula, a mana-value-2 artifact that
/// pings, and a mana-value-5 artifact.
fn table(seed: u64) -> Table {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Captain Rex Nebula", 3, 3, CAPTAIN_REX_NEBULA);
    let relic = sc
        .add_artifact_from_oracle(P0, "Pinging Relic", PINGER)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let other = sc
        .add_artifact_from_oracle(P0, "Heavy Relic", "")
        .with_mana_cost(ManaCost::generic(5))
        .id();
    Table {
        runner: sc.build(),
        relic,
        other,
    }
}

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Moves to beginning of combat and targets `chosen` with the trigger, then
/// resolves it.
fn animate(t: &mut Table, chosen: ObjectId) {
    t.runner.advance_to_phase(Phase::BeginCombat);
    for _ in 0..20 {
        match t.runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => act(
                &mut t.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(chosen)),
                },
            ),
            WaitingFor::Priority { .. } if !t.runner.state().stack.is_empty() => {
                act(&mut t.runner, GameAction::PassPriority)
            }
            _ => break,
        }
    }
    assert_eq!(t.runner.state().phase, Phase::BeginCombat);
}

fn life(t: &Table, player: PlayerId) -> i32 {
    t.runner.state().players[player.0 as usize].life
}

/// CR 205.1a + CR 613.4b + CR 702.122a + CR 611.2a: the chosen artifact
/// becomes a Vehicle artifact whose base power and toughness are its mana
/// value, with crew 2 and the quoted triggered ability; the other artifact
/// is untouched.
#[test]
fn captain_rex_makes_a_vehicle_with_base_pt_equal_to_its_mana_value() {
    let mut t = table(3);
    let relic = t.relic;
    animate(&mut t, relic);
    let relic = &t.runner.state().objects[&t.relic];
    assert_eq!(relic.power, Some(2), "{relic:?}");
    assert_eq!(relic.toughness, Some(2));
    assert_eq!(relic.card_types.core_types, vec![CoreType::Artifact]);
    assert_eq!(relic.card_types.subtypes, vec!["Vehicle".to_string()]);
    assert!(relic
        .keywords
        .iter()
        .any(|k| matches!(k, Keyword::Crew { power, .. } if *power == 2)));
    assert!(
        !relic.trigger_definitions.is_empty(),
        "Crash Land is granted"
    );
    let other = &t.runner.state().objects[&t.other];
    assert_eq!(other.power, None);
    assert!(other.card_types.subtypes.is_empty());
}

/// CR 706.2 + CR 701.21a + CR 603.2: whenever the Vehicle deals damage it
/// rolls a d6. Only when the result equals its mana value (2) is it
/// sacrificed, then it deals that much damage (2) to the chosen target.
#[test]
fn captain_rex_crash_land_sacrifices_only_on_a_matching_roll() {
    let mut outcomes = BTreeSet::new();
    for seed in 0..40 {
        let mut t = table(seed);
        let relic = t.relic;
        animate(&mut t, relic);
        act(
            &mut t.runner,
            GameAction::ActivateAbility {
                source_id: t.relic,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            },
        );
        let mut rolled = None;
        for _ in 0..30 {
            match t.runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } => act(
                    &mut t.runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P1)),
                    },
                ),
                WaitingFor::TriggerTargetSelection { .. } => act(
                    &mut t.runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P2)),
                    },
                ),
                WaitingFor::Priority { .. } if !t.runner.state().stack.is_empty() => {
                    let outcome = t
                        .runner
                        .act(GameAction::PassPriority)
                        .expect("priority passes");
                    for event in &outcome.events {
                        if let engine::types::events::GameEvent::DieRolled { result, .. } = event {
                            rolled = *result;
                        }
                    }
                }
                _ => break,
            }
        }
        let rolled = rolled.expect("Crash Land rolled a die");
        assert_eq!(life(&t, P1), 19, "the ping hits P1 (seed {seed})");
        let relic_zone = t.runner.state().objects[&t.relic].zone;
        if rolled == 2u8 {
            assert_eq!(relic_zone, Zone::Graveyard, "seed {seed}");
            assert_eq!(life(&t, P2), 18, "that much damage (seed {seed})");
        } else {
            assert_eq!(relic_zone, Zone::Battlefield, "seed {seed}");
            assert_eq!(life(&t, P2), 20, "seed {seed}");
        }
        assert_eq!(life(&t, P0), 20);
        outcomes.insert(rolled == 2u8);
    }
    assert_eq!(outcomes.len(), 2, "both a match and a miss were rolled");
}
