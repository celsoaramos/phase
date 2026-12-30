//! Cartas da fila de cobertura do motor (rodada agendada das 11h UTC de
//! 16/12/2026). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

// ---------------------------------------------------------------------------
// Cartas que a triagem achou jogando no motor publicado: teste que as joga.
// ---------------------------------------------------------------------------

const DREDGE_THE_MIRE: &str = "Each opponent chooses a creature card in their graveyard. Put those cards onto the battlefield under your control.";

#[test]
fn dredge_the_mire_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Dredge the Mire", &[], &["Sorcery"], &[], DREDGE_THE_MIRE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Dredge the Mire; P1 tem no cemitério uma criatura (ou só um
/// terreno). Devolve (zona e controlador da carta de P1).
fn dredge_the_mire(creature: bool) -> (Zone, engine::types::player::PlayerId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let card = if creature {
        scenario
            .add_creature_to_graveyard(P1, "Buried Bear", 2, 2)
            .id()
    } else {
        scenario.add_land_to_graveyard(P1, "Buried Land").id()
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Dredge the Mire", false, DREDGE_THE_MIRE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .try_resolve()
        .expect("resolve Dredge the Mire");
    answer_prompts(&mut runner);
    let obj = &runner.state().objects[&card];
    (obj.zone, obj.controller)
}

#[test]
fn dredge_the_mire_steals_the_opponents_creature_card() {
    assert_eq!(dredge_the_mire(true), (Zone::Battlefield, P0));
}

#[test]
fn dredge_the_mire_leaves_a_noncreature_card_in_the_graveyard() {
    assert_eq!(dredge_the_mire(false), (Zone::Graveyard, P1));
}

const EXTERMINATE: &str = "Replicate—Tap an untapped Dalek you control. (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)\nDestroy target creature. Its controller loses 3 life.";

#[test]
fn exterminate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Exterminate!",
        &["Replicate"],
        &["Sorcery"],
        &[],
        EXTERMINATE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Exterminate! numa criatura de `owner`. Devolve (zona da criatura,
/// vida de P0, vida de P1).
fn exterminate(owner: engine::types::player::PlayerId) -> (Zone, i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(owner, "Exterminated", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Exterminate!", false, EXTERMINATE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .target_object(victim)
        .try_resolve()
        .expect("resolve Exterminate!");
    answer_prompts(&mut runner);
    (zone_of(&runner, victim), runner.life(P0), runner.life(P1))
}

#[test]
fn exterminate_destroys_and_its_controller_loses_three() {
    assert_eq!(exterminate(P1), (Zone::Graveyard, 20, 17));
}

#[test]
fn exterminate_on_own_creature_makes_the_caster_lose_life() {
    assert_eq!(exterminate(P0), (Zone::Graveyard, 17, 20));
}

const REITERATING_BOLT: &str = "Replicate—Pay {E}{E}{E}. (When you cast this spell, copy it for each time you paid its replicate cost. You may choose new targets for the copies.)\nReiterating Bolt deals 3 damage to target creature or planeswalker.";

#[test]
fn reiterating_bolt_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Reiterating Bolt",
        &["Replicate"],
        &["Sorcery"],
        &[],
        REITERATING_BOLT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn reiterating_bolt(toughness: i32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Bolted", 1, toughness).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Reiterating Bolt", false, REITERATING_BOLT)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .target_object(victim)
        .try_resolve()
        .expect("resolve Reiterating Bolt");
    answer_prompts(&mut runner);
    zone_of(&runner, victim)
}

#[test]
fn reiterating_bolt_kills_a_three_toughness_creature() {
    assert_eq!(reiterating_bolt(3), Zone::Graveyard);
}

#[test]
fn reiterating_bolt_does_not_kill_a_four_toughness_creature() {
    assert_eq!(reiterating_bolt(4), Zone::Battlefield);
}

const CALL_FOR_AID: &str = "Gain control of all creatures target opponent controls until end of turn. Untap those creatures. They gain haste until end of turn. You can't attack that player this turn. You can't sacrifice those creatures this turn.";

#[test]
fn call_for_aid_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Call for Aid", &[], &["Sorcery"], &[], CALL_FOR_AID);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn call_for_aid_takes_and_untaps_the_opponents_creatures_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let theirs = scenario.add_creature(P1, "Borrowed", 2, 2).id();
    let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Call for Aid", false, CALL_FOR_AID)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&theirs).unwrap().tapped = true;
    runner
        .cast(spell)
        .target_player(P1)
        .try_resolve()
        .expect("resolve Call for Aid");
    answer_prompts(&mut runner);
    let state = runner.state();
    assert_eq!(state.objects[&theirs].controller, P0);
    assert!(!state.objects[&theirs].tapped, "untapped");
    assert!(state.objects[&theirs].has_keyword(&Keyword::Haste));
    // Controle: a minha criatura não ganha ímpeto nem muda de dono.
    assert_eq!(state.objects[&mine].controller, P0);
    assert!(!state.objects[&mine].has_keyword(&Keyword::Haste));
}

const UNEXPECTED_REQUEST: &str = "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn. You may attach an Equipment you control to that creature. If you do, unattach it at the beginning of the next end step.";

#[test]
fn unexpected_request_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Unexpected Request",
        &[],
        &["Sorcery"],
        &[],
        UNEXPECTED_REQUEST,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn unexpected_request_takes_the_target_until_end_of_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario.add_creature(P1, "Requested", 2, 2).id();
    let other = scenario.add_creature(P1, "Not Requested", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Unexpected Request", false, UNEXPECTED_REQUEST)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&target).unwrap().tapped = true;
    runner
        .cast(spell)
        .target_object(target)
        .try_resolve()
        .expect("resolve Unexpected Request");
    answer_prompts(&mut runner);
    let state = runner.state();
    assert_eq!(state.objects[&target].controller, P0);
    assert!(!state.objects[&target].tapped);
    assert!(state.objects[&target].has_keyword(&Keyword::Haste));
    assert_eq!(state.objects[&other].controller, P1, "control: untargeted");
}

// ---------------------------------------------------------------------------
// Loyalty ability with a flavor word before the effect: "−2: Heist! — …"
// (Mr. Monopoly, On the Go). CR 207.2d: the label has no rules meaning.
// ---------------------------------------------------------------------------

const MR_MONOPOLY: &str = "0: Roll a six-sided die. Put a number of loyalty counters on Mr. Monopoly equal to the result.\n−2: Heist! — Exile the top two cards of target opponent's library. Until end of turn, you may play those cards, and mana of any type can be spent to cast them.\n−4: Shut Down! — Destroy target artifact.";

#[test]
fn mr_monopoly_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Mr. Monopoly, On the Go",
        &[],
        &["Planeswalker"],
        &["Monopoly"],
        MR_MONOPOLY,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn mr_monopoly_shut_down_destroys_the_target_artifact_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario
        .add_artifact_from_oracle(P1, "Shut Artifact", "{T}: Add {C}.")
        .id();
    let other = scenario
        .add_artifact_from_oracle(P1, "Open Artifact", "{T}: Add {C}.")
        .id();
    let monopoly = scenario
        .add_planeswalker_from_oracle(P0, "Mr. Monopoly, On the Go", "Monopoly", 6, MR_MONOPOLY)
        .id();
    let mut runner = scenario.build();
    runner.activate(monopoly, 2).target_object(target).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, target), Zone::Graveyard);
    assert_eq!(zone_of(&runner, other), Zone::Battlefield, "control");
    assert_eq!(runner.state().objects[&monopoly].loyalty, Some(2));
}

