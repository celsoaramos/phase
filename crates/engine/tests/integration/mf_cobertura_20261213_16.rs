//! Cartas da fila de cobertura do motor (rotina de 13/12/2026, 16h UTC).
//!
//! - **Ao, the Dawn Sky** (parcial): "each permanent you control that's a
//!   creature or Vehicle" — a lista do "that's a …" só aceitava tipos de carta
//!   e parava em "creature", perdendo o "or Vehicle" calada (o Destroy da mesma
//!   forma saía sem aviso). Agora uma perna pode ser subtipo. O modo 1 (Dig com
//!   "total mana value 4 or less") segue lacuna: o Dig não tem teto de valor
//!   total.
//! - **Titan's Presence**: já sem lacuna na base; o teste joga a carta.
//! - Kambal, Aminatou e Auntie Ool seguem com a lacuna (motivo na fila); os
//!   testes de cobertura abaixo travam que elas continuam avisando.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::phase::Phase;

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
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

const KAMBAL: &str = "Whenever one or more tokens your opponents control enter, for each of them, create a tapped token that's a copy of it. This ability triggers only once each turn.\nWhenever one or more tokens you control enter, each opponent loses 1 life and you gain 1 life.";
const TITANS_PRESENCE: &str = "As an additional cost to cast this spell, reveal a colorless creature card from your hand.\nExile target creature if its power is less than or equal to the revealed card's power.";
const AMINATOU: &str = "+1: Draw a card, then put a card from your hand on top of your library.\n\u{2212}1: Exile another target permanent you own, then return it to the battlefield under your control.\n\u{2212}6: Choose left or right. Each player gains control of all nonland permanents other than Aminatou controlled by the next player in the chosen direction.\nAminatou, the Fateshifter can be your commander.";
const AO: &str = "Flying, vigilance\nWhen Ao dies, choose one \u{2014}\n\u{2022} Look at the top seven cards of your library. Put any number of nonland permanent cards with total mana value 4 or less from among them onto the battlefield. Put the rest on the bottom of your library in a random order.\n\u{2022} Put two +1/+1 counters on each permanent you control that's a creature or Vehicle.";
const AUNTIE_OOL: &str = "Ward\u{2014}Blight 2. (To blight 2, a player puts two -1/-1 counters on a creature they control.)\nWhenever one or more -1/-1 counters are put on a creature, draw a card if you control that creature. If you don't control it, its controller loses 1 life.";

/// Casts Titan's Presence revealing a colorless creature card of power
/// `revealed_power` and aiming at an opponent's creature of power
/// `target_power`. Returns whether the target was exiled.
fn titans_presence_exiles(revealed_power: i32, target_power: i32) -> bool {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let revealed = scenario
        .add_creature_to_hand(P0, "Colorless Titan", revealed_power, revealed_power)
        .with_mana_cost(ManaCost::generic(7))
        .id();
    let victim = scenario
        .add_creature(P1, "Their Creature", target_power, target_power)
        .id();
    let mut builder =
        scenario.add_spell_to_hand_from_oracle(P0, "Titan's Presence", true, TITANS_PRESENCE);
    builder.with_mana_cost(ManaCost::generic(0));
    let spell = builder.id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Titan's Presence");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost {
                kind: PayCostKind::Reveal { .. },
                ..
            } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![revealed],
                    })
                    .expect("reveal");
            }
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    break;
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let pick = actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(id)) } if *id == victim)
                    })
                    .cloned()
                    .or_else(|| actions.into_iter().next())
                    .expect("a legal answer");
                runner.act(pick).expect("answer");
            }
        }
    }
    runner.state().objects[&victim].zone == engine::types::zones::Zone::Exile
}

#[test]
fn titans_presence_exiles_by_the_revealed_cards_power() {
    assert!(titans_presence_exiles(5, 5));
    assert!(titans_presence_exiles(5, 2));
    // Control: a creature bigger than the revealed card stays.
    assert!(!titans_presence_exiles(5, 6));
}

