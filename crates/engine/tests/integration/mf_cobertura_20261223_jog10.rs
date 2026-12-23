//! Cobertura, faixa A (jog10): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

// ---------------------------------------------------------------------------
// "+1/+1 if it has flying, +1/+1 if it has first strike, and so on for …"
// (CR 702.1d + CR 608.2h + CR 702.16m + CR 702.124n): Akroma, Vision of Ixidor
// ---------------------------------------------------------------------------

const AKROMA_VISION_OF_IXIDOR: &str = "Flying, first strike, vigilance, trample\nAt the beginning of each combat, until end of turn, each other creature you control gets +1/+1 if it has flying, +1/+1 if it has first strike, and so on for double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, protection, reach, trample, vigilance, and partner.\nPartner";

/// Each other creature P0 controls gets +1/+1 per listed keyword kind it has,
/// counted once per kind and fixed when the trigger resolves; Akroma herself, a
/// creature with no listed keyword and P1's creature are unchanged.
#[test]
fn akroma_vision_of_ixidor_counts_each_listed_keyword_once() {
    use engine::types::keywords::{Keyword, PartnerType, ProtectionTarget};
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let akroma = scenario
        .add_creature_from_oracle(
            P0,
            "Akroma, Vision of Ixidor",
            6,
            6,
            AKROMA_VISION_OF_IXIDOR,
        )
        .with_keyword(Keyword::Flying)
        .with_keyword(Keyword::FirstStrike)
        .with_keyword(Keyword::Vigilance)
        .with_keyword(Keyword::Trample)
        .with_keyword(Keyword::Partner(PartnerType::Generic))
        .id();
    // Flying + first strike: +2/+2.
    let striker = scenario
        .add_creature(P0, "Sky Striker", 1, 1)
        .with_keyword(Keyword::Flying)
        .with_keyword(Keyword::FirstStrike)
        .id();
    // Two protections and two instances of reach count as one kind each: +2/+2.
    let warded = scenario
        .add_creature(P0, "Warded Archer", 2, 2)
        .with_keyword(Keyword::Protection(ProtectionTarget::Color(ManaColor::Red)))
        .with_keyword(Keyword::Protection(ProtectionTarget::Color(
            ManaColor::Black,
        )))
        .with_keyword(Keyword::Reach)
        .with_keyword(Keyword::Reach)
        .id();
    // "Partner with" is a partner ability (CR 702.124n): +1/+1.
    let partner = scenario
        .add_creature(P0, "Partnered Scout", 2, 2)
        .with_keyword(Keyword::Partner(PartnerType::With("Someone".into())))
        .id();
    // No listed keyword (shroud is not on the list): unchanged.
    let plain = scenario
        .add_creature(P0, "Plain Bear", 2, 2)
        .with_keyword(Keyword::Shroud)
        .id();
    let rival = scenario
        .add_creature(P1, "Rival Flyer", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_phase_collecting_events(Phase::BeginCombat);
    runner.advance_until_stack_empty();
    let pt = |runner: &engine::game::scenario::GameRunner, id: ObjectId| {
        let obj = &runner.state().objects[&id];
        (
            obj.power.unwrap_or_default(),
            obj.toughness.unwrap_or_default(),
        )
    };
    assert_eq!(pt(&runner, striker), (3, 3), "flying + first strike");
    assert_eq!(
        pt(&runner, warded),
        (4, 4),
        "protection and reach, once each"
    );
    assert_eq!(
        pt(&runner, partner),
        (3, 3),
        "partner with counts as partner"
    );
    assert_eq!(pt(&runner, plain), (2, 2), "no listed keyword");
    assert_eq!(pt(&runner, rival), (2, 2), "the opponent's creature");
    assert_eq!(pt(&runner, akroma), (6, 6), "Akroma herself is not other");

    // CR 608.2h: the bonus was fixed at resolution — a keyword gained later in
    // the turn doesn't grow it.
    runner
        .state_mut()
        .objects
        .get_mut(&plain)
        .unwrap()
        .base_keywords
        .push(Keyword::Haste);
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(runner.state().objects[&plain].has_keyword(&Keyword::Haste));
    assert_eq!(pt(&runner, plain), (2, 2), "haste gained after resolution");
}
