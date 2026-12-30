//! Cartas da fila de cobertura do motor (rodada das 10h UTC de 15/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::game_object::MergeKind;
use engine::game::merge::MergeSide;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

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

fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..24 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // "Up to N" card choices: take as many as allowed.
        let widest = actions
            .iter()
            .filter_map(|a| match a {
                GameAction::SelectCards { cards } => Some((cards.len(), a.clone())),
                _ => None,
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, a)| a);
        let Some(action) = widest.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn fund(runner: &mut GameRunner, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
}

/// Casts `mutator` for its mutate cost onto `host`, puts it on top and resolves
/// everything (the "whenever this creature mutates" trigger included).
fn mutate_onto(runner: &mut GameRunner, mutator: ObjectId, host: ObjectId, mana: ManaType) {
    fund(runner, mana, 6);
    runner
        .cast(mutator)
        .alternative_cast(AlternativeCastDecision::Alternative)
        .target_object(host)
        .commit();
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::MutateMergeChoice { .. } => {
                runner
                    .act(GameAction::ChooseMutateMergeSide {
                        side: MergeSide::Top,
                    })
                    .expect("mutate on top");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    answer_prompts(runner);
}

// ---------------------------------------------------------------------------
// Mutar — "where X is the number of times this creature has mutated"
// (CR 702.140 + CR 730.2). Huntmaster Liger, Insatiable Hemophage, Auspicious
// Starrix e Archipelagore.
// ---------------------------------------------------------------------------

const LIGER: &str = "Mutate {2}{W} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, other creatures you control get +X/+X until end of turn, where X is the number of times this creature has mutated.";
const HEMOPHAGE: &str = "Mutate {2}{B} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nDeathtouch\nWhenever this creature mutates, each opponent loses X life and you gain X life, where X is the number of times this creature has mutated.";
const STARRIX: &str = "Mutate {5}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, exile cards from the top of your library until you exile X permanent cards, where X is the number of times this creature has mutated. Put those permanent cards onto the battlefield.";
const ARCHIPELAGORE: &str = "Mutate {5}{U} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nWhenever this creature mutates, tap up to X target creatures, where X is the number of times this creature has mutated. Those creatures don't untap during their controller's next untap step.";

#[test]
fn mutate_count_cards_have_no_coverage_gaps() {
    for (name, oracle, sub) in [
        ("Huntmaster Liger", LIGER, "Cat"),
        ("Insatiable Hemophage", HEMOPHAGE, "Nightmare"),
        ("Auspicious Starrix", STARRIX, "Elemental"),
        ("Archipelagore", ARCHIPELAGORE, "Leviathan"),
    ] {
        let gaps = gaps_with_subtypes(name, &["Mutate"], &["Creature"], &[sub], oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

fn liger_board() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario
        .add_creature(P0, "Host Beast", 2, 2)
        .with_subtypes(vec!["Beast"])
        .id();
    let other = scenario
        .add_creature(P0, "Other Beast", 1, 1)
        .with_subtypes(vec!["Beast"])
        .id();
    let liger = scenario
        .add_creature_to_hand_from_oracle(P0, "Huntmaster Liger", 3, 4, LIGER)
        .from_oracle_text_with_keywords(&["Mutate"], LIGER)
        .with_subtypes(vec!["Cat"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 3,
        })
        .id();
    let hemo = scenario
        .add_creature_to_hand_from_oracle(P0, "Insatiable Hemophage", 3, 3, HEMOPHAGE)
        .from_oracle_text_with_keywords(&["Mutate"], HEMOPHAGE)
        .with_subtypes(vec!["Nightmare"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 3,
        })
        .id();
    (scenario.build(), host, other, liger, hemo)
}

/// Primeira mutação: X = 1, a outra criatura ganha +1/+1.
#[test]
fn huntmaster_liger_first_mutation_gives_plus_one() {
    let (mut runner, host, other, liger, _) = liger_board();
    mutate_onto(&mut runner, liger, host, ManaType::White);
    let pile = &runner.state().objects[&host];
    assert_eq!(pile.merge_kind, Some(MergeKind::Mutate), "reach guard");
    assert_eq!(pile.merged_components.len(), 2, "reach guard: two cards");
    assert_eq!(power_of(&runner, other), 2, "1/1 + X(1) = 2");
}

/// Segunda mutação sobre a mesma pilha: X = 2 no gatilho dela (o Hemophage
/// conta as duas), e o Liger por baixo dispara de novo com X = 2.
#[test]
fn second_mutation_counts_two() {
    let (mut runner, host, other, liger, hemo) = liger_board();
    mutate_onto(&mut runner, liger, host, ManaType::White);
    assert_eq!(power_of(&runner, other), 2, "reach guard: first mutation");
    let life_before = runner.state().players[1].life;
    mutate_onto(&mut runner, hemo, host, ManaType::Black);
    assert_eq!(
        runner.state().objects[&host].merged_components.len(),
        3,
        "reach guard: three cards"
    );
    assert_eq!(
        runner.state().players[1].life,
        life_before - 2,
        "Hemophage: the pile has mutated twice"
    );
    assert_eq!(power_of(&runner, other), 4, "1/1 + 1 (first) + 2 (second)");
}

/// Controle: o Liger conjurado normalmente não muta e não dá bônus a ninguém.
#[test]
fn huntmaster_liger_cast_normally_does_not_trigger() {
    let (mut runner, _host, other, liger, _) = liger_board();
    fund(&mut runner, ManaType::White, 4);
    runner
        .cast(liger)
        .alternative_cast(AlternativeCastDecision::Normal)
        .resolve();
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, liger), Zone::Battlefield);
    assert_eq!(power_of(&runner, other), 1, "no mutation, no bonus");
}

// ---------------------------------------------------------------------------
// "Beam me up {cost}" — flashback cujo custo também devolve uma criatura sua à
// mão (Transporter Malfunction, Federation Resupply, There's Coffee in that
// Nebula, Pattern Buffer Preservation).
// ---------------------------------------------------------------------------

const TRANSPORTER: &str = "Transporter Malfunction deals 3 damage to any target.\nBeam me up {3}{R}{R}{R} (You may cast this card from your graveyard for {3}{R}{R}{R} if you also return a creature you control to its owner's hand. Then exile this spell.)";
const RESUPPLY: &str = "Search your library for an Aura, Equipment, or Spacecraft card, reveal it, put it into your hand, then shuffle.\nBeam me up {3}{W} (You may cast this card from your graveyard for {3}{W} if you also return a creature you control to its owner's hand. Then exile this spell.)";
const COFFEE: &str = "Look at the top five cards of your library. You may reveal a Plains card or nonland permanent card with mana value 3 or less from among them and put it into your hand. Put the rest on the bottom in a random order.\nBeam me up {2}{W} (You may cast this card from your graveyard for {2}{W} if you also return a creature you control to its owner's hand. Then exile this spell.)";
const PATTERN: &str = "Look at the top two cards of your library. Put one of them into your hand and the other into your graveyard.\nBeam me up {1}{B} (You may cast this card from your graveyard for {1}{B} if you also return a creature you control to its owner's hand. Then exile this spell.)";

#[test]
fn beam_me_up_cards_have_no_coverage_gaps() {
    for (name, oracle, ty) in [
        ("Transporter Malfunction", TRANSPORTER, "Instant"),
        ("Federation Resupply", RESUPPLY, "Sorcery"),
        ("There's Coffee in that Nebula", COFFEE, "Sorcery"),
        ("Pattern Buffer Preservation", PATTERN, "Instant"),
    ] {
        let gaps = gaps_with_subtypes(name, &[], &[ty], &[], oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

fn transporter_in_graveyard(with_creature: bool) -> (GameRunner, ObjectId, Option<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_graveyard(P0, "Transporter Malfunction", true)
        .from_oracle_text(TRANSPORTER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let creature = with_creature.then(|| scenario.add_creature(P0, "Crewman", 1, 1).id());
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Red, 6);
    (runner, spell, creature)
}

/// Do cemitério: paga {3}{R}{R}{R}, devolve a criatura à mão, causa 3 de dano
/// e vai para o exílio.
#[test]
fn transporter_malfunction_beams_from_graveyard() {
    let (mut runner, spell, creature) = transporter_in_graveyard(true);
    let creature = creature.unwrap();
    let life = runner.state().players[1].life;
    runner
        .cast(spell)
        .target_player(P1)
        .pay_cost_with(&[creature])
        .resolve();
    answer_prompts(&mut runner);
    assert_eq!(runner.state().players[1].life, life - 3, "3 damage");
    assert_eq!(
        zone_of(&runner, creature),
        Zone::Hand,
        "the creature was returned"
    );
    assert_eq!(
        zone_of(&runner, spell),
        Zone::Exile,
        "then exile this spell"
    );
}

/// Controle: sem criatura para devolver, não dá para conjurar do cemitério.
#[test]
fn transporter_malfunction_needs_a_creature_to_return() {
    let (runner, spell, _) = transporter_in_graveyard(false);
    let actions = engine::ai_support::legal_actions(runner.state());
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell)),
        "no creature to return: no beam me up cast, got {actions:?}"
    );
}

// ---------------------------------------------------------------------------
// Unnatural Aggression — "If the creature an opponent controls would die this
// turn, exile it instead." (CR 608.2c: o sujeito definido nomeia o 2º alvo.)
// ---------------------------------------------------------------------------

const UNNATURAL_AGGRESSION: &str = "Devoid (This card has no color.)\nTarget creature you control fights target creature an opponent controls. If the creature an opponent controls would die this turn, exile it instead.";

#[test]
fn unnatural_aggression_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Unnatural Aggression",
        &["Devoid"],
        &["Instant"],
        &[],
        UNNATURAL_AGGRESSION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn aggression(mine: (i32, i32), theirs: (i32, i32)) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Unnatural Aggression", true, UNNATURAL_AGGRESSION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 2,
        })
        .id();
    let my = scenario.add_creature(P0, "My Bear", mine.0, mine.1).id();
    let their = scenario
        .add_creature(P1, "Their Bear", theirs.0, theirs.1)
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Green, 3);
    runner
        .cast(spell)
        .target_object(my)
        .target_object(their)
        .resolve();
    answer_prompts(&mut runner);
    (runner, my, their)
}