#[test]
fn mr_monopoly_heist_exiles_two_from_the_opponent_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_card_to_library_top(P0, "My Top");
    let second = scenario.add_card_to_library_top(P1, "Their Second");
    let top = scenario.add_card_to_library_top(P1, "Their Top");
    let third = scenario.add_card_to_library_top(P1, "Their Third");
    // add_card_to_library_top pushes on top: Third is the top now.
    let monopoly = scenario
        .add_planeswalker_from_oracle(P0, "Mr. Monopoly, On the Go", "Monopoly", 6, MR_MONOPOLY)
        .id();
    let mut runner = scenario.build();
    runner.activate(monopoly, 1).target_player(P1).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, third), Zone::Exile);
    assert_eq!(zone_of(&runner, top), Zone::Exile);
    assert_eq!(zone_of(&runner, second), Zone::Library, "only two");
    assert_eq!(zone_of(&runner, mine), Zone::Library, "control: my library");
}

// ---------------------------------------------------------------------------
// Fallaji Wayfarer — "~ is all colors. This ability doesn't affect its color
// identity." The note is deck-construction only (CR 903.4).
// ---------------------------------------------------------------------------

const FALLAJI_WAYFARER: &str = "Fallaji Wayfarer is all colors. This ability doesn't affect its color identity. (It can be in any deck whose commander's color identity includes green.)\nMulticolored spells you cast have convoke. (Your creatures can help cast those spells. Each creature you tap while casting a multicolored spell pays for {1} or one mana of that creature's color.)";

