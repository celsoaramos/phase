//! Cartas da fila de cobertura do motor (sessão manual de 12/12/2026, tarde).
//!
//! - **Crypt Rats**: "{X}: … Spend only black mana on X." A frase ficava sem
//!   ler e a habilidade aceitava qualquer mana. Com custo só `{X}`, toda mana
//!   paga X, então a trava vira `ActivationManaPaymentRestriction::OnlyColorOnX`
//!   (só mana preta paga a ativação).
//! - **Symmetry Matrix**: "power equal to its toughness" vira
//!   `FilterProp::PowerEqualsToughness` (o swallow de quantidade dinâmica
//!   deixava a carta sem gatilho).
//! - **Desecrate Reality**: "if {C} was spent" no Adamant incolor —
//!   `CastManaSpentMetric::Colorless`.
//! - **Windgrace's Judgment**: "For any number of opponents, destroy target
//!   nonland permanent that player controls" = um "up to one target" por
//!   oponente.
//! - **Dream Devourer**: "Whenever you foretell a card" (sem filtro).
//! - **Selfless Squire**: "Whenever damage that would be dealt to you is
//!   prevented" (modo `DamagePreventedOnce` sem matcher).
//! - **Papalymo Totolymo**: "each opponent who lost life this turn".
//! - **Shadow of Mortality**: "costs {X} less … where X is the difference"
//!   (vida abaixo da inicial, `QuantityRef::LifeBelowStarting`).
//! - **Drowner of Truth**: gatilho de conjuração "if {C} was spent to cast it".
//! - **Deepwood Denizen**: "for each +1/+1 counter on creatures you control".
//! - **Huskburster Swarm**: "creature card you own in exile and in your
//!   graveyard" = união das duas zonas.

use engine::game::casting::activated_ability_definitions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::CastPaymentMode;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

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

const CRYPT_RATS: &str = "{X}: This creature deals X damage to each creature and each player. Spend only black mana on X.";

/// Activates Crypt Rats for X = 2 with two units of `mana` in the pool.
/// Returns (activation accepted, P0 life, P1 life, bystander zone).
fn crypt_rats_for_two(mana: ManaType) -> (bool, i32, i32, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let rats = scenario
        .add_creature_from_oracle(P0, "Crypt Rats", 1, 1, CRYPT_RATS)
        .id();
    let bystander = scenario.add_creature(P1, "Bystander", 2, 2).id();
    let mut state = scenario.build().state().clone();
    for index in 0..2u64 {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(mana, ObjectId(20_000 + index), false, Vec::new()),
        );
    }
    let ability_index = activated_ability_definitions(&state, rats)
        .first()
        .map(|(index, _)| *index)
        .expect("Crypt Rats has its activated ability");
    let mut runner = GameRunner::from_state(state);
    let mut accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: rats,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    if accepted {
        accepted = runner.act(GameAction::ChooseX { value: 2 }).is_ok();
    }
    if accepted {
        answer_prompts(&mut runner);
        accepted = !runner.state().stack.is_empty();
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    let state = runner.state();
    (
        accepted,
        state.players[P0.0 as usize].life,
        state.players[P1.0 as usize].life,
        state.objects[&bystander].zone,
    )
}

#[test]
fn crypt_rats_pays_x_only_with_black_mana() {
    let (accepted, me, them, bystander) = crypt_rats_for_two(ManaType::Black);
    assert!(accepted, "two black mana pay X = 2");
    assert_eq!((me, them), (18, 18), "2 damage to each player");
    assert_eq!(bystander, Zone::Graveyard, "2 damage to each creature");

    // Control: red mana cannot pay X.
    let (accepted, me, them, bystander) = crypt_rats_for_two(ManaType::Red);
    assert!(!accepted, "red mana must not pay Crypt Rats' X");
    assert_eq!((me, them), (20, 20));
    assert_eq!(bystander, Zone::Battlefield);
}

