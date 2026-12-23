//! Cobertura (faixa C, bloco mec30): cada carta é jogada pelo motor com um
//! caso de controle.
//!
//! - **Grip of Amnesia**: "Counter target spell unless its controller exiles
//!   all cards from their graveyard." O custo do "unless" exila o cemitério
//!   inteiro de quem paga, e pode ser pago com o cemitério vazio
//!   (CR 118.12a, CR 406.2).
//! - **The Lord of Pain**: "Whenever a player casts their first spell each
//!   turn, choose another target player" mira qualquer jogador exceto quem
//!   conjurou, e "the chosen player" é esse alvo (CR 115.1, CR 603.2,
//!   CR 608.2c).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Lacunas de cobertura da face montada a partir do texto Oracle.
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

const GRIP_OF_AMNESIA: &str =
    "Counter target spell unless its controller exiles all cards from their graveyard.\nDraw a card.";

struct GripBoard {
    runner: GameRunner,
    bear: ObjectId,
    graveyard: Vec<ObjectId>,
}

/// P0 conjura uma criatura 2/2 (de graça) com `in_graveyard` cards no
/// cemitério; P1 responde com Grip of Amnesia mirando a criatura, e a Grip
/// resolve até a pergunta do "unless" a P0.
fn grip_against(in_graveyard: usize) -> GripBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let graveyard: Vec<ObjectId> = (0..in_graveyard)
        .map(|i| {
            s.add_creature_to_graveyard(P0, &format!("Lembrança {i}"), 1, 1)
                .id()
        })
        .collect();
    let bear = s
        .add_creature_to_hand(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::zero())
        .id();
    let grip = s
        .add_spell_to_hand_from_oracle(P1, "Grip of Amnesia", true, GRIP_OF_AMNESIA)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    runner.cast(bear).commit();
    engine::game::engine::apply_as_current_for_simulation(
        runner.state_mut(),
        GameAction::PassPriority,
    )
    .expect("P0 passa");
    runner.cast(grip).target_object(bear).commit();
    runner.resolve_top();
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player: P0, .. }
        ),
        "P0 decide se exila o cemitério: {:?}",
        runner.state().waiting_for
    );
    GripBoard {
        runner,
        bear,
        graveyard,
    }
}

fn hand_size(runner: &GameRunner, player: usize) -> usize {
    runner.state().players[player].hand.len()
}

/// P0 exila o cemitério inteiro: a criatura não é anulada e resolve, e P1
/// compra um card.
#[test]
fn grip_of_amnesia_is_paid_by_exiling_the_controllers_graveyard() {
    let mut b = grip_against(2);
    let p1_hand = hand_size(&b.runner, 1);
    b.runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P0 paga");
    for id in &b.graveyard {
        assert_eq!(b.runner.state().objects[id].zone, Zone::Exile);
    }
    assert!(b.runner.state().players[0].graveyard.is_empty());
    assert_eq!(hand_size(&b.runner, 1), p1_hand + 1);
    b.runner.advance_until_stack_empty();
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Battlefield);
}

/// Ruling: com o cemitério vazio, P0 ainda pode "exilar todos os cards"
/// (zero) e a criatura não é anulada.
#[test]
fn grip_of_amnesia_can_be_paid_with_an_empty_graveyard() {
    let mut b = grip_against(0);
    b.runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P0 paga com o cemitério vazio");
    b.runner.advance_until_stack_empty();
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Battlefield);
}

/// Controle: P0 recusa, a criatura é anulada e o cemitério fica onde está.
#[test]
fn grip_of_amnesia_counters_when_the_controller_declines() {
    let mut b = grip_against(2);
    let p1_hand = hand_size(&b.runner, 1);
    b.runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("P0 recusa");
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Graveyard);
    for id in &b.graveyard {
        assert_eq!(b.runner.state().objects[id].zone, Zone::Graveyard);
    }
    assert_eq!(hand_size(&b.runner, 1), p1_hand + 1);
}

const THE_LORD_OF_PAIN: &str = "Menace\nYour opponents can't gain life.\nWhenever a player casts their first spell each turn, choose another target player. The Lord of Pain deals damage equal to that spell's mana value to the chosen player.";

/// Responde às perguntas do motor (alvo do gatilho) até a pilha esvaziar.
fn settle(runner: &mut GameRunner) {
    for _ in 0..24 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let Some(action) = engine::ai_support::legal_actions(runner.state())
            .into_iter()
            .next()
        else {
            break;
        };
        runner.act(action).expect("responde");
    }
}

/// P0 controla The Lord of Pain; `caster` conjura uma criatura de valor de
/// mana 3 com lampejo (paga com mana no pool), sua primeira mágica no turno.
fn lord_of_pain_after_cast_by(caster: engine::types::player::PlayerId) -> GameRunner {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    s.add_creature_from_oracle(P0, "The Lord of Pain", 5, 5, THE_LORD_OF_PAIN);
    let spell = s
        .add_creature_to_hand(caster, "Ogro", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        // Lampejo: P1 também conjura no turno de P0.
        .with_keyword(Keyword::Flash)
        .id();
    s.with_mana_pool(
        caster,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    if caster == P1 {
        engine::game::engine::apply_as_current_for_simulation(
            runner.state_mut(),
            GameAction::PassPriority,
        )
        .expect("P0 passa");
    }
    runner.cast(spell).commit();
    settle(&mut runner);
    runner
}

/// P1 conjura: o único outro jogador é P0, que recebe 3 de dano.
#[test]
fn lord_of_pain_hits_a_player_other_than_the_caster() {
    let runner = lord_of_pain_after_cast_by(P1);
    assert_eq!(runner.state().players[0].life, 17);
    assert_eq!(runner.state().players[1].life, 20);
}

/// Controle: P0 conjura, e o dano vai para P1, nunca para quem conjurou.
#[test]
fn lord_of_pain_never_hits_the_caster() {
    let runner = lord_of_pain_after_cast_by(P0);
    assert_eq!(runner.state().players[0].life, 20);
    assert_eq!(runner.state().players[1].life, 17);
}

/// As cartas do bloco saem sem lacuna de cobertura.
#[test]
fn mec30_cards_have_no_coverage_gaps() {
    for (name, keywords, types, subtypes, oracle) in [
        (
            "Grip of Amnesia",
            &[][..],
            &["Instant"][..],
            &[][..],
            GRIP_OF_AMNESIA,
        ),
        (
            "The Lord of Pain",
            &["Menace"][..],
            &["Legendary", "Creature"][..],
            &["Human", "Assassin"][..],
            THE_LORD_OF_PAIN,
        ),
    ] {
        let gaps = gaps_with_subtypes(name, keywords, types, subtypes, oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}
