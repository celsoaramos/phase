//! Relatos da mesa de 11/12/2026 (MagicFinder).
//!
//! Grist, the Plague Swarm (relato 334cc66b): "−6: For each creature card in
//! your graveyard, create a token that's a copy of it, except it's a 1/1 black
//! and green Insect." The for-each clause was read as a COUNT (`ZoneCardCount`)
//! and the copy body as `ParentTarget`, so the ability copied Grist itself N
//! times (the copies then died to the legend rule). CR 707.2 + CR 111.10: each
//! creature card in the controller's graveyard is the copy source of one token.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::{Effect, TargetFilter};
use engine::types::card_type::CoreType;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const GRIST_THE_PLAGUE_SWARM: &str = "[+1]: Create a 1/1 black and green Insect creature token, then mill two cards. Put a deathtouch counter on the token if a black card was milled this way.\n[−2]: Destroy target artifact or enchantment.\n[−6]: For each creature card in your graveyard, create a token that's a copy of it, except it's a 1/1 black and green Insect.";

#[test]
fn grist_minus_six_copies_each_creature_card_in_your_graveyard() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let grist = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Grist, the Plague Swarm",
            "Grist",
            9,
            GRIST_THE_PLAGUE_SWARM,
        )
        .id();
    scenario.add_creature_to_graveyard(P0, "Haywire Mite", 1, 1);
    scenario.add_creature_to_graveyard(P0, "Honest Rutstein", 3, 2);
    // Not a creature card: no token.
    scenario.add_spell_to_graveyard(P0, "Lightning Bolt", true);
    // A creature card in the OPPONENT's graveyard: not "your graveyard".
    scenario.add_creature_to_graveyard(P1, "Juniper Order Ranger", 5, 5);
    let mut runner = scenario.build();

    let minus_six = runner.state().objects[&grist]
        .abilities
        .iter()
        .position(|ability| {
            ability
                .description
                .as_deref()
                .is_some_and(|d| d.contains("−6"))
        })
        .expect("Grist has a −6 ability");
    let ability = &runner.state().objects[&grist].abilities[minus_six];
    assert!(
        matches!(
            &*ability.effect,
            Effect::CopyTokenOf {
                target: TargetFilter::None,
                source_filter: Some(_),
                ..
            }
        ) && ability.repeat_for.is_none(),
        "the −6 copies each matching graveyard card, not its own parent target: {ability:?}"
    );

    runner.activate(grist, minus_six).resolve();

    let state = runner.state();
    let mut token_names: Vec<String> = state
        .objects
        .values()
        .filter(|obj| obj.is_token && obj.zone == Zone::Battlefield && obj.controller == P0)
        .map(|obj| obj.name.clone())
        .collect();
    token_names.sort();
    assert_eq!(
        token_names,
        vec!["Haywire Mite".to_string(), "Honest Rutstein".to_string()],
        "one token per creature card in Grist's controller's graveyard (no copies of Grist)"
    );
    for obj in state
        .objects
        .values()
        .filter(|obj| obj.is_token && obj.zone == Zone::Battlefield)
    {
        assert_eq!(obj.power, Some(1), "{} is 1/1", obj.name);
        assert_eq!(obj.toughness, Some(1), "{} is 1/1", obj.name);
        assert!(obj.card_types.core_types.contains(&CoreType::Creature));
        assert!(obj.card_types.subtypes.iter().any(|s| s == "Insect"));
        assert!(obj.color.contains(&ManaColor::Black) && obj.color.contains(&ManaColor::Green));
    }
    assert_eq!(
        state.objects[&grist].zone,
        Zone::Battlefield,
        "Grist stays (no legend-rule clash with copies of itself)"
    );
}