#[test]
fn crypt_rats_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Crypt Rats", &["Creature", "Rat"], CRYPT_RATS),
        Vec::<String>::new()
    );
}

/// Only a pure-`{X}` mana cost reads the rider: with other mana symbols only
/// the X part is restricted, which the activation-wide gate cannot express.
#[test]
fn spend_only_on_x_rider_stays_a_gap_on_a_mixed_cost() {
    let oracle = "{X}{B}: This creature deals X damage to each creature and each player. Spend only black mana on X.";
    assert!(!gaps("Mixed Rats", &["Creature", "Rat"], oracle).is_empty());
}

const SYMMETRY_MATRIX: &str = "Whenever a creature you control with power equal to its toughness enters, you may pay {1}. If you do, draw a card.";

/// A `power`/`toughness` creature enters under P0 with one colorless mana
/// floating; returns P0's hand size afterwards.
fn symmetry_matrix_hand_after(power: i32, toughness: i32) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Symmetry Matrix", 0, 1, SYMMETRY_MATRIX);
    let entering = scenario
        .add_creature_to_hand(P0, "Entering Creature", power, toughness)
        .id();
    scenario.add_card_to_library_top(P0, "Matrix Draw");
    let mut runner = scenario.build();
    runner.state_mut().add_mana_to_pool(
        P0,
        ManaUnit::new(ManaType::Colorless, ObjectId(30_000), false, Vec::new()),
    );
    let _ = runner
        .cast(entering)
        .free_cast()
        .accept_optional()
        .try_resolve();
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    runner.state().players[P0.0 as usize].hand.len()
}

#[test]
fn symmetry_matrix_triggers_only_on_power_equal_to_toughness() {
    assert_eq!(symmetry_matrix_hand_after(2, 2), 1, "a 2/2 draws a card");
    // Control: a 2/3 does not trigger.
    assert_eq!(
        symmetry_matrix_hand_after(2, 3),
        0,
        "a 2/3 does not trigger"
    );
}

#[test]
fn symmetry_matrix_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Symmetry Matrix", &["Artifact"], SYMMETRY_MATRIX),
        Vec::<String>::new()
    );
}

const DESECRATE_REALITY: &str = "For each opponent, exile up to one target permanent that player controls with an even mana value. (Zero is even.)\nAdamant — If at least three colorless mana was spent to cast this spell, return a permanent card with an odd mana value from your graveyard to the battlefield.";

