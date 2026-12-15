//! Cartas da fila de cobertura do motor (rodada das 21h UTC de 15/12/2026).
//! A triagem mediu estas cartas no motor publicado e elas já jogam sem
//! lacuna; cada uma ganha aqui um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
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
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn fund(runner: &mut GameRunner, player: usize, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[player].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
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

fn pass_until_attackers(runner: &mut GameRunner) {
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
}

fn attack_player(runner: &mut GameRunner, attacker: ObjectId) {
    pass_until_attackers(runner);
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(attacker, engine::game::combat::AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("attack");
}

// ---------------------------------------------------------------------------
// Septic Rats — "Infect / Whenever this creature attacks, if defending player
// is poisoned, it gets +1/+1 until end of turn."
// ---------------------------------------------------------------------------

const SEPTIC_RATS: &str = "Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)\nWhenever this creature attacks, if defending player is poisoned, it gets +1/+1 until end of turn.";

#[test]
fn septic_rats_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Septic Rats",
        &["Infect"],
        &["Creature"],
        &["Phyrexian", "Rat"],
        SEPTIC_RATS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Os Ratos atacam P1, que tem `poison` marcadores de veneno. Devolve a força
/// depois do gatilho resolver.
fn rats_attack(poison: u32) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let rats = scenario
        .add_creature_from_oracle(P0, "Septic Rats", 2, 2, SEPTIC_RATS)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[1].poison_counters = poison;
    attack_player(&mut runner, rats);
    answer_prompts(&mut runner);
    runner.state().objects[&rats].power.unwrap_or_default()
}

#[test]
fn septic_rats_grows_against_a_poisoned_player() {
    assert_eq!(rats_attack(1), 3);
}

/// Controle: jogador sem veneno, a condição falha e os Ratos ficam 2/2.
#[test]
fn septic_rats_stays_small_against_a_clean_player() {
    assert_eq!(rats_attack(0), 2);
}

// ---------------------------------------------------------------------------
// Armored Transport — "Prevent all combat damage that would be dealt to this
// creature by creatures blocking it."
// ---------------------------------------------------------------------------

const ARMORED_TRANSPORT: &str =
    "Prevent all combat damage that would be dealt to this creature by creatures blocking it.";

#[test]
fn armored_transport_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Armored Transport",
        &[],
        &["Artifact", "Creature"],
        &["Construct"],
        ARMORED_TRANSPORT,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Um 2/1 com `text` ataca e é bloqueado por um 3/3. Devolve (zona do
/// atacante, dano no bloqueador) depois do combate.
fn transport_blocked(text: &str) -> (Zone, u32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let transport = scenario
        .add_creature_from_oracle(P0, "Armored Transport", 2, 1, text)
        .id();
    let wall = scenario.add_creature(P1, "Blocker", 3, 3).id();
    let mut runner = scenario.build();
    attack_player(&mut runner, transport);
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    runner
        .declare_blockers(&[(wall, transport)])
        .expect("block");
    runner.combat_damage();
    let damage = runner.state().objects[&wall].damage_marked;
    (zone_of(&runner, transport), damage)
}

#[test]
fn armored_transport_survives_its_blocker() {
    let (zone, damage) = transport_blocked(ARMORED_TRANSPORT);
    assert_eq!(zone, Zone::Battlefield);
    // A prevenção é só do dano que ele RECEBE: o bloqueador leva os 2.
    assert_eq!(damage, 2);
}

/// Controle: o mesmo 2/1 sem a habilidade morre bloqueado pelo 3/3.
#[test]
fn plain_two_one_dies_to_the_same_blocker() {
    let (zone, _) = transport_blocked("");
    assert_eq!(zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Ancient Cellarspawn — "Each spell you cast that's a Demon, Horror, or
// Nightmare costs {1} less to cast. / Whenever you cast a spell, if the amount
// of mana spent to cast it was less than its mana value, target opponent loses
// life equal to the difference."
// ---------------------------------------------------------------------------

const ANCIENT_CELLARSPAWN: &str = "Each spell you cast that's a Demon, Horror, or Nightmare costs {1} less to cast.\nWhenever you cast a spell, if the amount of mana spent to cast it was less than its mana value, target opponent loses life equal to the difference.";

#[test]
fn ancient_cellarspawn_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Ancient Cellarspawn",
        &[],
        &["Enchantment", "Creature"],
        &["Horror"],
        ANCIENT_CELLARSPAWN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem a Cellarspawn e {B}{B} na reserva; na mão, uma criatura {2}{B} do
/// subtipo `subtype`. Devolve (conseguiu conjurar, vida de P1 depois).
fn cellarspawn_cast(subtype: &str) -> (bool, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Ancient Cellarspawn", 3, 3, ANCIENT_CELLARSPAWN);
    let mut builder = scenario.add_creature_to_hand(P0, "Lurker", 3, 3);
    builder
        .with_subtypes(vec![subtype])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 2,
        });
    let lurker = builder.id();
    let mut runner = scenario.build();
    fund(&mut runner, 0, ManaType::Black, 2);
    let cast = try_cast(&mut runner, lurker);
    if cast {
        answer_prompts(&mut runner);
    }
    (cast, runner.life(P1))
}

#[test]
fn ancient_cellarspawn_discounts_horrors_and_drains_the_difference() {
    let (cast, life) = cellarspawn_cast("Horror");
    assert!(cast, "Horror {{2}}{{B}} costs {{1}}{{B}}");
    // Valor de mana 3, gastou 2: o oponente perde 1.
    assert_eq!(life, 19);
}

/// Controle: uma criatura que não é Demônio/Horror/Pesadelo custa os 3 inteiros.
#[test]
fn ancient_cellarspawn_does_not_discount_other_creatures() {
    let (cast, life) = cellarspawn_cast("Bear");
    assert!(!cast);
    assert_eq!(life, 20);
}

// ---------------------------------------------------------------------------
// Squandered Resources — "Sacrifice a land: Add one mana of any type the
// sacrificed land could produce."
// ---------------------------------------------------------------------------

const SQUANDERED_RESOURCES: &str =
    "Sacrifice a land: Add one mana of any type the sacrificed land could produce.";

#[test]
fn squandered_resources_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Squandered Resources",
        &[],
        &["Enchantment"],
        &[],
        SQUANDERED_RESOURCES,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 sacrifica uma Floresta pelo Squandered Resources: sai uma mana verde.
#[test]
fn squandered_resources_sacrifices_a_forest_for_green() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let enchantment = scenario
        .add_enchantment_from_oracle(P0, "Squandered Resources", SQUANDERED_RESOURCES)
        .id();
    let forest = scenario.add_basic_land(P0, ManaColor::Green);
    let mut runner = scenario.build();
    let _ = runner
        .activate(enchantment, 0)
        .pay_with(&[forest])
        .resolve();
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, forest), Zone::Graveyard);
    let pool = &runner.state().players[0].mana_pool;
    assert_eq!(pool.count_color(ManaType::Green), 1);
    assert_eq!(pool.total(), 1, "only the Forest's type");
}