#[test]
fn titans_presence_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Titan's Presence", &[], &["Instant"], TITANS_PRESENCE),
        Vec::<String>::new()
    );
}

const PERMANENT_CREATURE_OR_VEHICLE: &str =
    "Put a +1/+1 counter on each permanent you control that's a creature or Vehicle.";

/// Returns the +1/+1 counters on (creature, Vehicle, plain artifact, their
/// creature) after the spell resolves.
fn counters_on_creature_or_vehicle(oracle: &str) -> (u32, u32, u32, u32) {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let vehicle = scenario
        .add_artifact_from_oracle(P0, "My Vehicle", "Crew 1")
        .with_subtypes(vec!["Vehicle"])
        .id();
    let rock = scenario
        .add_artifact_from_oracle(P0, "My Rock", "{T}: Add {C}.")
        .id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe Spell", false, oracle)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).free_cast().resolve();
    let count = |id| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (count(creature), count(vehicle), count(rock), count(theirs))
}

#[test]
fn that_s_a_creature_or_vehicle_keeps_the_vehicle_leg() {
    // The Vehicle gets its counter; the plain artifact and the opponent's
    // creature do not (control).
    assert_eq!(
        counters_on_creature_or_vehicle(PERMANENT_CREATURE_OR_VEHICLE),
        (1, 1, 0, 0)
    );
}

/// Ao dies; P0 picks `mode`. Returns the +1/+1 counters on (creature, Vehicle,
/// plain artifact, their creature).
fn ao_dies_choosing(mode: usize) -> (u32, u32, u32, u32) {
    use engine::types::actions::GameAction;
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ao = scenario
        .add_creature_from_oracle(P0, "Ao, the Dawn Sky", 5, 4, AO)
        .id();
    let creature = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let vehicle = scenario
        .add_artifact_from_oracle(P0, "My Vehicle", "Crew 1")
        .with_subtypes(vec!["Vehicle"])
        .id();
    let rock = scenario
        .add_artifact_from_oracle(P0, "My Rock", "{T}: Add {C}.")
        .id();
    let theirs = scenario.add_creature(P1, "Their Bear", 2, 2).id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Kill Spell", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    runner
        .cast(kill)
        .free_cast()
        .target_objects(&[ao])
        .resolve();
    for _ in 0..20 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err() {
                break;
            }
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::SelectModes { indices } if indices == &vec![mode]))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(pick) = pick else { break };
        runner.act(pick).expect("answer");
    }
    assert_eq!(
        runner.state().objects[&ao].zone,
        engine::types::zones::Zone::Graveyard
    );
    let count = |id| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (count(creature), count(vehicle), count(rock), count(theirs))
}

#[test]
fn ao_dies_and_counters_its_creatures_and_vehicles() {
    assert_eq!(ao_dies_choosing(1), (2, 2, 0, 0));
}

#[test]
fn ao_counter_mode_has_no_gap_and_the_dig_mode_keeps_its_gap() {
    let body = AO.trim_start_matches("Flying, vigilance\n");
    // The total-mana-value Dig mode stays a gap (the Dig has no total cap);
    // the counter mode no longer reports one.
    assert_eq!(
        gaps(
            "Ao, the Dawn Sky",
            &["Flying", "Vigilance"],
            &["Creature", "Dragon", "Spirit"],
            body
        ),
        vec!["Effect:modal_mode_unsupported_qualifier".to_string()]
    );
}

/// The cards this round could not finish keep reporting their gap.
#[test]
fn blocked_cards_keep_their_gaps() {
    assert!(!gaps(
        "Kambal, Profiteering Mayor",
        &[],
        &["Creature", "Human", "Advisor"],
        KAMBAL
    )
    .is_empty());
    assert!(!gaps(
        "Aminatou, the Fateshifter",
        &[],
        &["Planeswalker", "Aminatou"],
        AMINATOU
    )
    .is_empty());
    assert!(!gaps(
        "Auntie Ool, Cursewretch",
        &["Ward"],
        &["Creature", "Goblin", "Warlock"],
        AUNTIE_OOL
    )
    .is_empty());
}
