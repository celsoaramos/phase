//! Faixa C cobertura (mec41): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

/// Coverage gaps of the face assembled from the Oracle text.
fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

// --- CR 601.2c + CR 115.1a + CR 115.1c targeting restrictions ---

/// The protected creature, on P1's side of the table.
struct Protected {
    name: &'static str,
    oracle: &'static str,
    power: i32,
    toughness: i32,
}

#[derive(Clone, Copy)]
enum Kind {
    Spell,
    Ability,
}

/// Can `caster`'s "Destroy target creature." — a spell, or a `{T}` ability of
/// an artifact — of `color` (colorless when `None`) target the protected
/// creature? Two plain creatures of P1 keep the target prompt open.
fn targetable(
    protected: &Protected,
    caster: PlayerId,
    kind: Kind,
    color: Option<ManaColor>,
) -> bool {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let guarded = sc
        .add_creature_from_oracle(
            P1,
            protected.name,
            protected.power,
            protected.toughness,
            protected.oracle,
        )
        .id();
    sc.add_creature(P1, "Bear A", 2, 2);
    sc.add_creature(P1, "Bear B", 2, 2);
    let colors: Vec<ManaColor> = color.into_iter().collect();
    // The caster holds priority in its own main phase.
    let give_priority = |runner: &mut engine::game::scenario::GameRunner| {
        if caster != P0 {
            runner.state_mut().active_player = caster;
            runner.state_mut().priority_player = caster;
            runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
        }
    };
    let mut runner = match kind {
        Kind::Ability => {
            let rod = sc
                .add_artifact_from_oracle(caster, "Rod", "{T}: Destroy target creature.")
                .with_color(colors)
                .id();
            let mut runner = sc.build();
            give_priority(&mut runner);
            runner
                .act(GameAction::ActivateAbility {
                    source_id: rod,
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("the ability is activated");
            runner
        }
        Kind::Spell => {
            let spell = sc
                .add_spell_to_hand_from_oracle(caster, "Doom", true, "Destroy target creature.")
                .with_mana_cost(ManaCost::generic(0))
                .with_color(colors)
                .id();
            let mut runner = sc.build();
            give_priority(&mut runner);
            let card_id = runner.state().objects[&spell].card_id;
            runner
                .act(GameAction::CastSpell {
                    object_id: spell,
                    card_id,
                    targets: vec![],
                    payment_mode: CastPaymentMode::Auto,
                })
                .expect("the cast is announced");
            runner
        }
    };
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "a target is asked for, got {:?}",
            runner.state().waiting_for
        );
    };
    let _ = &mut runner;
    let legal = &target_slots[0].legal_targets;
    assert!(
        legal.len() >= 2,
        "the plain creatures stay targetable: {legal:?}"
    );
    legal.contains(&TargetRef::Object(guarded))
}

const SHANNA: Protected = Protected {
    name: "Shanna, Sisay's Legacy",
    oracle: "Shanna can't be the target of abilities your opponents control.\nShanna gets +1/+1 for each creature you control.",
    power: 0,
    toughness: 0,
};

/// CR 601.2c + CR 115.1c: an opponent's ability can't target Shanna; an
/// opponent's spell can.
#[test]
fn shanna_cant_be_targeted_by_opponents_abilities() {
    assert!(!targetable(&SHANNA, P0, Kind::Ability, None));
    assert!(targetable(&SHANNA, P0, Kind::Spell, Some(ManaColor::Black)));
}

/// Control: her controller's own ability can target her.
#[test]
fn shanna_can_be_targeted_by_her_controllers_abilities() {
    assert!(targetable(&SHANNA, P1, Kind::Ability, None));
}

#[test]
fn shanna_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            SHANNA.name,
            &[],
            &["Legendary", "Creature"],
            &["Human", "Warrior"],
            SHANNA.oracle
        ),
        Vec::<String>::new()
    );
}

const THRUN: Protected = Protected {
    name: "Thrun, Breaker of Silence",
    oracle: "This spell can't be countered.\nTrample\nThrun can't be the target of nongreen spells your opponents control or abilities from nongreen sources your opponents control.\nDuring your turn, Thrun has indestructible.",
    power: 5,
    toughness: 5,
};

/// CR 601.2c + CR 105.2: an opponent's nongreen spell or ability from a
/// nongreen source can't target Thrun; a green one can.
#[test]
fn thrun_cant_be_targeted_by_opponents_nongreen_sources() {
    assert!(!targetable(&THRUN, P0, Kind::Spell, Some(ManaColor::Black)));
    assert!(!targetable(&THRUN, P0, Kind::Ability, None));
    assert!(targetable(&THRUN, P0, Kind::Spell, Some(ManaColor::Green)));
    assert!(targetable(
        &THRUN,
        P0,
        Kind::Ability,
        Some(ManaColor::Green)
    ));
}

/// Control: his controller's own nongreen spell can target him.
#[test]
fn thrun_can_be_targeted_by_his_controllers_nongreen_spell() {
    assert!(targetable(&THRUN, P1, Kind::Spell, Some(ManaColor::Black)));
}

#[test]
fn thrun_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            THRUN.name,
            &["Trample"],
            &["Legendary", "Creature"],
            &["Troll", "Shaman"],
            THRUN.oracle
        ),
        Vec::<String>::new()
    );
}
const GAEAS_REVENGE: Protected = Protected {
    name: "Gaea's Revenge",
    oracle: "This spell can't be countered.\nHaste\nThis creature can't be the target of nongreen spells or abilities from nongreen sources.",
    power: 8,
    toughness: 5,
};

