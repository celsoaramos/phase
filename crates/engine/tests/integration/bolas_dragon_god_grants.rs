//! Nicol Bolas, Dragon-God — "Nicol Bolas has all loyalty abilities of all
//! other planeswalkers on the battlefield." (CR 613.1f Layer-6 ability grant;
//! CR 606.2 loyalty category; CR 606.3 timing + frequency; CR 606.4 payment;
//! CR 607.5 acquired-pair linkage; CR 611.3a live tracking.)
//!
//! MagicFinder (relato 6940a18c, 12/12/2026): the grant used to refuse at
//! parse emission (the donated linked pairs of the 2024-01-12 ruling do not
//! fit the source-level exile ledger), so Bolas had none of the other
//! planeswalkers' abilities. The grant is emitted now; the linked-pair
//! attribution stays a known imperfection. This file proves the grant
//! end-to-end against the REAL parse → layer → activation pipeline:
//!   #1 — the verbatim card parses with one static and no gap;
//!   #2 — Bolas holds the donor's +1 (either controller) and activates it;
//!   #3 — the donated ability leaves with the donor (CR 611.3a).

use engine::game::layers::evaluate_layers;
use engine::game::scenario::GameScenario;
use engine::game::zone_pipeline::{move_object_for_test, ZoneMoveRequest};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{
    is_loyalty_ability_cost, AbilityCost, AbilityDefinition, AbilityKind, ActivationRestriction,
    Effect,
};
use engine::types::actions::GameAction;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

/// Verbatim Oracle text of Nicol Bolas, Dragon-God (`\u{2212}` is the U+2212
/// MINUS SIGN of the printed [-3]/[-8] costs).
const BOLAS_ORACLE: &str = "Nicol Bolas has all loyalty abilities of all other planeswalkers on the battlefield.\n[+1]: You draw a card. Each opponent exiles a card from their hand or a permanent they control.\n[\u{2212}3]: Destroy target creature or planeswalker.\n[\u{2212}8]: Each opponent who doesn't control a legendary creature or planeswalker loses the game.";

const DONOR_ORACLE: &str = "+1: You gain 1 life.";

fn loyalty_plus_one_index(abilities: &[AbilityDefinition]) -> Option<usize> {
    abilities
        .iter()
        .position(|a| a.cost == Some(AbilityCost::Loyalty { amount: 1 }))
}

// ─── Condition #1: grant line parsed, printed abilities intact ───────────────

#[test]
fn full_card_parses_with_no_unimplemented() {
    let parsed = parse_oracle_text(
        BOLAS_ORACLE,
        "Nicol Bolas, Dragon-God",
        &[],
        &["Legendary".to_string(), "Planeswalker".to_string()],
        &["Bolas".to_string()],
    );
    assert_eq!(
        parsed.statics.len(),
        1,
        "the grant line must parse to one static; got {:?}",
        parsed.statics
    );
    assert!(
        parsed
            .abilities
            .iter()
            .all(|ability| !matches!(*ability.effect, Effect::Unimplemented { .. })),
        "no gap expected; got {:?}",
        parsed.abilities
    );
    let loyalty: Vec<&AbilityDefinition> = parsed
        .abilities
        .iter()
        .filter(|a| matches!(a.kind, AbilityKind::Activated))
        .collect();
    assert_eq!(loyalty.len(), 3, "{:?}", parsed.abilities);
    for def in loyalty {
        assert!(def.cost.as_ref().is_some_and(is_loyalty_ability_cost));
        assert!(def
            .activation_restrictions
            .contains(&ActivationRestriction::AsSorcery));
    }
}

// ─── Conditions #2 + #3: donated ability present, activates, leaves ─────────

fn bolas_with_donor(
    donor_controller: PlayerId,
) -> (
    engine::game::scenario::GameRunner,
    engine::types::identifiers::ObjectId,
    engine::types::identifiers::ObjectId,
) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bolas = scenario
        .add_planeswalker_from_oracle(P0, "Nicol Bolas, Dragon-God", "Bolas", 4, BOLAS_ORACLE)
        .id();
    let donor = scenario
        .add_planeswalker_from_oracle(donor_controller, "Donor Walker", "Test", 3, DONOR_ORACLE)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    (runner, bolas, donor)
}

fn activated_count(
    runner: &engine::game::scenario::GameRunner,
    id: engine::types::identifiers::ObjectId,
) -> usize {
    runner.state().objects[&id]
        .abilities
        .iter()
        .filter(|ability| matches!(ability.kind, AbilityKind::Activated))
        .count()
}

/// CR 613.1f + CR 606.2: Bolas has the donor's +1 (from either controller,
/// "all other planeswalkers on the battlefield") and activates it as his own
/// loyalty ability (CR 606.4: the loyalty is paid on Bolas).
#[test]
fn bolas_activates_donated_loyalty_ability_through_public_api() {
    for donor_controller in [P0, P1] {
        let (runner, bolas, _) = bolas_with_donor(donor_controller);
        assert_eq!(
            activated_count(&runner, bolas),
            4,
            "Bolas holds his 3 printed abilities plus the donor's +1; got {:?}",
            runner.state().objects[&bolas].abilities
        );
    }

    let (mut runner, bolas, donor) = bolas_with_donor(P0);
    let life_before = runner.state().players[0].life;
    let printed =
        loyalty_plus_one_index(&runner.state().objects[&bolas].abilities).expect("printed +1");
    let donated = runner.state().objects[&bolas]
        .abilities
        .iter()
        .enumerate()
        .position(|(i, a)| i != printed && a.cost == Some(AbilityCost::Loyalty { amount: 1 }))
        .expect("the donated +1 is on Bolas");
    runner
        .act(GameAction::ActivateAbility {
            source_id: bolas,
            ability_index: donated,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("donated +1 activates");
    assert_eq!(
        runner.state().objects[&bolas].loyalty,
        Some(5),
        "paid on Bolas"
    );
    assert_eq!(
        runner.state().objects[&donor].loyalty,
        Some(3),
        "the donor is untouched"
    );
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().players[0].life,
        life_before + 1,
        "the donated +1 resolves: you gain 1 life"
    );
}

/// CR 611.3a: the donated ability leaves when the donor leaves.
#[test]
fn donated_ability_leaves_with_the_donor() {
    let (mut runner, bolas, donor) = bolas_with_donor(P0);
    let mut events = Vec::new();
    assert!(!move_object_for_test(
        runner.state_mut(),
        ZoneMoveRequest::effect(donor, Zone::Graveyard, donor),
        &mut events,
    ));
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    assert_eq!(
        activated_count(&runner, bolas),
        3,
        "only the printed abilities remain; got {:?}",
        runner.state().objects[&bolas].abilities
    );
}