/// Casts Desecrate Reality paying {7} from a pool of seven `mana` units.
/// Returns (zone of the odd-MV graveyard creature, zone of the even-MV target).
fn desecrate_reality_with(mana: ManaType) -> (Zone, Zone) {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Desecrate Reality", false, DESECRATE_REALITY)
        .with_mana_cost(ManaCost::generic(7))
        .id();
    let odd = scenario
        .add_creature_to_graveyard(P0, "Odd Creature", 1, 1)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let even = scenario
        .add_creature(P1, "Even Creature", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut state = scenario.build().state().clone();
    for index in 0..7u64 {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(mana, ObjectId(40_000 + index), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let outcome = runner.cast(spell).target_object(even).try_resolve();
    assert!(outcome.is_ok(), "cast must succeed: {:?}", outcome.err());
    answer_prompts(&mut runner);
    let state = runner.state();
    (state.objects[&odd].zone, state.objects[&even].zone)
}

#[test]
fn desecrate_reality_adamant_reads_colorless_mana_spent() {
    let (odd, even) = desecrate_reality_with(ManaType::Colorless);
    assert_eq!(even, Zone::Exile, "the even-MV permanent is exiled");
    assert_eq!(
        odd,
        Zone::Battlefield,
        "seven colorless: adamant returns the odd card"
    );

    // Control: seven black mana is not colorless.
    let (odd, even) = desecrate_reality_with(ManaType::Black);
    assert_eq!(even, Zone::Exile);
    assert_eq!(
        odd,
        Zone::Graveyard,
        "no colorless spent: adamant does nothing"
    );
}

#[test]
fn desecrate_reality_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Desecrate Reality", &["Sorcery"], DESECRATE_REALITY),
        Vec::<String>::new()
    );
}

const WINDGRACES_JUDGMENT: &str =
    "For any number of opponents, destroy target nonland permanent that player controls.";

#[test]
fn windgraces_judgment_destroys_one_chosen_permanent_per_opponent() {
    let p2 = engine::types::player::PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Windgrace's Judgment", true, WINDGRACES_JUDGMENT)
        .id();
    let first = scenario
        .add_creature(P1, "First Opponent's Creature", 2, 2)
        .id();
    let second = scenario
        .add_creature(p2, "Second Opponent's Creature", 2, 2)
        .id();
    let spared = scenario.add_creature(p2, "Spared Creature", 2, 2).id();
    let mine = scenario.add_creature(P0, "My Creature", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[first, second])
        .resolve();
    let state = runner.state();
    assert_eq!(state.objects[&first].zone, Zone::Graveyard);
    assert_eq!(state.objects[&second].zone, Zone::Graveyard);
    // Control: one target per opponent; untargeted permanents stay.
    assert_eq!(state.objects[&spared].zone, Zone::Battlefield);
    assert_eq!(state.objects[&mine].zone, Zone::Battlefield);
}

#[test]
fn windgraces_judgment_may_choose_no_opponent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Windgrace's Judgment", true, WINDGRACES_JUDGMENT)
        .id();
    let theirs = scenario.add_creature(P1, "Their Creature", 2, 2).id();
    let mut runner = scenario.build();
    runner.cast(spell).free_cast().target_objects(&[]).resolve();
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Battlefield);
}

#[test]
fn windgraces_judgment_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Windgrace's Judgment", &["Instant"], WINDGRACES_JUDGMENT),
        Vec::<String>::new()
    );
}

const DREAM_DEVOURER: &str = "Each nonland card in your hand without foretell has foretell. Its foretell cost is equal to its mana cost reduced by {2}. (During your turn, you may pay {2} and exile it from your hand face down. Cast it on a later turn for its foretell cost.)\nWhenever you foretell a card, this creature gets +2/+0 until end of turn.";

/// Dream Devourer's power after P0 either foretells a card from hand
/// (`foretell`) or casts it normally.
fn dream_devourer_power_after(foretell: bool) -> i32 {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let devourer = scenario
        .add_creature_from_oracle(P0, "Dream Devourer", 0, 3, DREAM_DEVOURER)
        .id();
    let card = scenario
        .add_creature_to_hand(P0, "Foretold Creature", 3, 3)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = scenario.build();
    for index in 0..2u64 {
        runner.state_mut().add_mana_to_pool(
            P0,
            ManaUnit::new(
                ManaType::Colorless,
                ObjectId(50_000 + index),
                false,
                Vec::new(),
            ),
        );
    }
    if foretell {
        let action = engine::ai_support::legal_actions(runner.state())
            .into_iter()
            .find(|a| matches!(a, GameAction::Foretell { object_id, .. } if *object_id == card))
            .expect("Dream Devourer grants foretell to the card in hand");
        runner.act(action).expect("foretell the card");
    } else {
        let _ = runner.cast(card).try_resolve();
    }
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&devourer].power.unwrap_or(0)
}

#[test]
fn dream_devourer_pumps_when_you_foretell() {
    assert_eq!(
        dream_devourer_power_after(true),
        2,
        "foretelling gives +2/+0"
    );
    // Control: casting the card normally is not foretelling.
    assert_eq!(dream_devourer_power_after(false), 0);
}

#[test]
fn dream_devourer_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Dream Devourer",
            &["Creature", "Human", "Cleric"],
            DREAM_DEVOURER
        ),
        Vec::<String>::new()
    );
}