/// As duas morrem na luta: a do oponente vai para o exílio, a sua para o
/// cemitério.
#[test]
fn unnatural_aggression_exiles_only_the_opponents_creature() {
    let (runner, my, their) = aggression((3, 3), (3, 3));
    assert_eq!(
        zone_of(&runner, their),
        Zone::Exile,
        "opponent's creature is exiled"
    );
    assert_eq!(zone_of(&runner, my), Zone::Graveyard, "yours dies normally");
}

/// Controle: só a sua morre — e vai para o cemitério, não para o exílio.
#[test]
fn unnatural_aggression_leaves_your_creature_to_the_graveyard() {
    let (runner, my, their) = aggression((1, 1), (5, 5));
    assert_eq!(zone_of(&runner, my), Zone::Graveyard);
    assert_eq!(zone_of(&runner, their), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Deathforge Shaman — "deals damage to target player or planeswalker equal to
// twice the number of times it was kicked" (CR 702.33c).
// ---------------------------------------------------------------------------

const DEATHFORGE: &str = "Multikicker {R} (You may pay an additional {R} any number of times as you cast this spell.)\nWhen this creature enters, it deals damage to target player or planeswalker equal to twice the number of times it was kicked.";

#[test]
fn deathforge_shaman_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Deathforge Shaman",
        &["Multikicker:{R}"],
        &["Creature"],
        &["Ogre", "Shaman"],
        DEATHFORGE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Life lost by both players together after Deathforge Shaman enters kicked
/// `kicks` times (the target is whichever player the first legal answer picks).
fn deathforge_damage(kicks: u32) -> i32 {
    use engine::types::ability::{AbilityCost, AdditionalCost, AdditionalCostRepeatability};
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let shaman = scenario
        .add_creature_to_hand_from_oracle(P0, "Deathforge Shaman", 4, 3, DEATHFORGE)
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Red],
        })
        .with_additional_cost(AdditionalCost::Kicker {
            costs: vec![AbilityCost::Mana {
                cost: ManaCost::Cost {
                    generic: 0,
                    shards: vec![ManaCostShard::Red],
                },
            }],
            repeatability: AdditionalCostRepeatability::Repeatable,
        })
        .id();
    for _ in 0..9 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    let mut runner = scenario.build();
    let before = runner.state().players[0].life + runner.state().players[1].life;
    let card = runner.state().objects[&shaman].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: shaman,
            card_id: card,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    let mut paid = 0u32;
    while let WaitingFor::OptionalCostChoice { .. } = &runner.state().waiting_for {
        let pay = paid < kicks;
        runner
            .act(GameAction::DecideOptionalCost {
                index: if pay { 0 } else { 1 },
            })
            .expect("multikicker");
        if pay {
            paid += 1;
        } else {
            break;
        }
    }
    assert_eq!(paid, kicks, "reach guard: kicked {kicks} times");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, shaman), Zone::Battlefield, "reach guard");
    before - (runner.state().players[0].life + runner.state().players[1].life)
}