#[test]
fn fallaji_wayfarer_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Fallaji Wayfarer",
        &[],
        &["Creature"],
        &["Human", "Scout"],
        FALLAJI_WAYFARER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn color_count(oracle: &str) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let id = scenario
        .add_creature_from_oracle(P0, "Fallaji Wayfarer", 1, 1, oracle)
        .with_color(vec![engine::types::mana::ManaColor::Green])
        .id();
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&id].color.len()
}

#[test]
fn fallaji_wayfarer_is_all_five_colors() {
    assert_eq!(color_count(FALLAJI_WAYFARER), 5);
}

#[test]
fn fallaji_wayfarer_control_plain_green_creature_stays_green() {
    assert_eq!(color_count("Multicolored spells you cast have convoke."), 1);
}

// ---------------------------------------------------------------------------
// Flood of Tears — "If you return four or more nontoken permanents you control
// this way, you may put a permanent card from your hand onto the battlefield."
// (CR 608.2c)
// ---------------------------------------------------------------------------

const FLOOD_OF_TEARS: &str = "Return all nonland permanents to their owners' hands. If you return four or more nontoken permanents you control this way, you may put a permanent card from your hand onto the battlefield.";

#[test]
fn flood_of_tears_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Flood of Tears", &[], &["Sorcery"], &[], FLOOD_OF_TEARS);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla `cards` criaturas não-ficha e `tokens` fichas; P1 tem duas
/// criaturas. Devolve quantas permanentes P0 tem no campo depois.
fn flood_of_tears(cards: usize, tokens: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for n in 0..cards {
        scenario.add_creature(P0, &format!("Flooded {n}"), 1, 1);
    }
    for n in 0..tokens {
        scenario.add_creature(P0, &format!("Flooded Token {n}"), 1, 1);
    }
    scenario.add_creature(P1, "Their One", 1, 1);
    scenario.add_creature(P1, "Their Two", 1, 1);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Flood of Tears", false, FLOOD_OF_TEARS)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let token_ids: Vec<ObjectId> = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].name.starts_with("Flooded Token"))
        .collect();
    for id in token_ids {
        runner.state_mut().objects.get_mut(&id).unwrap().is_token = true;
    }
    runner
        .cast(spell)
        .accept_optional()
        .try_resolve()
        .expect("resolve Flood of Tears");
    answer_prompts(&mut runner);
    runner.battlefield_count(P0)
}

#[test]
fn flood_of_tears_puts_a_permanent_back_with_four_returned() {
    assert_eq!(flood_of_tears(4, 0), 1);
}

#[test]
fn flood_of_tears_tokens_do_not_count_toward_four() {
    assert_eq!(flood_of_tears(3, 2), 0);
}

// ---------------------------------------------------------------------------
// Erebos's Intervention — "Exile up to twice X target cards from graveyards."
// The target count is X doubled (CR 107.3 + CR 601.2c).
// ---------------------------------------------------------------------------