const SELFLESS_SQUIRE: &str = "Flash\nWhen this creature enters, prevent all damage that would be dealt to you this turn.\nWhenever damage that would be dealt to you is prevented, put that many +1/+1 counters on this creature.";

/// Squire on the battlefield with a shield preventing all damage to P0 this
/// turn (`shield`), then a 3-damage spell aimed at P0. Returns the Squire's
/// +1/+1 counters and P0's life.
fn selfless_squire_after_three_damage(shield: bool) -> (u32, i32) {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let squire = scenario
        .add_creature_from_oracle(P0, "Selfless Squire", 1, 1, SELFLESS_SQUIRE)
        .id();
    let fog = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Personal Fog",
            false,
            "Prevent all damage that would be dealt to you this turn.",
        )
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Three Shock",
            false,
            "This spell deals 3 damage to target player.",
        )
        .id();
    let mut runner = scenario.build();
    if shield {
        runner.cast(fog).free_cast().resolve();
    }
    runner.cast(bolt).free_cast().target_player(P0).resolve();
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    let state = runner.state();
    let counters = state.objects[&squire]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (counters, state.players[P0.0 as usize].life)
}

#[test]
fn selfless_squire_grows_by_the_prevented_damage() {
    assert_eq!(
        selfless_squire_after_three_damage(true),
        (3, 20),
        "3 prevented → 3 counters"
    );
    // Control: unprevented damage gives no counters.
    assert_eq!(selfless_squire_after_three_damage(false), (0, 17));
}

#[test]
fn selfless_squire_has_no_coverage_gaps() {
    // The Flash keyword line is a printed keyword; the database supplies it.
    let body = SELFLESS_SQUIRE.trim_start_matches("Flash\n");
    assert_eq!(
        gaps("Selfless Squire", &["Creature", "Human", "Soldier"], body),
        Vec::<String>::new()
    );
}

const PAPALYMO_TOTOLYMO: &str = "{4}, {T}, Sacrifice Papalymo Totolymo: Each opponent who lost life this turn sacrifices a creature with the greatest power among creatures they control.";

