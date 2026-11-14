//! Cartas da fila de cobertura do motor (sessão manual de 12/12/2026, noite).
//!
//! - **Voice of Many**: "for each opponent who controls fewer creatures than
//!   you" — o comparativo só conhecia "more", e o "for each opponent who
//!   controls …" não chegava ao núcleo compartilhado da contagem.
//! - **Within Range**: "the number of creatures attacking them" — "attacking
//!   them" dentro de "each opponent …" é o jogador da iteração
//!   (`ControllerRef::ScopedPlayer`).
//! - **Ghastly Demise**: "if its toughness is less than or equal to the number
//!   of cards in your graveyard" — o comparador só aceitava número fixo.
//!   E, com alvo na instrução, "its" é o ALVO (`TargetMatchesFilter` +
//!   `PtComparison`): antes virava `CostPaidObject`, nunca ligado a alvo, e
//!   a condição era sempre falsa. Conserta também Ent's Fury (o marcador
//!   nunca entrava), Desperate Plea e Exert Influence.
//! - **Lithomantic Barrage**: "instead if that target is white and/or blue" —
//!   "that target" não era sujeito anafórico e a lista de cores só aceitava
//!   "or".

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::mana::ManaType;
use engine::types::phase::Phase;

#[allow(dead_code)]
fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
    let mut keywords = Vec::new();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

const VOICE_OF_MANY: &str =
    "When this creature enters, draw a card for each opponent who controls fewer creatures than you.";

/// P0 casts Voice of Many with one other creature (so P0 controls two after
/// it enters). Returns how many cards P0 drew.
fn voice_of_many_draws(p1_creatures: usize, p2_creatures: usize) -> usize {
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "My Other Creature", 1, 1);
    for i in 0..p1_creatures {
        scenario.add_creature(P1, &format!("P1 Creature {i}"), 1, 1);
    }
    for i in 0..p2_creatures {
        scenario.add_creature(p2, &format!("P2 Creature {i}"), 1, 1);
    }
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let voice = scenario
        .add_creature_to_hand_from_oracle(P0, "Voice of Many", 3, 3, VOICE_OF_MANY)
        .id();
    let mut runner = scenario.build();
    let before = runner.state().players[P0.0 as usize].hand.len();
    runner.cast(voice).free_cast().resolve();
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    runner.state().players[P0.0 as usize].hand.len() + 1 - before
}

#[test]
fn voice_of_many_counts_opponents_with_fewer_creatures() {
    // P0 controls 2. P1 (1) counts; P2 (2, a tie) does not.
    assert_eq!(voice_of_many_draws(1, 2), 1);
    // Both with fewer: two cards.
    assert_eq!(voice_of_many_draws(0, 1), 2);
    // Control: nobody with fewer.
    assert_eq!(voice_of_many_draws(2, 5), 0);
}

#[test]
fn voice_of_many_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Voice of Many",
            &["Creature", "Elf", "Druid"],
            VOICE_OF_MANY
        ),
        Vec::<String>::new()
    );
}

const WITHIN_RANGE: &str = "Whenever you attack, each opponent loses life equal to the number of creatures attacking them.";

#[test]
fn within_range_drains_each_opponent_by_their_own_attackers() {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Within Range", WITHIN_RANGE);
    let a = scenario.add_creature(P0, "Attacker A", 1, 1).id();
    let b = scenario.add_creature(P0, "Attacker B", 1, 1).id();
    let c = scenario.add_creature(P0, "Attacker C", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (a, AttackTarget::Player(P1)),
            (b, AttackTarget::Player(P1)),
            (c, AttackTarget::Player(p2)),
        ])
        .expect("declare attackers");
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    let life = |p: PlayerId| runner.state().players[p.0 as usize].life;
    // Two attack P1, one attacks P2 — combat damage has not happened yet.
    assert_eq!(life(P1), 18);
    assert_eq!(life(p2), 19);
    // Control: the controller never loses life.
    assert_eq!(life(P0), 20);
}

#[test]
fn within_range_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Within Range", &["Enchantment"], WITHIN_RANGE),
        Vec::<String>::new()
    );
}

const GHASTLY_DEMISE: &str = "Destroy target nonblack creature if its toughness is less than or equal to the number of cards in your graveyard.";

/// Three cards in P0's graveyard; returns whether the target died.
fn ghastly_demise_kills(toughness: i32) -> bool {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        scenario.add_creature_to_graveyard(P0, &format!("Dead {i}"), 1, 1);
    }
    let target = scenario
        .add_creature(P1, "Their Creature", 2, toughness)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Ghastly Demise", true, GHASTLY_DEMISE)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[target])
        .resolve();
    runner.state().objects[&target].zone == Zone::Graveyard
}