/// Controle: a mana segue o terreno sacrificado — uma Planície dá {W}, não {G}.
#[test]
fn squandered_resources_follows_the_sacrificed_land() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let enchantment = scenario
        .add_enchantment_from_oracle(P0, "Squandered Resources", SQUANDERED_RESOURCES)
        .id();
    let plains = scenario.add_basic_land(P0, ManaColor::White);
    let mut runner = scenario.build();
    let _ = runner
        .activate(enchantment, 0)
        .pay_with(&[plains])
        .resolve();
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, plains), Zone::Graveyard);
    let pool = &runner.state().players[0].mana_pool;
    assert_eq!(pool.count_color(ManaType::White), 1);
    assert_eq!(pool.count_color(ManaType::Green), 0);
}

// ---------------------------------------------------------------------------
// Backslide / Master of the Veil — "turn target creature with a morph ability
// face down" (CR 708.2a; megamorph is a morph ability, CR 702.37b).
// ---------------------------------------------------------------------------

const BACKSLIDE: &str = "Turn target creature with a morph ability face down.\nCycling {U} ({U}, Discard this card: Draw a card.)";
const MASTER_OF_THE_VEIL: &str = "Morph {2}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, you may turn target creature with a morph ability face down.";

#[test]
fn backslide_and_master_of_the_veil_have_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Backslide", &["Cycling:U"], &["Instant"], &[], BACKSLIDE);
    assert!(gaps.is_empty(), "Backslide gaps: {gaps:?}");
    let gaps = gaps_with_subtypes(
        "Master of the Veil",
        &["Morph:2U"],
        &["Creature"],
        &["Human", "Wizard"],
        MASTER_OF_THE_VEIL,
    );
    assert!(gaps.is_empty(), "Master of the Veil gaps: {gaps:?}");
}

