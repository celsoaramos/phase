//! Cobertura MagicFinder, faixa C (mec24), cartas jogadas pelo motor.
//!
//! - **Axebane Ferox**: "Ward—Collect evidence 4." O custo do ward é coletar
//!   evidência: quem mirou exila do próprio cemitério cartas com valor de
//!   mana total 4 ou mais, ou a mágica é anulada (CR 702.21a, CR 701.59a,
//!   CR 701.59b, CR 118.12).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CollectEvidenceResume, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, WardCost};
use engine::types::mana::parse_mtgjson_mana_cost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const AXEBANE_FEROX: &str = "Deathtouch, haste\nWard\u{2014}Collect evidence 4. (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player exiles cards with total mana value 4 or greater from their graveyard.)";

/// P1's main phase: P0 controls Axebane Ferox, P1 holds a destroy spell and
/// has graveyard cards of mana value `graveyard_values`.
fn ferox_board(graveyard_values: &[&str]) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Forest", "Forest", "Forest"]);
    scenario.with_library_top(P1, &["Swamp", "Swamp", "Swamp"]);
    let ferox = scenario
        .add_creature_from_oracle(P0, "Axebane Ferox", 4, 4, AXEBANE_FEROX)
        .with_subtypes(vec!["Beast"])
        .with_mana_cost(parse_mtgjson_mana_cost("{2}{G}{G}"))
        .id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P1, "Destroy Spell", true, "Destroy target creature.")
        .id();
    let evidence: Vec<ObjectId> = graveyard_values
        .iter()
        .enumerate()
        .map(|(i, cost)| {
            scenario
                .add_spell_to_graveyard(P1, &format!("Old Spell {i}"), true)
                .with_mana_cost(parse_mtgjson_mana_cost(cost))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    (runner, ferox, destroy, evidence)
}

/// CR 702.21a + CR 701.59a + CR 118.12: the targeting opponent pays the ward
/// by exiling graveyard cards worth 4 mana value; the destroy spell then
/// resolves.
#[test]
fn axebane_ferox_ward_is_paid_by_collecting_evidence() {
    let (mut runner, ferox, destroy, evidence) = ferox_board(&["{1}{B}", "{2}", "{R}"]);
    assert!(runner.state().objects[&ferox]
        .keywords
        .contains(&Keyword::Ward(WardCost::CollectEvidence(4))));
    runner.cast(destroy).target_objects(&[ferox]).commit();
    runner.advance_until_stack_empty();

    let WaitingFor::UnlessPayment { player, .. } = &runner.state().waiting_for else {
        panic!(
            "ward asks the targeting opponent: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(*player, P1);
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("the opponent chooses to collect evidence");
    let WaitingFor::CollectEvidenceChoice {
        player,
        minimum_mana_value,
        cards,
        resume,
    } = runner.state().waiting_for.clone()
    else {
        panic!("the evidence is chosen: {:?}", runner.state().waiting_for);
    };
    assert_eq!((player, minimum_mana_value), (P1, 4));
    assert!(matches!(
        *resume,
        CollectEvidenceResume::UnlessPayment { .. }
    ));
    assert_eq!(cards.len(), 3, "only P1's own graveyard is evidence");
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![evidence[2]],
            })
            .is_err(),
        "a mana value of 1 is not enough evidence"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![evidence[0], evidence[1]],
        })
        .expect("mana value 2 + 2 pays collect evidence 4");
    runner.advance_until_stack_empty();

    assert_eq!(runner.state().objects[&evidence[0]].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&evidence[1]].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&evidence[2]].zone, Zone::Graveyard);
    assert_eq!(
        runner.state().objects[&ferox].zone,
        Zone::Graveyard,
        "the ward was paid, so the destroy spell resolves"
    );
}

/// Control (CR 701.59b): with only mana value 3 in the graveyard the opponent
/// can't collect evidence 4, so the ward counters the destroy spell.
#[test]
fn axebane_ferox_ward_counters_without_enough_evidence() {
    let (mut runner, ferox, destroy, evidence) = ferox_board(&["{1}{B}", "{R}"]);
    runner.cast(destroy).target_objects(&[ferox]).commit();
    runner.advance_until_stack_empty();
    if matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { .. }) {
        runner
            .act(GameAction::PayUnlessCost { pay: true })
            .expect("choosing to pay an unpayable ward falls through");
        runner.advance_until_stack_empty();
    }
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::CollectEvidenceChoice { .. }
        ),
        "no evidence prompt when the graveyard can't reach 4"
    );
    assert_eq!(runner.state().objects[&ferox].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&destroy].zone, Zone::Graveyard);
    for card in evidence {
        assert_eq!(runner.state().objects[&card].zone, Zone::Graveyard);
    }
}