/// Activates Papalymo with P1 having lost life this turn (`lost`). Returns the
/// zones of P1's 4/4 and 2/2.
fn papalymo_after(lost: bool) -> (Zone, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let papalymo = scenario
        .add_creature_from_oracle(P0, "Papalymo Totolymo", 1, 3, PAPALYMO_TOTOLYMO)
        .id();
    let big = scenario.add_creature(P1, "Big Creature", 4, 4).id();
    let small = scenario.add_creature(P1, "Small Creature", 2, 2).id();
    let mut state = scenario.build().state().clone();
    if lost {
        state.players[P1.0 as usize].life_lost_this_turn = 2;
        state.players[P1.0 as usize].life = 18;
    }
    for index in 0..4u64 {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(
                ManaType::Colorless,
                ObjectId(60_000 + index),
                false,
                Vec::new(),
            ),
        );
    }
    let ability_index = activated_ability_definitions(&state, papalymo)
        .first()
        .map(|(index, _)| *index)
        .expect("Papalymo has its activated ability");
    let mut runner = GameRunner::from_state(state);
    runner
        .act(GameAction::ActivateAbility {
            source_id: papalymo,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate Papalymo");
    answer_prompts(&mut runner);
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    let state = runner.state();
    (state.objects[&big].zone, state.objects[&small].zone)
}

#[test]
fn papalymo_makes_only_opponents_who_lost_life_sacrifice() {
    assert_eq!(
        papalymo_after(true),
        (Zone::Graveyard, Zone::Battlefield),
        "the opponent who lost life sacrifices their greatest-power creature"
    );
    // Control: an opponent who lost no life this turn keeps both.
    assert_eq!(
        papalymo_after(false),
        (Zone::Battlefield, Zone::Battlefield)
    );
}

#[test]
fn papalymo_has_no_coverage_gaps() {
    let oracle = "Whenever you cast a noncreature spell, Papalymo Totolymo deals 1 damage to each opponent and you gain 1 life.\n{4}, {T}, Sacrifice Papalymo Totolymo: Each opponent who lost life this turn sacrifices a creature with the greatest power among creatures they control.";
    assert_eq!(
        gaps(
            "Papalymo Totolymo",
            &["Creature", "Lalafell", "Wizard"],
            oracle
        ),
        Vec::<String>::new()
    );
}

const SHADOW_OF_MORTALITY: &str = "If your life total is less than your starting life total, this spell costs {X} less to cast, where X is the difference.";

/// P0 at `life` casts Shadow of Mortality ({13}{B}{B} here: generic 13 + BB)
/// from a pool of fifteen black mana; returns the mana left in the pool.
fn shadow_of_mortality_pool_left(life: i32) -> usize {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let shadow = scenario
        .add_creature_to_hand_from_oracle(P0, "Shadow of Mortality", 7, 7, SHADOW_OF_MORTALITY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 13,
        })
        .id();
    let mut state = scenario.build().state().clone();
    state.players[P0.0 as usize].life = life;
    for index in 0..15u64 {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(ManaType::Black, ObjectId(70_000 + index), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(shadow).try_resolve();
    answer_prompts(&mut runner);
    runner.state().players[P0.0 as usize].mana_pool.total()
}

#[test]
fn shadow_of_mortality_costs_less_by_the_life_below_starting() {
    // 20 starting, 12 life: 8 less → {5}{B}{B} = 7 paid of 15.
    assert_eq!(shadow_of_mortality_pool_left(12), 8);
    // Control: at (or above) the starting life total the full cost is paid.
    assert_eq!(shadow_of_mortality_pool_left(20), 0);
    assert_eq!(shadow_of_mortality_pool_left(25), 0);
}

#[test]
fn shadow_of_mortality_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Shadow of Mortality",
            &["Creature", "Avatar"],
            SHADOW_OF_MORTALITY
        ),
        Vec::<String>::new()
    );
}

const DROWNER_OF_TRUTH: &str = "When you cast this spell, if {C} was spent to cast it, create two 0/1 colorless Eldrazi Spawn creature tokens with \"Sacrifice this token: Add {C}.\"";

/// Casts Drowner of Truth ({5}{G/U} as generic 6 here) paying from a pool of
/// six `mana` units; returns how many Eldrazi Spawn tokens P0 controls.
fn drowner_spawns_with(mana: &[ManaType]) -> usize {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drowner = scenario
        .add_creature_to_hand_from_oracle(P0, "Drowner of Truth", 4, 6, DROWNER_OF_TRUTH)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    let mut state = scenario.build().state().clone();
    for (index, kind) in mana.iter().enumerate() {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(*kind, ObjectId(80_000 + index as u64), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(drowner).try_resolve();
    for _ in 0..4 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
        answer_prompts(&mut runner);
    }
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name.contains("Eldrazi Spawn"))
        .count()
}

#[test]
fn drowner_of_truth_reads_colorless_mana_spent() {
    let mut with_c = vec![ManaType::Green; 5];
    with_c.push(ManaType::Colorless);
    assert_eq!(drowner_spawns_with(&with_c), 2, "{{C}} spent: two Spawn");
    // Control: no colorless mana spent.
    assert_eq!(drowner_spawns_with(&[ManaType::Green; 6]), 0);
}

#[test]
fn drowner_of_truth_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Drowner of Truth",
            &["Creature", "Eldrazi", "Drone"],
            DROWNER_OF_TRUTH
        ),
        Vec::<String>::new()
    );
}

const DEEPWOOD_DENIZEN: &str = "Vigilance\n{5}{G}, {T}: Draw a card. This ability costs {1} less to activate for each +1/+1 counter on creatures you control.";