#[test]
fn deathforge_shaman_kicked_twice_deals_four() {
    assert_eq!(deathforge_damage(2), 4);
}

/// Controle: sem kicker, 0 de dano.
#[test]
fn deathforge_shaman_unkicked_deals_nothing() {
    assert_eq!(deathforge_damage(0), 0);
}

// ---------------------------------------------------------------------------
// Garruk Relentless — "When Garruk Relentless has two or fewer loyalty
// counters on him, transform him." (CR 603.8, gatilho de estado)
// ---------------------------------------------------------------------------

const GARRUK: &str = "When Garruk Relentless has two or fewer loyalty counters on him, transform him.\n[0]: Garruk Relentless deals 3 damage to target creature. That creature deals damage equal to its power to him.\n[0]: Create a 2/2 green Wolf creature token.";

#[test]
fn garruk_relentless_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Garruk Relentless",
        &[],
        &["Legendary", "Planeswalker"],
        &["Garruk"],
        GARRUK,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn veil_cursed() -> engine::game::game_object::BackFaceData {
    use engine::types::card_type::{CardType, Supertype};
    engine::game::game_object::BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Garruk, the Veil-Cursed".to_string(),
        power: None,
        toughness: None,
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![Supertype::Legendary],
            core_types: vec![CoreType::Planeswalker],
            subtypes: vec!["Garruk".to_string()],
        },
        mana_cost: ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: None,
        parse_warnings: vec![],
    }
}