/// CR 601.2c + CR 105.2: no nongreen spell or ability from a nongreen source
/// can target Gaea's Revenge — its controller's included.
#[test]
fn gaeas_revenge_cant_be_targeted_by_any_nongreen_source() {
    assert!(!targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Spell,
        Some(ManaColor::Red)
    ));
    assert!(!targetable(
        &GAEAS_REVENGE,
        P1,
        Kind::Spell,
        Some(ManaColor::Red)
    ));
    assert!(!targetable(&GAEAS_REVENGE, P0, Kind::Ability, None));
}

/// Control: green spells and abilities from green sources can target it.
#[test]
fn gaeas_revenge_can_be_targeted_by_green_sources() {
    assert!(targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Spell,
        Some(ManaColor::Green)
    ));
    assert!(targetable(
        &GAEAS_REVENGE,
        P0,
        Kind::Ability,
        Some(ManaColor::Green)
    ));
}

#[test]
fn gaeas_revenge_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            GAEAS_REVENGE.name,
            &["Haste"],
            &["Creature"],
            &["Elemental"],
            GAEAS_REVENGE.oracle
        ),
        Vec::<String>::new()
    );
}

const FIENDSLAYER_PALADIN: Protected = Protected {
    name: "Fiendslayer Paladin",
    oracle: "First strike (This creature deals combat damage before creatures without first strike.)\nLifelink (Damage dealt by this creature also causes you to gain that much life.)\nThis creature can't be the target of black or red spells your opponents control.",
    power: 2,
    toughness: 2,
};

/// CR 601.2c + CR 105.2: an opponent's black or red spell can't target the
/// Paladin; an opponent's blue spell and black ability can.
#[test]
fn fiendslayer_paladin_turns_away_an_opponents_black_or_red_spell() {
    let paladin = &FIENDSLAYER_PALADIN;
    assert!(!targetable(
        paladin,
        P0,
        Kind::Spell,
        Some(ManaColor::Black)
    ));
    assert!(!targetable(paladin, P0, Kind::Spell, Some(ManaColor::Red)));
    assert!(targetable(paladin, P0, Kind::Spell, Some(ManaColor::Blue)));
    assert!(targetable(
        paladin,
        P0,
        Kind::Ability,
        Some(ManaColor::Black)
    ));
}

/// CR 601.2c: the restriction names the opponents' spells; its controller's own
/// black spell can target it.
#[test]
fn fiendslayer_paladin_can_be_targeted_by_its_controllers_black_spell() {
    assert!(targetable(
        &FIENDSLAYER_PALADIN,
        P1,
        Kind::Spell,
        Some(ManaColor::Black)
    ));
}

#[test]
fn fiendslayer_paladin_face_has_no_gap() {
    let gaps = gaps_with_subtypes(
        FIENDSLAYER_PALADIN.name,
        &["First strike", "Lifelink"],
        &["Creature"],
        &["Human", "Knight"],
        FIENDSLAYER_PALADIN.oracle,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const DISPLAY_OF_DOMINANCE: &str = "Choose one —\n• Destroy target blue or black noncreature permanent.\n• Permanents you control can't be the targets of blue or black spells your opponents control this turn.";

/// P0 resolves Display of Dominance's second mode with a creature on the
/// battlefield, then `caster` casts "Destroy target creature." of `color`: can it
/// target P0's creature? Two creatures of P1 keep the target prompt open.
fn targetable_after_display(caster: PlayerId, color: ManaColor) -> bool {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let guarded = sc.add_creature(P0, "Guarded Bear", 2, 2).id();
    sc.add_creature(P1, "Other Bear A", 2, 2);
    sc.add_creature(P1, "Other Bear B", 2, 2);
    let display = sc
        .add_spell_to_hand_from_oracle(P0, "Display of Dominance", true, DISPLAY_OF_DOMINANCE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let doom = sc
        .add_spell_to_hand_from_oracle(caster, "Doom", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .with_color(vec![color])
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&display].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: display,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Display of Dominance is cast");
    for _ in 0..10 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => GameAction::SelectModes { indices: vec![1] },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => break,
        };
        runner.act(action).expect("Display of Dominance resolves");
    }
    assert!(
        runner.state().stack.is_empty(),
        "Display of Dominance resolved"
    );
    runner.state_mut().priority_player = caster;
    runner.state_mut().active_player = caster;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    let card_id = runner.state().objects[&doom].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: doom,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "a target is asked for, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal = &target_slots[0].legal_targets;
    assert!(legal.len() >= 2, "the other creatures stay targetable");
    legal.contains(&TargetRef::Object(guarded))
}

/// CR 601.2c + CR 105.2 + CR 611.2c: for the turn, an opponent's blue or black
/// spell can't target P0's permanents; an opponent's green spell can.
#[test]
fn display_of_dominance_turns_away_blue_or_black_spells_of_opponents() {
    assert!(!targetable_after_display(P1, ManaColor::Blue));
    assert!(!targetable_after_display(P1, ManaColor::Black));
    assert!(targetable_after_display(P1, ManaColor::Green));
}

/// CR 601.2c: the restriction names the opponents' spells; P0's own blue spell
/// can still target P0's creature.
#[test]
fn display_of_dominance_leaves_its_controllers_spells_alone() {
    assert!(targetable_after_display(P0, ManaColor::Blue));
}

#[test]
fn display_of_dominance_face_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Display of Dominance",
        &[],
        &["Instant"],
        &[],
        DISPLAY_OF_DOMINANCE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}
