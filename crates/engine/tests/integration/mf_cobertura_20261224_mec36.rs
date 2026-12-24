//! Cobertura da faixa C (mec36): jogar do cemitério com condição ou custo
//! próprio.
//!
//! - Brokkos, Apex of Forever: "You may cast this card from your graveyard
//!   using its mutate ability." é uma permissão de cemitério que só admite a
//!   conjuração por mutação (CR 118.9b + CR 702.140a). Com uma criatura
//!   não-Humana sua em jogo, Brokkos sai do cemitério pelo custo de mutação e
//!   se funde a ela (CR 702.140c); sem essa criatura, não há conjuração, nem
//!   pelo custo impresso.
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner`), com casos de controle.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const BROKKOS: &str = "Mutate {2}{U/B}{G}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nTrample\nYou may cast this card from your graveyard using its mutate ability.";

const LIBRARY: [&str; 4] = ["Forest A", "Forest B", "Forest C", "Forest D"];

fn add_mana(runner: &mut GameRunner, mana: ManaType, count: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..count {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

/// Brokkos no cemitério de P0, com {2}{B}{G}{G} na reserva (paga a mutação,
/// não o custo impresso {2}{B}{G}{U}). `host` põe em jogo uma criatura
/// não-Humana de P0 para receber a mutação.
fn brokkos_setup(host: bool) -> (GameRunner, ObjectId, Option<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, engine::game::scenario::P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    let host_id = host.then(|| {
        scenario
            .add_creature(P0, "Grizzly Bears", 2, 2)
            .with_subtypes(vec!["Bear"])
            .id()
    });
    let mut builder = scenario.add_creature_to_graveyard(P0, "Brokkos, Apex of Forever", 6, 6);
    builder.with_mana_cost(ManaCost::Cost {
        shards: vec![
            ManaCostShard::Black,
            ManaCostShard::Green,
            ManaCostShard::Blue,
        ],
        generic: 2,
    });
    builder.with_subtypes(vec!["Nightmare", "Beast", "Elemental"]);
    builder.from_oracle_text_with_keywords(&["Mutate", "Trample"], BROKKOS);
    let brokkos = builder.id();
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Black, 1);
    add_mana(&mut runner, ManaType::Green, 2);
    add_mana(&mut runner, ManaType::Colorless, 2);
    (runner, brokkos, host_id)
}

fn offered_cast(runner: &GameRunner, id: ObjectId) -> Option<GameAction> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(
            |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id),
        )
}

fn cast_from_graveyard(runner: &mut GameRunner, id: ObjectId) -> Result<WaitingFor, String> {
    let card_id = runner.state().objects[&id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|r| r.waiting_for)
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn brokkos_graveyard_permission_parses_as_a_mutate_only_permission() {
    let parsed = engine::parser::parse_oracle_text(
        BROKKOS,
        "Brokkos, Apex of Forever",
        &["Mutate".to_string(), "Trample".to_string()],
        &["Legendary".to_string(), "Creature".to_string()],
        &[
            "Nightmare".to_string(),
            "Beast".to_string(),
            "Elemental".to_string(),
        ],
    );
    let permission = parsed
        .statics
        .iter()
        .find(|s| format!("{:?}", s.mode).contains("GraveyardCastPermission"))
        .expect("the graveyard permission must parse");
    assert!(
        format!("{:?}", permission.mode).contains("required_cast_keyword: Some(Mutate)"),
        "the permission admits only the mutate cast: {:?}",
        permission.mode
    );
    assert!(
        !format!("{:?}", parsed.abilities).contains("Unimplemented"),
        "nothing is left unparsed: {:?}",
        parsed.abilities
    );
}

/// CR 702.140a + CR 118.9b: com uma criatura não-Humana sua em jogo, Brokkos
/// é conjurado do cemitério pelo custo de mutação e se funde a ela.
#[test]
fn brokkos_is_cast_from_the_graveyard_for_its_mutate_cost() {
    let (mut runner, brokkos, host) = brokkos_setup(true);
    let host = host.unwrap();
    assert!(
        offered_cast(&runner, brokkos).is_some(),
        "the mutate cast from the graveyard is offered"
    );
    let mut waiting = cast_from_graveyard(&mut runner, brokkos).expect("the cast is accepted");
    for _ in 0..12 {
        waiting = match waiting {
            WaitingFor::AlternativeCastChoice { .. } => {
                runner
                    .act(GameAction::ChooseAlternativeCast {
                        choice: AlternativeCastDecision::Alternative,
                    })
                    .expect("mutate is chosen")
                    .waiting_for
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(host)),
                    })
                    .expect("the host is the mutate target")
                    .waiting_for
            }
            WaitingFor::MutateMergeChoice { .. } => {
                runner
                    .act(GameAction::ChooseMutateMergeSide {
                        side: engine::game::merge::MergeSide::Top,
                    })
                    .expect("Brokkos goes on top")
                    .waiting_for
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                break;
            }
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority passes")
                    .waiting_for
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
    }
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        0,
        "the mutate cost {{2}}{{B}}{{G}}{{G}} was paid"
    );
    let merged = &runner.state().objects[&host].merged_components;
    assert!(
        merged.contains(&brokkos),
        "Brokkos mutated onto the host: {merged:?}"
    );
    assert_eq!(runner.state().objects[&host].power, Some(6));
    assert_ne!(runner.state().objects[&brokkos].zone, Zone::Graveyard);
}

/// Controle: sem criatura não-Humana para receber a mutação, a permissão não
/// admite nenhuma conjuração, nem pelo custo impresso.
#[test]
fn brokkos_without_a_mutate_host_stays_in_the_graveyard() {
    let (mut runner, brokkos, _) = brokkos_setup(false);
    add_mana(&mut runner, ManaType::Blue, 1);
    assert!(offered_cast(&runner, brokkos).is_none());
    assert!(cast_from_graveyard(&mut runner, brokkos).is_err());
    assert_eq!(runner.state().objects[&brokkos].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].mana_pool.total(), 6);
}