/// P1 tem um 4/4 com `text`. P0 conjura Backslide mirando-o. Devolve (a
/// conjuração foi aceita, a criatura ficou virada para baixo, força depois).
fn backslide_on(text: &str) -> (bool, bool, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario
        .add_creature_from_oracle(P1, "Morphling Beast", 4, 4, text)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Backslide", true, BACKSLIDE)
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, 0, ManaType::Blue, 2);
    let cast = runner
        .cast(spell)
        .target_object(victim)
        .try_resolve()
        .is_ok();
    answer_prompts(&mut runner);
    let obj = &runner.state().objects[&victim];
    (cast, obj.face_down, obj.power.unwrap_or_default())
}

#[test]
fn backslide_turns_a_morph_creature_face_down() {
    let (cast, face_down, power) = backslide_on("Morph {3}{G}");
    assert!(cast);
    assert!(face_down);
    assert_eq!(power, 2, "CR 708.2a: a face-down permanent is a 2/2");
}

#[test]
fn backslide_turns_a_megamorph_creature_face_down() {
    let (cast, face_down, _) = backslide_on("Megamorph {3}{G}");
    assert!(cast);
    assert!(face_down);
}

/// Controle: criatura sem morph não é alvo legal e fica como está.
#[test]
fn backslide_cannot_target_a_creature_without_morph() {
    let (cast, face_down, power) = backslide_on("Trample");
    assert!(!cast, "a creature without morph is not a legal target");
    assert!(!face_down);
    assert_eq!(power, 4);
}

/// P0 conjura Master of the Veil virado para baixo e o vira para cima; P1 tem um
/// 4/4 com `text`. O gatilho "you may turn target creature with a morph ability
/// face down" mira a criatura de P1 se for legal. Devolve (a criatura de P1
/// ficou virada para baixo, a pergunta pediu alvo).
fn master_of_the_veil_flip(text: &str) -> (bool, bool) {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario
        .add_creature_from_oracle(P1, "Morphling Beast", 4, 4, text)
        .id();
    let master = scenario
        .add_creature_to_hand_from_oracle(P0, "Master of the Veil", 2, 2, MASTER_OF_THE_VEIL)
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, 0, ManaType::Blue, 12);
    let card_id = runner.state().objects[&master].card_id;
    runner
        .act(GameAction::PlayFaceDown {
            object_id: master,
            card_id,
        })
        .expect("cast face down for {3}");
    runner.advance_until_stack_empty();
    assert!(runner.state().objects[&master].face_down);
    runner
        .act(GameAction::TurnFaceUp {
            object_id: master,
            x: 0,
        })
        .expect("turn face up for its morph cost");
    let mut asked = false;
    for _ in 0..24 {
        match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection {
                target_slots,
                selection,
                ..
            } => {
                asked = true;
                let slot = &target_slots[selection.current_slot];
                let pick = slot
                    .legal_targets
                    .iter()
                    .find(|t| matches!(t, TargetRef::Object(id) if *id == victim))
                    .or_else(|| slot.legal_targets.first())
                    .cloned();
                runner
                    .act(GameAction::ChooseTarget { target: pick })
                    .expect("choose target");
            }
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let accept = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
                    .cloned();
                let Some(action) = accept.or_else(|| actions.into_iter().next()) else {
                    break;
                };
                runner.act(action).expect("answer");
            }
        }
    }
    (runner.state().objects[&victim].face_down, asked)
}