/// Garruk em campo com `loyalty` marcadores; devolve se ele transformou depois
/// de a mesa assentar.
fn garruk_transforms_at(loyalty: u32) -> bool {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let garruk = scenario
        .add_planeswalker_from_oracle(P0, "Garruk Relentless", "Garruk", 3, GARRUK)
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&garruk).unwrap();
        obj.back_face = Some(veil_cursed());
        obj.counters.insert(CounterType::Loyalty, loyalty);
        obj.loyalty = Some(loyalty);
    }
    // Uma jogada qualquer para a mesa conferir os gatilhos de estado.
    runner.act(GameAction::PassPriority).expect("pass");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, garruk), Zone::Battlefield, "reach guard");
    runner.state().objects[&garruk].transformed
}

#[test]
fn garruk_relentless_transforms_at_two_loyalty() {
    assert!(garruk_transforms_at(2));
}

/// Controle: com 3 marcadores ele não transforma.
#[test]
fn garruk_relentless_stays_at_three_loyalty() {
    assert!(!garruk_transforms_at(3));
}

// ---------------------------------------------------------------------------
// Scout's Warning — "The next creature card you play this turn can be played
// as though it had flash." (CR 601.2f)
// ---------------------------------------------------------------------------

const SCOUTS_WARNING: &str =
    "The next creature card you play this turn can be played as though it had flash.\nDraw a card.";

#[test]
fn scouts_warning_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Scout's Warning", &[], &["Instant"], &[], SCOUTS_WARNING);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

