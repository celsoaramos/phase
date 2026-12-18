//! Cartas da fila de cobertura do motor (rodada de 11/12/2026, 18h).
//!
//! - **Patriarch's Bidding**: "Each player chooses a creature type. Each player
//!   returns all creature cards of a type chosen this way from their graveyard
//!   to the battlefield." O "of a type chosen this way" era recusado (o filtro
//!   não tinha como ler as respostas de TODOS os jogadores). Agora vira
//!   `FilterProp::IsAnyChosenCreatureType`, que lê cada tipo gravado na mágica.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const PATRIARCHS_BIDDING: &str = "Each player chooses a creature type. Each player returns all creature cards of a type chosen this way from their graveyard to the battlefield.";

fn choose(
    runner: &mut engine::game::scenario::GameRunner,
    who: engine::types::player::PlayerId,
    value: &str,
) {
    match &runner.state().waiting_for {
        WaitingFor::NamedChoice { player, .. } => assert_eq!(*player, who),
        other => panic!("expected a creature-type choice for {who:?}, got {other:?}"),
    }
    runner
        .act(GameAction::ChooseOption {
            choice: value.to_string(),
        })
        .expect("choose a creature type");
}

/// CR 608.2c + CR 205.3m: every player's chosen type counts for every
/// player's graveyard; a creature of no chosen type stays.
#[test]
fn patriarchs_bidding_returns_every_type_any_player_chose() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bidding = scenario
        .add_spell_to_hand_from_oracle(P0, "Patriarch's Bidding", false, PATRIARCHS_BIDDING)
        .id();
    let my_goblin = scenario
        .add_creature_to_graveyard(P0, "My Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let my_elf = scenario
        .add_creature_to_graveyard(P0, "My Elf", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let my_zombie = scenario
        .add_creature_to_graveyard(P0, "My Zombie", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let their_goblin = scenario
        .add_creature_to_graveyard(P1, "Their Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let their_elf = scenario
        .add_creature_to_graveyard(P1, "Their Elf", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let their_zombie = scenario
        .add_creature_to_graveyard(P1, "Their Zombie", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();

    let mut runner = scenario.build();
    runner.state_mut().all_creature_types = ["Goblin", "Elf", "Zombie"]
        .iter()
        .map(|t| t.to_string())
        .collect();
    runner.cast(bidding).resolve();
    choose(&mut runner, P0, "Goblin");
    choose(&mut runner, P1, "Elf");
    runner.advance_until_stack_empty();

    let state = runner.state();
    for (id, owner) in [
        (my_goblin, P0),
        (my_elf, P0),
        (their_goblin, P1),
        (their_elf, P1),
    ] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Battlefield,
            "{} is of a type chosen this way and returns",
            state.objects[&id].name
        );
        assert_eq!(
            state.objects[&id].controller, owner,
            "returns under its owner's control"
        );
    }
    assert_eq!(
        state.objects[&my_zombie].zone,
        Zone::Graveyard,
        "control: nobody chose Zombie"
    );
    assert_eq!(state.objects[&their_zombie].zone, Zone::Graveyard);
}

/// The line no longer carries a coverage gap.
#[test]
fn patriarchs_bidding_has_no_gap() {
    let parsed = engine::parser::parse_oracle_text(
        PATRIARCHS_BIDDING,
        "Patriarch's Bidding",
        &[],
        &["Sorcery".to_string()],
        &[],
    );
    let text = format!("{:?}", parsed.abilities);
    assert!(!text.contains("Unimplemented"), "{text}");
    assert!(text.contains("IsAnyChosenCreatureType"), "{text}");
}

/// Harsh Mercy: the negated "aren't of a type chosen this way" is read as
/// `Not(IsAnyChosenCreatureType)` since 18/12/2026 (engine tests in
/// `mf_cobertura_20261218_15`); the line carries no gap.
#[test]
fn negated_chosen_this_way_reads_the_negation() {
    let parsed = engine::parser::parse_oracle_text(
        "Each player chooses a creature type. Destroy all creatures that aren't of a type chosen this way. They can't be regenerated.",
        "Harsh Mercy",
        &[],
        &["Sorcery".to_string()],
        &[],
    );
    let text = format!("{:?}", parsed.abilities);
    assert!(!text.contains("Unimplemented"), "{text}");
    assert!(text.contains("IsAnyChosenCreatureType"), "{text}");
}