#[test]
fn master_of_the_veil_turns_a_morph_creature_face_down() {
    let (face_down, asked) = master_of_the_veil_flip("Morph {3}{G}");
    assert!(asked, "the trigger asked for a target");
    assert!(face_down);
}

/// Controle: sem criatura com morph do outro lado, a criatura de P1 fica.
#[test]
fn master_of_the_veil_leaves_a_creature_without_morph() {
    let (face_down, _) = master_of_the_veil_flip("Trample");
    assert!(!face_down);
}

// ---------------------------------------------------------------------------
// Words of Waste — "{1}: The next time you would draw a card this turn, each
// opponent discards a card instead."
// ---------------------------------------------------------------------------

const WORDS_OF_WASTE: &str =
    "{1}: The next time you would draw a card this turn, each opponent discards a card instead.";

#[test]
fn words_of_waste_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Words of Waste", &[], &["Enchantment"], &[], WORDS_OF_WASTE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem Words of Waste; com `activate` ativa uma vez e depois conjura "Draw a
/// card.". P1 tem duas cartas na mão. Devolve (mão de P0, mão de P1) depois.
fn words_then_draw(activate: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let words = scenario
        .add_enchantment_from_oracle(P0, "Words of Waste", WORDS_OF_WASTE)
        .id();
    scenario.with_library_top(P0, &["Top A", "Top B", "Top C"]);
    scenario.with_cards_in_hand(P1, &["Held A", "Held B"]);
    let draw = scenario
        .add_spell_to_hand_from_oracle(P0, "Peek", true, "Draw a card.")
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, 0, ManaType::Colorless, 2);
    if activate {
        let _ = runner.activate(words, 0).resolve();
        answer_prompts(&mut runner);
    }
    let _ = runner.cast(draw).resolve();
    answer_prompts(&mut runner);
    (
        runner.state().players[0].hand.len(),
        runner.state().players[1].hand.len(),
    )
}

#[test]
fn words_of_waste_replaces_the_draw_with_a_discard() {
    let (mine, theirs) = words_then_draw(true);
    assert_eq!(mine, 0, "the draw was replaced");
    assert_eq!(theirs, 1, "the opponent discarded one card");
}

/// Controle: sem ativar, a compra acontece e o oponente fica com a mão.
#[test]
fn words_of_waste_without_activation_draws_normally() {
    let (mine, theirs) = words_then_draw(false);
    assert_eq!(mine, 1);
    assert_eq!(theirs, 2);
}

// ---------------------------------------------------------------------------
// Steadfast Armasaur — "Vigilance / {1}{W}, {T}: This creature deals damage
// equal to its toughness to target creature blocking or blocked by it."
// ---------------------------------------------------------------------------

const STEADFAST_ARMASAUR: &str = "Vigilance\n{1}{W}, {T}: This creature deals damage equal to its toughness to target creature blocking or blocked by it.";

#[test]
fn steadfast_armasaur_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Steadfast Armasaur",
        &["Vigilance"],
        &["Creature"],
        &["Dinosaur"],
        STEADFAST_ARMASAUR,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// O Armasaur (2/3, vigilância) ataca; P1 bloqueia com o 3/3 se `block`. Depois