const EREBOS_INTERVENTION: &str = "Choose one —\n• Target creature gets -X/-X until end of turn. You gain X life.\n• Exile up to twice X target cards from graveyards.";

#[test]
fn erebos_intervention_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Erebos's Intervention",
        &[],
        &["Instant"],
        &[],
        EREBOS_INTERVENTION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura o modo 2 com X = 1 mirando `count` cartas do cemitério de P1.
/// Devolve `None` se o lançamento é recusado, senão quantas foram exiladas.
fn erebos_intervention(count: usize) -> Option<usize> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let cards: Vec<ObjectId> = (0..count)
        .map(|n| {
            scenario
                .add_creature_to_graveyard(P1, &format!("Grave {n}"), 1, 1)
                .id()
        })
        .collect();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Erebos's Intervention", true, EREBOS_INTERVENTION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Black, 2);
    runner
        .cast(spell)
        .modes(&[1])
        .x(1)
        .target_objects(&cards)
        .try_resolve()
        .ok()?;
    answer_prompts(&mut runner);
    Some(
        cards
            .iter()
            .filter(|id| zone_of(&runner, **id) == Zone::Exile)
            .count(),
    )
}

#[test]
fn erebos_intervention_x_one_exiles_two_cards() {
    assert_eq!(erebos_intervention(2), Some(2));
}

#[test]
fn erebos_intervention_x_one_cannot_take_three_targets() {
    assert_ne!(erebos_intervention(3), Some(3));
}

// ---------------------------------------------------------------------------
// Trickbind — "If a permanent's ability is countered this way, activated
// abilities of that permanent can't be activated this turn." (CR 608.2c +
// CR 602.5)
// ---------------------------------------------------------------------------

const TRICKBIND: &str = "Split second (As long as this spell is on the stack, players can't cast spells or activate abilities that aren't mana abilities.)\nCounter target activated or triggered ability. If a permanent's ability is countered this way, activated abilities of that permanent can't be activated this turn. (Mana abilities can't be targeted.)";

#[test]
fn trickbind_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Trickbind", &["Split second"], &["Instant"], &[], TRICKBIND);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn activate_pay_life(runner: &mut GameRunner, source: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok()
}

/// P0 ativa "Pay 1 life: You gain 2 life." do próprio encantamento; com
/// `trickbind`, responde com Trickbind mirando a habilidade. Devolve (vida
/// depois da resposta, se dá para ativar de novo no mesmo turno).
/// O corpo do Trickbind sem a linha de palavra-chave: no card-data o "Split
/// second" vem na lista de palavras-chave (como no teste de cobertura acima),
/// e o construtor de cena não recebe essa lista; a palavra-chave entra por
/// `with_keyword`.
const TRICKBIND_BODY: &str = "Counter target activated or triggered ability. If a permanent's ability is countered this way, activated abilities of that permanent can't be activated this turn.";

fn trickbind(trickbind: bool) -> (i32, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let source = scenario
        .add_enchantment_from_oracle(P0, "Bound Engine", "Pay 1 life: You gain 2 life.")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Trickbind", true, TRICKBIND_BODY)
        .with_keyword(Keyword::SplitSecond)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(activate_pay_life(&mut runner, source), "first activation");
    let ability_on_stack = runner.state().stack.back().unwrap().id;
    if trickbind {
        runner
            .cast(spell)
            .target_object(ability_on_stack)
            .try_resolve()
            .expect("resolve Trickbind");
    }
    runner.advance_until_stack_empty();
    let life = runner.life(P0);
    (life, activate_pay_life(&mut runner, source))
}

#[test]
fn trickbind_counters_and_locks_the_source_this_turn() {
    assert_eq!(trickbind(true), (19, false));
}

#[test]
fn trickbind_control_without_it_the_ability_resolves_and_reactivates() {
    assert_eq!(trickbind(false), (21, true));
}