/// Na manutenção, com duas criaturas {1}{G} na mão e mana para tudo.
/// Devolve (runner, warning, [criatura1, criatura2]).
fn scouts_board() -> (GameRunner, ObjectId, [ObjectId; 2]) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    let warning = scenario
        .add_spell_to_hand_from_oracle(P0, "Scout's Warning", true, SCOUTS_WARNING)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let bear = |scenario: &mut GameScenario, name: &str| {
        scenario
            .add_creature_to_hand_from_oracle(P0, name, 2, 2, "")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Green],
                generic: 1,
            })
            .id()
    };
    let bears = [bear(&mut scenario, "Bear A"), bear(&mut scenario, "Bear B")];
    scenario.with_library_top(P0, &["Library A", "Library B"]);
    let mut mana = vec![ManaUnit::new(ManaType::Green, ObjectId(9_900), false, vec![]); 6];
    mana.push(ManaUnit::new(
        ManaType::White,
        ObjectId(9_901),
        false,
        vec![],
    ));
    scenario.with_mana_pool(P0, mana);
    (scenario.build(), warning, bears)
}

#[test]
fn scouts_warning_lets_the_next_creature_be_cast_at_instant_speed() {
    let (mut runner, warning, bears) = scouts_board();
    assert!(
        try_cast(&mut runner, warning),
        "Scout's Warning is an instant"
    );
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().phase, Phase::Upkeep);
    assert!(try_cast(&mut runner, bears[0]), "next creature has flash");
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, bears[0]), Zone::Battlefield);
    assert!(
        !try_cast(&mut runner, bears[1]),
        "only the NEXT creature card gets flash"
    );
}

/// Controle: sem Scout's Warning a criatura não sai na manutenção.
#[test]
fn creature_without_scouts_warning_waits_for_sorcery_timing() {
    let (mut runner, _warning, bears) = scouts_board();
    assert!(!try_cast(&mut runner, bears[0]));
}

// ---------------------------------------------------------------------------
// Old Man Willow — "Whenever Old Man Willow attacks, you may sacrifice another
// creature or a token. When you do, target creature an opponent controls gets
// -2/-2 until end of turn." (CR 701.21a)
// ---------------------------------------------------------------------------

const OLD_MAN_WILLOW: &str = "Old Man Willow's power and toughness are each equal to the number of lands you control.\nWhenever Old Man Willow attacks, you may sacrifice another creature or a token. When you do, target creature an opponent controls gets -2/-2 until end of turn.";