/// dos bloqueios P0 tenta ativar mirando o bloqueador (ou, sem bloqueio, a
/// criatura parada). Devolve (ativou, zona do 3/3), ainda no passo de
/// bloqueio — antes do dano de combate.
fn armasaur_shoot(block: bool) -> (bool, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let armasaur = scenario
        .add_creature_from_oracle(P0, "Steadfast Armasaur", 2, 3, STEADFAST_ARMASAUR)
        .id();
    let wall = scenario.add_creature(P1, "Blocker", 3, 3).id();
    let mut runner = scenario.build();
    attack_player(&mut runner, armasaur);
    for _ in 0..8 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareBlockers { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    let blocks = if block {
        vec![(wall, armasaur)]
    } else {
        vec![]
    };
    runner.declare_blockers(&blocks).expect("blockers");
    for _ in 0..4 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        answer_prompts(&mut runner);
    }
    fund(&mut runner, 0, ManaType::White, 2);
    let shot = if block {
        runner.activate(armasaur, 0).target_object(wall).resolve();
        true
    } else {
        // Sem combate com ninguém, a habilidade não tem alvo legal.
        runner
            .act(GameAction::ActivateAbility {
                source_id: armasaur,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .is_ok()
    };
    answer_prompts(&mut runner);
    (shot, zone_of(&runner, wall))
}

#[test]
fn steadfast_armasaur_shoots_its_blocker() {
    let (shot, zone) = armasaur_shoot(true);
    assert!(shot);
    // 3 de dano (a resistência dele) mata o 3/3 antes do dano de combate.
    assert_eq!(zone, Zone::Graveyard);
}

/// Controle: a criatura que não bloqueou não é alvo legal.
#[test]
fn steadfast_armasaur_cannot_shoot_a_creature_outside_its_combat() {
    let (shot, zone) = armasaur_shoot(false);
    assert!(!shot);
    assert_eq!(zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Tunnel Tipster — "At the beginning of your end step, if a face-down creature
// entered the battlefield under your control this turn, put a +1/+1 counter on
// this creature. / {T}: Add {G}."
// ---------------------------------------------------------------------------

const TUNNEL_TIPSTER: &str = "At the beginning of your end step, if a face-down creature entered the battlefield under your control this turn, put a +1/+1 counter on this creature.\n{T}: Add {G}.";

#[test]
fn tunnel_tipster_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Tunnel Tipster",
        &[],
        &["Creature"],
        &["Mole", "Scout"],
        TUNNEL_TIPSTER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem o Tipster; com `face_down` conjura uma criatura com morph virada para
/// baixo, senão a conjura normal. Vai até o fim do turno e devolve a força do
/// Tipster.
fn tipster_end_step(face_down: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tipster = scenario
        .add_creature_from_oracle(P0, "Tunnel Tipster", 1, 1, TUNNEL_TIPSTER)
        .id();
    let mut builder =
        scenario.add_creature_to_hand_from_oracle(P0, "Hidden Beast", 3, 3, "Morph {2}{G}");
    builder.with_mana_cost(ManaCost::Cost {
        shards: vec![ManaCostShard::Green],
        generic: 2,
    });
    let beast = builder.id();
    let mut runner = scenario.build();
    fund(&mut runner, 0, ManaType::Green, 3);
    let card_id = runner.state().objects[&beast].card_id;
    let action = if face_down {
        GameAction::PlayFaceDown {
            object_id: beast,
            card_id,
        }
    } else {
        GameAction::CastSpell {
            object_id: beast,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        }
    };
    runner.act(action).expect("cast the creature");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, beast), Zone::Battlefield);
    assert_eq!(runner.state().objects[&beast].face_down, face_down);
    for _ in 0..24 {
        if runner.state().phase == Phase::End {
            break;
        }
        match runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .expect("no attack");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    assert_eq!(runner.state().phase, Phase::End);
    answer_prompts(&mut runner);
    runner.state().objects[&tipster].power.unwrap_or_default()
}

#[test]
fn tunnel_tipster_grows_after_a_face_down_creature_enters() {
    assert_eq!(tipster_end_step(true), 2);
}

/// Controle: a mesma criatura conjurada virada para cima não conta.
#[test]
fn tunnel_tipster_ignores_a_face_up_creature() {
    assert_eq!(tipster_end_step(false), 1);
}