#[test]
fn ghastly_demise_compares_toughness_with_graveyard_size() {
    // Three cards in the graveyard: toughness 3 dies.
    assert!(ghastly_demise_kills(3));
    // Control: toughness 4 survives.
    assert!(!ghastly_demise_kills(4));
}

#[test]
fn ghastly_demise_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Ghastly Demise", &["Instant"], GHASTLY_DEMISE),
        Vec::<String>::new()
    );
}

/// "if its toughness is N or less" (fixed threshold) on a targeting
/// instruction: same class as Ghastly Demise, also never destroyed before.
#[test]
fn target_toughness_fixed_threshold_reads_the_target() {
    use engine::types::zones::Zone;
    let run = |toughness: i32| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let target = scenario
            .add_creature(P1, "Their Creature", 2, toughness)
            .id();
        let spell = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Probe Removal",
                true,
                "Destroy target creature if its toughness is 3 or less.",
            )
            .id();
        let mut runner = scenario.build();
        runner
            .cast(spell)
            .free_cast()
            .target_objects(&[target])
            .resolve();
        runner.state().objects[&target].zone == Zone::Graveyard
    };
    assert!(run(3));
    assert!(!run(4));
}

const DESPERATE_PLEA: &str = "As an additional cost to cast this spell, sacrifice a creature.\nChoose one or both —\n• Return target creature card from your graveyard to the battlefield if its power is less than or equal to the sacrificed creature's power.\n• Destroy target creature.";

/// Sacrifices a 3-power creature; returns whether the graveyard card with
/// `card_power` came back.
fn desperate_plea_returns(card_power: i32) -> bool {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let fodder = scenario.add_creature(P0, "Sacrificed Creature", 3, 3).id();
    let card = scenario
        .add_creature_to_graveyard(P0, "Graveyard Creature", card_power, 1)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Desperate Plea", false, DESPERATE_PLEA)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .modes(&[0])
        .sacrifice_with(&[fodder])
        .target_objects(&[card])
        .resolve();
    runner.state().objects[&card].zone == Zone::Battlefield
}

#[test]
fn desperate_plea_compares_with_the_sacrificed_power() {
    assert!(desperate_plea_returns(3));
    // Control: power 4 is above the sacrificed creature's 3.
    assert!(!desperate_plea_returns(4));
}

const EXERT_INFLUENCE: &str = "Converge — Gain control of target creature if its power is less than or equal to the number of colors of mana spent to cast this spell.";

/// Pays a generic-2 Exert Influence with `mana`; returns whether P0 took the
/// opponent's creature of `power`.
fn exert_influence_steals(mana: [ManaType; 2], power: i32) -> bool {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaCost, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario.add_creature(P1, "Their Creature", power, 5).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Exert Influence", false, EXERT_INFLUENCE)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut state = scenario.build().state().clone();
    for (index, kind) in mana.into_iter().enumerate() {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(kind, ObjectId(97_000 + index as u64), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    runner.cast(spell).target_objects(&[target]).resolve();
    runner.state().objects[&target].controller == P0
}

#[test]
fn exert_influence_compares_with_colors_spent() {
    // Two colors spent: power 2 is taken.
    assert!(exert_influence_steals([ManaType::Blue, ManaType::Red], 2));
    // Control: one color spent, power 2 stays.
    assert!(!exert_influence_steals([ManaType::Blue, ManaType::Blue], 2));
}

#[test]
fn desperate_plea_and_exert_influence_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Desperate Plea", &["Sorcery"], DESPERATE_PLEA),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Exert Influence", &["Sorcery"], EXERT_INFLUENCE),
        Vec::<String>::new()
    );
}

const LITHOMANTIC_BARRAGE: &str = "This spell can't be countered.\nLithomantic Barrage deals 1 damage to target creature or planeswalker. It deals 5 damage instead if that target is white and/or blue.";

fn lithomantic_damage(color: engine::types::mana::ManaColor) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario
        .add_creature(P1, "Their Creature", 2, 9)
        .with_color(vec![color])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Lithomantic Barrage", true, LITHOMANTIC_BARRAGE)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[target])
        .resolve();
    runner.state().objects[&target].damage_marked
}

#[test]
fn lithomantic_barrage_deals_five_to_white_or_blue() {
    use engine::types::mana::ManaColor;
    assert_eq!(lithomantic_damage(ManaColor::Blue), 5);
    assert_eq!(lithomantic_damage(ManaColor::White), 5);
    // Control: a green target takes 1.
    assert_eq!(lithomantic_damage(ManaColor::Green), 1);
}

#[test]
fn lithomantic_barrage_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Lithomantic Barrage", &["Instant"], LITHOMANTIC_BARRAGE),
        Vec::<String>::new()
    );
}
