//! Cartas da fila de cobertura do motor (rotina de 13/12/2026, 21h UTC).
//!
//! - **One Ring to Rule Them All** (parcial): o capítulo III ("Each opponent
//!   loses 1 life for each creature card in that player's graveyard") contava
//!   as cartas de criatura de TODOS os cemitérios, sem aviso: a gramática de
//!   zona lia "that player's" como possessivo solto. Agora "in/from that
//!   player's <zona>" liga ao jogador que a frase já apresentou (o oponente da
//!   iteração, o jogador alvo). O capítulo I ("your Ring-bearer's power") segue
//!   lacuna: não há referência ao portador do Anel como quantidade.
//! - Call the Coppercoats, Dire Fleet Daredevil, Biomancer's Familiar e Lord
//!   of the Nazgûl seguem com a lacuna (motivo na fila); os testes de
//!   cobertura abaixo travam que elas continuam avisando.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::triggers::drain_order_triggers_with_identity;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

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

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_subtypes(name, keywords, types, &[], oracle)
}

const ONE_RING: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — The Ring tempts you, then each player mills cards equal to your Ring-bearer's power.\nII — Destroy all nonlegendary creatures.\nIII — Each opponent loses 1 life for each creature card in that player's graveyard.";
const COPPERCOATS: &str = "Strive — This spell costs {1}{W} more to cast for each target beyond the first.\nChoose any number of target opponents. Create X 1/1 white Human Soldier creature tokens, where X is the number of creatures those opponents control.";
const DAREDEVIL: &str = "First strike\nWhen this creature enters, exile target instant or sorcery card from an opponent's graveyard. You may cast it this turn, and mana of any type can be spent to cast that spell. If that spell would be put into a graveyard, exile it instead.";
const FAMILIAR: &str = "Activated abilities of creatures you control cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana.\n{T}: The next time target creature adapts this turn, it adapts as though it had no +1/+1 counters on it.";
const NAZGUL: &str = "Flying\nWraiths you control have protection from Ring-bearers.\nWhenever you cast an instant or sorcery spell, create a 3/3 black Wraith creature token with menace. Then if you control nine or more Wraiths, Wraiths you control have base power and toughness 9/9 until end of turn.";

/// Pass priority until the stack is empty or a non-priority prompt opens.
fn settle(runner: &mut GameRunner) {
    for _ in 0..64 {
        match &runner.state().waiting_for {
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            _ => return,
        }
    }
    panic!("stack did not settle: {:?}", runner.state().waiting_for);
}

/// Stages graveyards (P0: `mine` creature cards; P1: `theirs` creature cards
/// plus a land card), puts One Ring to Rule Them All with two lore counters
/// on P0's battlefield and advances to P0's next precombat main so chapter
/// III triggers. Returns the life (P0, P1) lost.
fn one_ring_chapter_three(mine: usize, theirs: usize) -> (i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Forest"; 8]);
    }
    for i in 0..mine {
        scenario.add_creature_to_graveyard(P0, &format!("My Creature {i}"), 1, 1);
    }
    for i in 0..theirs {
        scenario.add_creature_to_graveyard(P1, &format!("Their Creature {i}"), 1, 1);
    }
    scenario.add_land_to_graveyard(P1, "Their Land");
    let saga = scenario
        .add_enchantment_from_oracle(P0, "One Ring to Rule Them All", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(ONE_RING)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    let mut runner = scenario.build();
    let (p0, p1) = (runner.life(P0), runner.life(P1));
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P0;
        state.phase = Phase::End;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase(Phase::PreCombatMain);
    runner.pass_both_players();
    runner.advance_to_phase(Phase::PreCombatMain);
    settle(&mut runner);
    (p0 - runner.life(P0), p1 - runner.life(P1))
}

#[test]
fn one_ring_chapter_three_counts_only_that_opponents_graveyard() {
    // P1 loses one per creature card in P1's graveyard; P0's three creature
    // cards (and P1's land card) do not count. Before the fix: 5.
    assert_eq!(one_ring_chapter_three(3, 2), (0, 2));
    // Control: an empty opposing graveyard costs nothing, however full P0's is.
    assert_eq!(one_ring_chapter_three(4, 0), (0, 0));
}

/// Casts "Target player loses 1 life for each creature card in that player's
/// graveyard." at `target` with P0 holding 3 creature cards and P1 holding 2
/// in their graveyards. Returns the target's life lost.
fn target_player_loses_for_that_players_graveyard(target: engine::types::player::PlayerId) -> i32 {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..3 {
        scenario.add_creature_to_graveyard(P0, &format!("My Creature {i}"), 1, 1);
    }
    for i in 0..2 {
        scenario.add_creature_to_graveyard(P1, &format!("Their Creature {i}"), 1, 1);
    }
    let mut builder = scenario.add_spell_to_hand_from_oracle(
        P0,
        "Graveyard Toll",
        false,
        "Target player loses 1 life for each creature card in that player's graveyard.",
    );
    builder.with_mana_cost(ManaCost::generic(0));
    let spell: ObjectId = builder.id();
    let mut runner = scenario.build();
    let before = runner.life(target);
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Player(target)),
            })
            .expect("choose the player");
    }
    settle(&mut runner);
    before - runner.life(target)
}

#[test]
fn target_player_that_players_graveyard_reads_the_target() {
    assert_eq!(target_player_loses_for_that_players_graveyard(P1), 2);
    assert_eq!(target_player_loses_for_that_players_graveyard(P0), 3);
}

#[test]
fn one_ring_keeps_the_ring_bearer_power_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "One Ring to Rule Them All",
            &["Mill"],
            &["Enchantment"],
            &["Saga"],
            ONE_RING
        ),
        vec!["Effect:unparsed_quantity".to_string()]
    );
}

#[test]
fn blocked_cards_keep_their_gaps() {
    assert!(!gaps(
        "Call the Coppercoats",
        &["Strive"],
        &["Instant"],
        COPPERCOATS
    )
    .is_empty());
    assert!(!gaps(
        "Dire Fleet Daredevil",
        &["First strike"],
        &["Creature"],
        DAREDEVIL
    )
    .is_empty());
    assert!(!gaps("Biomancer's Familiar", &[], &["Creature"], FAMILIAR).is_empty());
    assert!(!gaps(
        "Lord of the Nazg\u{fb}l",
        &["Flying"],
        &["Creature"],
        NAZGUL
    )
    .is_empty());
}