#[test]
fn old_man_willow_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Old Man Willow",
        &[],
        &["Legendary", "Creature"],
        &["Treefolk"],
        OLD_MAN_WILLOW,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Willow ataca; com `treasure` o jogador tem uma ficha de artefato (nenhuma
/// outra criatura). Devolve (willow, ficha, criatura do oponente) depois de
/// tudo resolver.
fn willow_attack(treasure: bool) -> (GameRunner, ObjectId, Option<ObjectId>, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let willow = scenario
        .add_creature_from_oracle(P0, "Old Man Willow", 0, 0, OLD_MAN_WILLOW)
        .id();
    for i in 0..3 {
        scenario.add_land(P0, &format!("Forest {i}"));
    }
    let token = treasure.then(|| scenario.add_artifact_from_oracle(P0, "Treasure", "").id());
    let foe = scenario.add_creature(P1, "Foe", 2, 2).id();
    let mut runner = scenario.build();
    if let Some(token) = token {
        runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    }
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(willow, engine::game::combat::AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("Willow attacks");
    for _ in 0..24 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // Aceita o "você pode" do gatilho; o resto, a primeira opção.
        let accept = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
            .cloned();
        let Some(action) = accept.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer");
    }
    (runner, willow, token, foe)
}

#[test]
fn old_man_willow_sacrifices_a_noncreature_token() {
    let (runner, willow, token, foe) = willow_attack(true);
    // CR 111.7: a ficha sacrificada deixa de existir.
    assert!(
        runner
            .state()
            .objects
            .get(&token.unwrap())
            .is_none_or(|o| o.zone != Zone::Battlefield),
        "Treasure sacrificed"
    );
    assert_eq!(zone_of(&runner, willow), Zone::Battlefield);
    assert_eq!(zone_of(&runner, foe), Zone::Graveyard, "2/2 gets -2/-2");
}

/// Controle: sem outra criatura nem ficha, nada é sacrificado (o Willow não se
/// sacrifica) e a criatura do oponente fica.
#[test]
fn old_man_willow_without_fodder_sacrifices_nothing() {
    let (runner, willow, _token, foe) = willow_attack(false);
    assert_eq!(zone_of(&runner, willow), Zone::Battlefield);
    assert_eq!(zone_of(&runner, foe), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Teferi's Moat — "Creatures of the chosen color without flying can't attack
// you." (CR 508.1c + CR 105.4)
// ---------------------------------------------------------------------------

const TEFERIS_MOAT: &str = "As this enchantment enters, choose a color.\nCreatures of the chosen color without flying can't attack you.";

#[test]
fn teferis_moat_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Teferi's Moat", &[], &["Enchantment"], &[], TEFERIS_MOAT);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 tem o Moat com verde escolhido. P0 tenta atacar com `attacker`
/// (cor `color`, com ou sem voar). Devolve se a declaração foi aceita.
fn moat_allows_attack(color: engine::types::mana::ManaColor, flying: bool) -> bool {
    use engine::types::ability::ChosenAttribute;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let moat = scenario
        .add_enchantment_from_oracle(P1, "Teferi's Moat", TEFERIS_MOAT)
        .id();
    let text = if flying { "Flying" } else { "" };
    let mut builder = scenario.add_creature_from_oracle(P0, "Attacker", 2, 2, text);
    builder.with_color(vec![color]);
    let attacker = builder.id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&moat)
        .unwrap()
        .chosen_attributes
        .push(ChosenAttribute::Color(ManaColor::Green));
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        if runner.act(GameAction::PassPriority).is_err() {
            break;
        }
    }
    if !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        // Sem atacante válido o motor pula a declaração.
        return false;
    }
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(attacker, engine::game::combat::AttackTarget::Player(P1))],
            bands: vec![],
        })
        .is_ok()
}

#[test]
fn teferis_moat_stops_ground_creatures_of_the_chosen_color() {
    use engine::types::mana::ManaColor;
    assert!(!moat_allows_attack(ManaColor::Green, false));
}

/// Controle: outra cor, ou a mesma cor com voar, ataca normalmente.
#[test]
fn teferis_moat_lets_other_colors_and_fliers_attack() {
    use engine::types::mana::ManaColor;
    assert!(moat_allows_attack(ManaColor::Red, false));
    assert!(moat_allows_attack(ManaColor::Green, true));
}

// ---------------------------------------------------------------------------
// Cheering Fanatic — "Whenever this creature attacks, choose a card name.
// Spells with the chosen name cost {1} less to cast this turn." (CR 601.2f)
// ---------------------------------------------------------------------------

const CHEERING_FANATIC: &str = "Whenever this creature attacks, choose a card name. Spells with the chosen name cost {1} less to cast this turn.";

#[test]
fn cheering_fanatic_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Cheering Fanatic",
        &[],
        &["Creature"],
        &["Goblin"],
        CHEERING_FANATIC,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// O Fanático ataca e o jogador nomeia `named`. Depois, com só {R} na reserva,
/// tenta conjurar "Spark" ({1}{R}, instantânea). Devolve se conseguiu.
fn fanatic_then_cast_spark(named: &str) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let fanatic = scenario
        .add_creature_from_oracle(P0, "Cheering Fanatic", 2, 2, CHEERING_FANATIC)
        .id();
    let spark = scenario
        .add_spell_to_hand_from_oracle(P0, "Spark", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let mut runner = scenario.build();
    // CR 201.4: o domínio de "nomeie uma carta" é a referência de cartas.
    runner.state_mut().all_card_names =
        vec!["Spark".to_string(), "Lightning Bolt".to_string()].into();
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(fanatic, engine::game::combat::AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("Fanatic attacks");
    for _ in 0..16 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
            continue;
        }
        assert!(
            matches!(waiting, WaitingFor::NamedChoice { .. }),
            "{waiting:?}"
        );
        runner
            .act(GameAction::ChooseOption {
                choice: named.to_string(),
            })
            .expect("name a card");
    }
    fund(&mut runner, ManaType::Red, 1);
    try_cast(&mut runner, spark)
}