// ---------------------------------------------------------------------------
// Mais cartas que a triagem achou jogando: Plaza of Harmony, Zilortha e
// Thrilling Encore.
// ---------------------------------------------------------------------------

const PLAZA_OF_HARMONY: &str = "When this land enters, if you control two or more Gates, you gain 3 life.\n{T}: Add {C}.\n{T}: Add one mana of any type that a Gate you control could produce.";

#[test]
fn plaza_of_harmony_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Plaza of Harmony", &[], &["Land"], &[], PLAZA_OF_HARMONY);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 joga Plaza of Harmony controlando `gates` Portões. Devolve a vida de P0.
fn plaza_of_harmony(gates: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for n in 0..gates {
        scenario
            .add_land(P0, &format!("Gate {n}"))
            .with_subtypes(vec!["Gate"]);
    }
    let plaza = scenario
        .add_land_to_hand(P0, "Plaza of Harmony")
        .from_oracle_text(PLAZA_OF_HARMONY)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&plaza].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: plaza,
            card_id,
        })
        .expect("play Plaza of Harmony");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.life(P0)
}

#[test]
fn plaza_of_harmony_gains_three_with_two_gates() {
    assert_eq!(plaza_of_harmony(2), 23);
}

#[test]
fn plaza_of_harmony_gains_nothing_with_one_gate() {
    assert_eq!(plaza_of_harmony(1), 20);
}

const ZILORTHA: &str = "Trample\nLethal damage dealt to creatures you control is determined by their power rather than their toughness.";

#[test]
fn zilortha_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Zilortha, Strength Incarnate",
        &["Trample"],
        &["Creature"],
        &["Dinosaur"],
        ZILORTHA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem uma 2/5 com 2 de dano marcado; com `zilortha`, o dano letal é
/// medido pelo poder. Depois de uma ação qualquer (as ações de estado rodam),
/// devolve a zona da 2/5.
fn zilortha(zilortha: bool) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if zilortha {
        scenario.add_creature_from_oracle(P0, "Zilortha, Strength Incarnate", 7, 3, ZILORTHA);
    }
    let wall = scenario
        .add_creature(P0, "Weak Wall", 2, 5)
        .with_damage_marked(2)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Gain", false, "You gain 1 life.")
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).try_resolve().expect("resolve the spell");
    runner.advance_until_stack_empty();
    zone_of(&runner, wall)
}

#[test]
fn zilortha_kills_a_creature_whose_damage_reaches_its_power() {
    assert_eq!(zilortha(true), Zone::Graveyard);
}

#[test]
fn zilortha_control_toughness_rules_without_it() {
    assert_eq!(zilortha(false), Zone::Battlefield);
}

const THRILLING_ENCORE: &str = "Put onto the battlefield under your control all creature cards in all graveyards that were put there from the battlefield this turn.";

#[test]
fn thrilling_encore_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Thrilling Encore", &[], &["Instant"], &[], THRILLING_ENCORE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn thrilling_encore_returns_only_what_died_this_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Died Today", 2, 2).id();
    let old = scenario
        .add_creature_to_graveyard(P1, "Died Long Ago", 2, 2)
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .with_mana_cost(free())
        .id();
    let encore = scenario
        .add_spell_to_hand_from_oracle(P0, "Thrilling Encore", true, THRILLING_ENCORE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(kill)
        .target_object(victim)
        .try_resolve()
        .expect("resolve Kill");
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, victim), Zone::Graveyard);
    runner
        .cast(encore)
        .try_resolve()
        .expect("resolve Thrilling Encore");
    runner.advance_until_stack_empty();
    // A carta volta como um objeto novo (CR 400.7): procura pelo nome.
    let state = runner.state();
    let back: Vec<_> = state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|o| o.name == "Died Today")
        .collect();
    assert_eq!(back.len(), 1, "the creature that died this turn returns");
    assert_eq!(back[0].controller, P0);
    assert_eq!(
        zone_of(&runner, old),
        Zone::Graveyard,
        "control: the card that was already in the graveyard stays"
    );
}
