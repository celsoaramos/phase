//! MagicFinder 27/12/2026 (issue #650, position of flag 3d54d9de): every table snapshot
//! taken while an Equip chose its host cloned the game once per creature, for the player
//! choosing and again, only to learn that a choice exists, for everybody else.

use engine::ai_support::{legal_actions, stuck_decision_diagnostic};
use engine::game::perf_counters;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;

const TOKENS: usize = 40;

/// P0 is choosing the host of an Equip among `TOKENS` identical creatures and one other.
fn choosing_a_host() -> (GameState, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::White);
    let mut hosts: Vec<ObjectId> = (0..TOKENS)
        .map(|_| scenario.add_creature(P0, "Goblin", 1, 1).id())
        .collect();
    hosts.push(scenario.add_creature(P0, "Hill Giant", 3, 3).id());
    scenario.add_creature(P1, "Grizzly Bears", 2, 2);
    let equipment = scenario
        .add_creature_from_oracle(
            P0,
            "Bonesplitter",
            0,
            0,
            "Equipped creature gets +2/+0.\nEquip {1}",
        )
        .id();
    let mut runner = scenario.build();
    {
        let object = runner.state_mut().objects.get_mut(&equipment).unwrap();
        object.card_types.core_types = vec![CoreType::Artifact];
        object.card_types.subtypes = vec!["Equipment".to_string()];
        object.base_card_types = object.card_types.clone();
        object.power = None;
        object.toughness = None;
        object.base_power = None;
        object.base_toughness = None;
        object.mana_cost = ManaCost::generic(1);
    }
    let equip = legal_actions(runner.state())
        .into_iter()
        .find(|action| {
            matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == equipment)
        })
        .expect("Equip is legal");
    runner.act(equip).expect("Equip is activated");
    let mut state = runner.state().clone();
    engine::game::layers::flush_layers(&mut state);
    assert!(matches!(
        state.waiting_for,
        WaitingFor::TargetSelection { player, .. } if player == P0
    ));
    (state, hosts)
}

#[test]
fn identical_hosts_share_one_legality_simulation() {
    let (state, hosts) = choosing_a_host();
    perf_counters::reset();
    let actions = legal_actions(&state);
    let clones = perf_counters::snapshot().state_clone_for_legality;
    for host in &hosts {
        assert!(
            actions.contains(&GameAction::ChooseTarget {
                target: Some(TargetRef::Object(*host)),
            }),
            "every creature stays a legal host"
        );
    }
    assert!(
        (1..=6).contains(&clones),
        "two kinds of host, not {} hosts: {clones} clones",
        hosts.len()
    );
}

#[test]
fn stuck_diagnostic_stops_at_the_first_legal_host() {
    let (state, _) = choosing_a_host();
    perf_counters::reset();
    assert!(stuck_decision_diagnostic(&state).is_none());
    let clones = perf_counters::snapshot().state_clone_for_legality;
    assert!(clones <= 2, "one legal host is enough: {clones} clones");
}
