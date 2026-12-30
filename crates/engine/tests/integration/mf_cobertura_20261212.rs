//! Cartas da fila de cobertura do motor (rodada de 12/12/2026, 08h).
//!
//! - **Sting, the Glinting Dagger**: "Equipped creature has first strike as
//!   long as it's blocking or blocked by a Goblin or Orc." O gate ficava
//!   `Unrecognized`, que vale como sempre verdadeiro: a criatura equipada tinha
//!   iniciativa o tempo todo. Agora vira
//!   `StaticCondition::RecipientBlockingOrBlockedBy`, lido no par de bloqueio
//!   atual da criatura equipada, nos dois sentidos.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const STING: &str = "Equipped creature gets +1/+1 and has haste.\nAt the beginning of each combat, untap equipped creature.\nEquipped creature has first strike as long as it's blocking or blocked by a Goblin or Orc.\nEquip {2}";

const STING_FIRST_STRIKE: &str =
    "Equipped creature has first strike as long as it's blocking or blocked by a Goblin or Orc.";

/// Builds the Sting line as an Equipment attached to `host`.
fn equip_sting(runner: &mut GameRunner, sting: ObjectId, host: ObjectId) {
    {
        let obj = runner.state_mut().objects.get_mut(&sting).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.attached_to = Some(AttachTarget::Object(host));
    }
    evaluate_layers(runner.state_mut());
}

fn pass_to_blockers(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass priority into the declare-blockers step");
    }
}

/// P0 attacks with the Sting-equipped 3/3; P1 blocks with a 3/3 of `blocker_type`.
fn sting_attacks_into(blocker_type: &str) -> (Zone, Zone, bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Sting Bearer", 3, 3).id();
    let sting = scenario
        .add_artifact_from_oracle(P0, "Sting, the Glinting Dagger", STING_FIRST_STRIKE)
        .id();
    let blocker = scenario
        .add_creature(P1, "Blocker", 3, 3)
        .with_subtypes(vec![blocker_type])
        .id();
    let mut runner = scenario.build();
    equip_sting(&mut runner, sting, bear);

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("declare attackers");
    let before_blocks = runner.state().objects[&bear].has_keyword(&Keyword::FirstStrike);
    pass_to_blockers(&mut runner);
    runner
        .declare_blockers(&[(blocker, bear)])
        .expect("declare blockers");
    evaluate_layers(runner.state_mut());
    let after_blocks = runner.state().objects[&bear].has_keyword(&Keyword::FirstStrike);
    let outcome = runner.combat_damage();
    (
        outcome.zone_of(bear),
        outcome.zone_of(blocker),
        before_blocks,
        after_blocks,
    )
}

/// CR 509.1h + CR 702.7b: blocked by a Goblin, the equipped creature has first
/// strike and kills the 3/3 before it strikes back.
#[test]
fn sting_gives_first_strike_when_blocked_by_a_goblin() {
    let (bearer, blocker, before, after) = sting_attacks_into("Goblin");
    assert!(!before, "attacking, unblocked: no first strike yet");
    assert!(after, "blocked by a Goblin: first strike");
    assert_eq!(blocker, Zone::Graveyard);
    assert_eq!(
        bearer,
        Zone::Battlefield,
        "first strike kills the Goblin first"
    );
}

/// Control: blocked by a Human, no first strike — the two 3/3s trade. Before
/// the fix the gate was `Unrecognized` (always true): first strike always on.
#[test]
fn sting_gives_no_first_strike_against_a_human() {
    let (bearer, blocker, before, after) = sting_attacks_into("Human");
    assert!(!before);
    assert!(!after, "blocked by a Human: no first strike");
    assert_eq!(blocker, Zone::Graveyard);
    assert_eq!(bearer, Zone::Graveyard, "the two 3/3s trade");
}

/// CR 509.1g: the other orientation — the equipped creature BLOCKS an Orc.
#[test]
fn sting_gives_first_strike_when_blocking_an_orc() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let orc = scenario
        .add_creature(P0, "Orc Raider", 3, 3)
        .with_subtypes(vec!["Orc"])
        .id();
    let bearer = scenario.add_creature(P1, "Sting Bearer", 3, 3).id();
    let sting = scenario
        .add_artifact_from_oracle(P1, "Sting, the Glinting Dagger", STING_FIRST_STRIKE)
        .id();
    let mut runner = scenario.build();
    equip_sting(&mut runner, sting, bearer);
    assert!(
        !runner.state().objects[&bearer].has_keyword(&Keyword::FirstStrike),
        "out of combat: no first strike"
    );

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(orc, AttackTarget::Player(P1))])
        .expect("declare attackers");
    pass_to_blockers(&mut runner);
    runner
        .declare_blockers(&[(bearer, orc)])
        .expect("declare blockers");
    evaluate_layers(runner.state_mut());
    assert!(runner.state().objects[&bearer].has_keyword(&Keyword::FirstStrike));
    let outcome = runner.combat_damage();
    assert_eq!(outcome.zone_of(orc), Zone::Graveyard);
    assert_eq!(outcome.zone_of(bearer), Zone::Battlefield);
}