/// Deepwood Denizen with `counters` +1/+1 counters spread over P0's creatures
/// and a pool of {G} + two colorless. Returns (activation accepted, hand size).
fn deepwood_denizen_with_counters(counters: u32) -> (bool, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let denizen = scenario
        .add_creature_from_oracle(P0, "Deepwood Denizen", 1, 1, DEEPWOOD_DENIZEN)
        .id();
    if counters > 0 {
        scenario
            .add_creature(P0, "Countered Creature", 2, 2)
            .with_plus_counters(counters);
    }
    scenario.add_card_to_library_top(P0, "Denizen Draw");
    let mut state = scenario.build().state().clone();
    for (index, kind) in [ManaType::Green, ManaType::Colorless, ManaType::Colorless]
        .into_iter()
        .enumerate()
    {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(kind, ObjectId(90_000 + index as u64), false, Vec::new()),
        );
    }
    let ability_index = activated_ability_definitions(&state, denizen)
        .first()
        .map(|(index, _)| *index)
        .expect("Deepwood Denizen has its draw ability");
    let mut runner = GameRunner::from_state(state);
    let accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: denizen,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    if accepted {
        answer_prompts(&mut runner);
        runner.resolve_top();
    }
    (accepted, runner.state().players[P0.0 as usize].hand.len())
}

#[test]
fn deepwood_denizen_costs_less_per_counter_on_your_creatures() {
    // {5}{G} − 3 = {2}{G}: exactly the pool.
    assert_eq!(deepwood_denizen_with_counters(3), (true, 1));
    // Control: no counters, {5}{G} can't be paid with three mana.
    assert_eq!(deepwood_denizen_with_counters(0), (false, 0));
}

#[test]
fn deepwood_denizen_has_no_coverage_gaps() {
    let body = DEEPWOOD_DENIZEN.trim_start_matches("Vigilance\n");
    assert_eq!(
        gaps("Deepwood Denizen", &["Creature", "Elf", "Warrior"], body),
        Vec::<String>::new()
    );
}

const HUSKBURSTER_SWARM: &str =
    "This spell costs {1} less to cast for each creature card you own in exile and in your graveyard.";

/// Casts Huskburster Swarm ({6}{B}) with two creature cards in P0's
/// graveyard, one in P0's exile when `exiled`, and an opponent's creature card
/// in their graveyard (never counted). Pool: {B} + three colorless.
fn huskburster_cast_with(exiled: bool) -> bool {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let swarm = scenario
        .add_creature_to_hand_from_oracle(P0, "Huskburster Swarm", 6, 6, HUSKBURSTER_SWARM)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 6,
        })
        .id();
    scenario.add_creature_to_graveyard(P0, "Dead One", 1, 1);
    scenario.add_creature_to_graveyard(P0, "Dead Two", 1, 1);
    scenario.add_creature_to_graveyard(P1, "Their Dead", 1, 1);
    if exiled {
        scenario.add_creature_to_exile(P0, "Exiled One", 1, 1);
    }
    let mut state = scenario.build().state().clone();
    for (index, kind) in [
        ManaType::Black,
        ManaType::Colorless,
        ManaType::Colorless,
        ManaType::Colorless,
    ]
    .into_iter()
    .enumerate()
    {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(kind, ObjectId(95_000 + index as u64), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(swarm).try_resolve();
    runner.state().objects[&swarm].zone == Zone::Battlefield
}

#[test]
fn huskburster_swarm_counts_creature_cards_in_exile_and_graveyard() {
    // 2 in graveyard + 1 in exile: {6}{B} − 3 = {3}{B}, the whole pool.
    assert!(huskburster_cast_with(true));
    // Control: only the two in the graveyard (the opponent's card never
    // counts) leaves {4}{B}, one more than the pool.
    assert!(!huskburster_cast_with(false));
}

#[test]
fn huskburster_swarm_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Huskburster Swarm",
            &["Creature", "Elemental", "Insect"],
            HUSKBURSTER_SWARM
        ),
        Vec::<String>::new()
    );
}