#[test]
fn cheering_fanatic_reduces_the_named_spell() {
    assert!(fanatic_then_cast_spark("Spark"));
}

/// Controle: nomeada outra carta, a mágica custa o preço cheio e não sai com {R}.
#[test]
fn cheering_fanatic_does_not_reduce_other_names() {
    assert!(!fanatic_then_cast_spark("Lightning Bolt"));
}

// ---------------------------------------------------------------------------
// Thassa's Intervention — "Counter target spell unless its controller pays
// twice {X}." (CR 107.3a + CR 118.12)
// ---------------------------------------------------------------------------

const THASSAS_INTERVENTION: &str = "Choose one —\n• Look at the top X cards of your library. Put up to two of them into your hand and the rest on the bottom of your library in a random order.\n• Counter target spell unless its controller pays twice {X}.";

#[test]
fn thassas_intervention_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Thassa's Intervention",
        &[],
        &["Instant"],
        &[],
        THASSAS_INTERVENTION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura um 2/2; P1 responde com o modo de anular de Thassa's
/// Intervention com `x`. Devolve o runner na pergunta de pagamento e a mágica.
fn thassa_at_bear(x: u32) -> (GameRunner, ObjectId) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario
        .add_creature_to_hand(P0, "Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    for _ in 0..6 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let thassa = scenario
        .add_spell_to_hand_from_oracle(P1, "Thassa's Intervention", true, THASSAS_INTERVENTION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::X],
            generic: 0,
        })
        .id();
    for _ in 0..6 {
        scenario.add_basic_land(P1, ManaColor::Blue);
    }
    let mut runner = scenario.build();
    runner.cast(bear).commit();
    let bear_spell = runner.state().stack.back().expect("bear spell").id;
    engine::game::engine::apply_as_current_for_simulation(
        runner.state_mut(),
        GameAction::PassPriority,
    )
    .expect("P0 passes");
    runner
        .cast(thassa)
        .modes(&[1])
        .x(x)
        .target_object(bear_spell)
        .commit();
    runner.resolve_top();
    (runner, bear_spell)
}

fn unless_generic(runner: &GameRunner) -> Option<engine::types::ability::AbilityCost> {
    match &runner.state().waiting_for {
        WaitingFor::UnlessPayment { player, cost, .. } if *player == P0 => Some(cost.clone()),
        _ => None,
    }
}