/// The Sting line no longer carries a coverage gap; the gate is the typed
/// recipient condition, not `Unrecognized`.
#[test]
fn sting_has_no_coverage_gap() {
    let face = face_with_keywords(
        "Sting, the Glinting Dagger",
        &["Equip"],
        &["Legendary", "Artifact"],
        STING,
    );
    assert_eq!(
        engine::game::coverage::card_face_gaps(&face),
        Vec::<String>::new()
    );
    let text = format!("{:?}", face.static_abilities);
    assert!(text.contains("RecipientBlockingOrBlockedBy"), "{text}");
    assert!(!text.contains("Unrecognized"), "{text}");
}

fn face_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Rodada de 12/12/2026, 13h (`card/mf-cobertura-20261212-16`).
//
// - **Emrakul, the World Anew**: "Madness—Pay six {C}." não era lido (virava
//   `Unimplemented`), e a carta descartada ia direto para o cemitério. Agora
//   o custo "pay <N> {S}" vira o custo de mana {C}{C}{C}{C}{C}{C} da Madness.
//   A proteção ("from spells and from permanents that were cast this turn")
//   segue lacuna.
// ---------------------------------------------------------------------------

const EMRAKUL_MADNESS: &str = "Madness\u{2014}Pay six {C}.";
const EMRAKUL_WORLD_ANEW: &str = "When you cast this spell, gain control of all creatures target player controls.\nFlying, protection from spells and from permanents that were cast this turn\nWhen Emrakul leaves the battlefield, sacrifice all creatures you control.\nMadness\u{2014}Pay six {C}.";

/// P0 discards Emrakul with `colorless` floating mana and takes the madness
/// offer whenever the engine lists it. Returns Emrakul's final zone and the
/// mana left in P0's pool.
fn discard_emrakul_with(colorless: usize) -> (Zone, u32) {
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaCost, ManaType, ManaUnit};

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let emrakul = scenario
        .add_creature_to_hand(P0, "Emrakul, the World Anew", 12, 12)
        .from_oracle_text(EMRAKUL_MADNESS)
        .with_mana_cost(ManaCost::generic(12))
        .id();
    let looting = scenario
        .add_spell_to_hand_from_oracle(P0, "Discard Spell", false, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    scenario.with_mana_pool(
        P0,
        (0..colorless)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    runner.cast(looting).commit();
    for _ in 0..40 {
        let zone = runner.state().objects[&emrakul].zone;
        let settled = runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. });
        if settled && matches!(zone, Zone::Battlefield | Zone::Graveyard) {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let madness = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .cloned();
        if let Some(cast) = madness {
            if runner.act(cast).is_ok() {
                continue;
            }
        }
        let next = if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            GameAction::PassPriority
        } else {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: false }))
                .cloned()
                .or_else(|| actions.first().cloned())
                .expect("a legal answer to the prompt")
        };
        runner.act(next).expect("answer the prompt");
    }
    (
        runner.state().objects[&emrakul].zone,
        runner.state().players[0].mana_pool.total() as u32,
    )
}

/// CR 702.35a: discarded with six colorless mana available, Emrakul is cast
/// for its madness cost and the six {C} are spent.
#[test]
fn emrakul_world_anew_is_cast_for_six_colorless_via_madness() {
    assert_eq!(discard_emrakul_with(6), (Zone::Battlefield, 0));
}

/// Control: with only five colorless mana the madness cost can't be paid, so
/// Emrakul ends in the graveyard and the mana stays in the pool.
#[test]
fn emrakul_world_anew_madness_needs_all_six_colorless() {
    assert_eq!(discard_emrakul_with(5), (Zone::Graveyard, 5));
}

/// The madness line is a keyword with the six-colorless cost, not an
/// `Unimplemented` spell ability; the protection quality stays a known gap.
#[test]
fn emrakul_world_anew_madness_line_is_read() {
    use engine::types::mana::{ManaCost, ManaCostShard};

    let face = face_with_keywords(
        "Emrakul, the World Anew",
        &["Flying", "Madness", "Protection"],
        &["Legendary", "Creature"],
        EMRAKUL_WORLD_ANEW,
    );
    assert!(face.keywords.contains(&Keyword::Madness(
        engine::types::ability::AbilityCost::Mana {
            cost: ManaCost::Cost {
                shards: vec![ManaCostShard::Colorless; 6],
                generic: 0,
            },
        }
    )));
    assert!(
        !format!("{:?}", face.abilities).contains("Unimplemented"),
        "{:?}",
        face.abilities
    );
    assert_eq!(
        engine::game::coverage::card_face_gaps(&face),
        vec!["ResolverFeature:structural:inert_protection_quality_grant".to_string()]
    );
}
