//! MagicFinder "jogada ruim do robô" flag 322d6975 (25/12/2026): Earth Kingdom Protectors
//! sacrificed for indestructible in the opponent's second main phase, answering a trigger
//! that searches for a land (recorded position, robot = seat 1). And flag d1582d0b
//! (09/12/2026): Wirewood Symbiote returned the very Elf it was untapping.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use phase_ai::saved_state::load_saved_game_state;
use phase_ai::score_candidates;
use std::io::Read;

const PROTECTORS: &str = "Vigilance\nSacrifice this creature: Another target Ally you control gains indestructible until end of turn.";

fn sacrifices_the_protectors(state: &GameState, player: PlayerId) -> bool {
    let is_the_activation = |action: &GameAction| {
        matches!(action, GameAction::ActivateAbility { source_id, .. }
            if state.objects[source_id].name == "Earth Kingdom Protectors")
    };
    assert!(
        engine::ai_support::legal_actions(state)
            .iter()
            .any(is_the_activation),
        "the activation is legal"
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(state, player, &config)
        .iter()
        .any(|(action, score)| score.is_finite() && is_the_activation(action))
}

#[test]
fn flag_322d6975_the_protectors_are_kept_without_a_threat() {
    let mut raw = String::new();
    flate2::read::GzDecoder::new(
        &include_bytes!("fixtures/scenarios/mf-flag-322d6975-protectors.json.gz")[..],
    )
    .read_to_string(&mut raw)
    .expect("fixture inflates");
    let state = load_saved_game_state(&raw).expect("position restores");
    assert!(!sacrifices_the_protectors(&state, P1));
}

/// P1 casts `text` at the robot's (P0) 4/4 Ally, and the robot holds priority.
fn answering(name: &str, text: &str) -> GameState {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Earth Kingdom Protectors", 1, 1, PROTECTORS)
        .with_subtypes(vec!["Human", "Ally"]);
    let ally = scenario
        .add_creature(P0, "Avatar", 4, 4)
        .with_subtypes(vec!["Avatar", "Ally"])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, name, true, text)
        .with_mana_cost(ManaCost::Cost {
            shards: Vec::<ManaCostShard>::new(),
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner.act(GameAction::PassPriority).expect("P0 passes");
    let cast = runner.cast(spell);
    if text.contains("target") {
        cast.target_object(ally).commit();
    } else {
        cast.commit();
    }
    runner.act(GameAction::PassPriority).expect("P1 passes");
    runner.state().clone()
}

#[test]
fn a_removal_spell_still_gets_the_answer() {
    assert!(sacrifices_the_protectors(
        &answering("Murder", "Destroy target creature."),
        P0
    ));
}

#[test]
fn a_search_into_hand_is_no_threat() {
    assert!(!sacrifices_the_protectors(
        &answering(
            "Tutor",
            "Search your library for a card, put that card into your hand, then shuffle."
        ),
        P0
    ));
}

const SYMBIOTE: &str =
    "Return an Elf you control to its owner's hand: Untap target creature. Activate only once each turn.";

/// The Elves the robot considers returning after aiming the untap at its tapped Elf, whose
/// text is `text`; the boolean says whether each one is that target.
fn returned_elves(text: &str) -> Vec<bool> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Wirewood Symbiote", 1, 1, SYMBIOTE)
        .with_subtypes(vec!["Insect"]);
    let tapped = scenario
        .add_creature_from_oracle(P0, "Morcant", 4, 4, text)
        .with_subtypes(vec!["Elf"])
        .id();
    scenario
        .add_creature(P0, "Llanowar", 1, 1)
        .with_subtypes(vec!["Elf"]);
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&tapped)
        .expect("the Elf")
        .tapped = true;
    let activation = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|action| matches!(action, GameAction::ActivateAbility { .. }))
        .expect("the untap is legal");
    runner.act(activation).expect("activates");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(tapped)),
            })
            .expect("targets the tapped Elf");
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::PayCost { .. }),
        "{:?}",
        runner.state().waiting_for
    );
    let config = create_config(AiDifficulty::VeryHard, Platform::Native);
    score_candidates(runner.state(), P0, &config)
        .into_iter()
        .filter(|(_, score)| score.is_finite())
        .filter_map(|(action, _)| match action {
            GameAction::SelectCards { cards } => Some(cards == [tapped]),
            _ => None,
        })
        .collect()
}

#[test]
fn flag_d1582d0b_the_untapped_elf_does_not_pay_for_its_own_untap() {
    assert_eq!(returned_elves(""), [false]);
}

#[test]
fn an_elf_with_a_trigger_to_buy_again_may_be_returned() {
    assert!(returned_elves("When this creature enters, draw a card.").contains(&true));
}