#[test]
fn thassas_intervention_asks_for_twice_x() {
    use engine::types::ability::AbilityCost;
    let (mut runner, bear) = thassa_at_bear(2);
    assert_eq!(
        unless_generic(&runner),
        Some(AbilityCost::Mana {
            cost: ManaCost::generic(4)
        }),
        "X = 2 asks for {{4}}: {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    assert_eq!(zone_of(&runner, bear), Zone::Graveyard, "countered");
}

/// Controle: com X = 1 o preço é {2}; pagando, a mágica fica.
#[test]
fn thassas_intervention_paid_lets_the_spell_resolve() {
    use engine::types::ability::AbilityCost;
    let (mut runner, bear) = thassa_at_bear(1);
    assert_eq!(
        unless_generic(&runner),
        Some(AbilityCost::Mana {
            cost: ManaCost::generic(2)
        })
    );
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("pay");
    assert_eq!(zone_of(&runner, bear), Zone::Stack);
}

// ---------------------------------------------------------------------------
// Repulsive Mutation — "Then counter up to one target spell unless its
// controller pays mana equal to the greatest power among creatures you
// control." (CR 118.12)
// ---------------------------------------------------------------------------

const REPULSIVE_MUTATION: &str = "Put X +1/+1 counters on target creature you control. Then counter up to one target spell unless its controller pays mana equal to the greatest power among creatures you control.";

#[test]
fn repulsive_mutation_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Repulsive Mutation",
        &[],
        &["Instant"],
        &[],
        REPULSIVE_MUTATION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura um 2/2; P1 (com uma criatura 2/2) responde com Repulsive
/// Mutation X = 1 mirando a própria criatura e, se `at_spell`, a mágica.
fn mutation_at_bear(at_spell: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario
        .add_creature_to_hand(P0, "Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    for _ in 0..6 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let mine = scenario.add_creature(P1, "Mutant", 2, 2).id();
    let mutation = scenario
        .add_spell_to_hand_from_oracle(P1, "Repulsive Mutation", true, REPULSIVE_MUTATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Green, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    for color in [ManaColor::Green, ManaColor::Blue, ManaColor::Blue] {
        scenario.add_basic_land(P1, color);
    }
    let mut runner = scenario.build();
    runner.cast(bear).commit();
    let bear_spell = runner.state().stack.back().expect("bear spell").id;
    engine::game::engine::apply_as_current_for_simulation(
        runner.state_mut(),
        GameAction::PassPriority,
    )
    .expect("P0 passes");
    let targets: Vec<ObjectId> = if at_spell {
        vec![mine, bear_spell]
    } else {
        vec![mine]
    };
    runner.cast(mutation).x(1).target_objects(&targets).commit();
    runner.resolve_top();
    (runner, bear_spell, mine)
}

#[test]
fn repulsive_mutation_asks_for_the_greatest_power() {
    use engine::types::ability::AbilityCost;
    let (mut runner, bear, mine) = mutation_at_bear(true);
    assert_eq!(power_of(&runner, mine), 3, "X = 1 counter first");
    assert_eq!(
        unless_generic(&runner),
        Some(AbilityCost::Mana {
            cost: ManaCost::generic(3)
        }),
        "greatest power is 3: {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("decline");
    assert_eq!(zone_of(&runner, bear), Zone::Graveyard, "countered");
}

/// Controle: pagando os {3}, a mágica fica na pilha.
#[test]
fn repulsive_mutation_paid_lets_the_spell_resolve() {
    let (mut runner, bear, mine) = mutation_at_bear(true);
    assert_eq!(power_of(&runner, mine), 3);
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("pay");
    assert_eq!(zone_of(&runner, bear), Zone::Stack);
}

// ---------------------------------------------------------------------------
// Hammerheim — "{T}: Target creature loses all landwalk abilities until end of
// turn." (CR 702.14a)
// ---------------------------------------------------------------------------

const HAMMERHEIM: &str =
    "{T}: Add {R}.\n{T}: Target creature loses all landwalk abilities until end of turn.";

#[test]
fn hammerheim_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Hammerheim", &[], &["Legendary", "Land"], &[], HAMMERHEIM);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn hammerheim_strips_every_landwalk_from_the_target() {
    use engine::types::keywords::{Keyword, KeywordKind};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let hammerheim = scenario
        .add_land_from_oracle(P0, "Hammerheim", HAMMERHEIM)
        .id();
    let walker = scenario
        .add_creature_from_oracle(P1, "Bog Walker", 2, 2, "Swampwalk\nIslandwalk\nFlying")
        .id();
    let other = scenario
        .add_creature_from_oracle(P1, "Other Walker", 2, 2, "Swampwalk")
        .id();
    let mut runner = scenario.build();
    let has_landwalk = |runner: &GameRunner, id| {
        runner.state().objects[&id].has_keyword_kind(KeywordKind::Landwalk)
    };
    assert!(has_landwalk(&runner, walker), "reach guard");
    runner
        .activate(hammerheim, 1)
        .target_object(walker)
        .resolve();
    assert!(!has_landwalk(&runner, walker), "every landwalk is gone");
    assert!(
        runner.state().objects[&walker].has_keyword(&Keyword::Flying),
        "other keywords stay"
    );
    // Controle: a outra criatura, que não foi alvo, segue com a dela.
    assert!(has_landwalk(&runner, other));
}
