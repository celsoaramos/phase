//! Cobertura da faixa C (mec34): uma criatura posta no campo de batalha "tapped
//! and attacking" (CR 508.4) que, na mesma frase, "gains indestructible until
//! end of turn" (CR 611.2a + CR 702.12b). O "It" da frase é a criatura posta,
//! e a concessão é um efeito contínuo próprio, não parte da entrada.
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::declare_attackers` e as escolhas reais do gatilho), com casos
//! de controle: a criatura que ataca não ganha nada, recusar não põe nada, e
//! dois atacantes não disparam o gatilho (CR 506.5).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Nick Fury, Spymaster {4}{W} 4/4 — texto Oracle literal (Scryfall).
const NICK_FURY: &str = "First strike\nWhenever a creature you control attacks alone, draw a \
     card. Then you may put a creature card with mana value 3 or less from your hand onto the \
     battlefield. It enters tapped and attacking and gains indestructible until end of turn.";

/// Lacunas de cobertura da face montada a partir do texto Oracle, com as
/// palavras-chave como o MTGJSON as lista.
fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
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

fn indestructible(runner: &GameRunner, id: ObjectId) -> bool {
    engine::game::keywords::has_keyword(&runner.state().objects[&id], &Keyword::Indestructible)
}

fn attacking(runner: &GameRunner, id: ObjectId) -> bool {
    runner
        .state()
        .combat
        .as_ref()
        .is_some_and(|c| c.attackers.iter().any(|a| a.object_id == id))
}

struct Setup {
    runner: GameRunner,
    /// Criatura comum que ataca.
    attacker: ObjectId,
    /// Segunda criatura de P0, que só ataca no caso de controle.
    second: ObjectId,
    /// Criatura de valor de mana 2 ({1}{W}) na mão.
    small: ObjectId,
    /// Criatura de valor de mana 4 ({3}{W}) na mão.
    big: ObjectId,
}

fn setup() -> Setup {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Plains"; 6]);
    s.with_library_top(P1, &["Island"; 6]);
    s.add_creature_from_oracle(P0, "Nick Fury, Spymaster", 4, 4, NICK_FURY);
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let second = s.add_creature(P0, "Segunda", 2, 2).id();
    let small = s
        .add_creature_to_hand(P0, "Pequena", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 1,
        })
        .id();
    let big = s
        .add_creature_to_hand(P0, "Grande", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 3,
        })
        .id();
    let mut runner = s.build();
    runner.advance_to_combat();
    Setup {
        runner,
        attacker,
        second,
        small,
        big,
    }
}

/// Resolve o gatilho de ataque: aceita ou recusa o "you may" e, ao aceitar,
/// escolhe `pick` na mão.
fn resolve_trigger(runner: &mut GameRunner, accept: bool, pick: ObjectId) {
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("passar");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decidir");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(pick)),
                    })
                    .expect("escolher");
            }
            WaitingFor::Priority { .. } => break,
            // A escolha da carta na mão, na resolução.
            other => {
                runner
                    .act(GameAction::SelectCards { cards: vec![pick] })
                    .unwrap_or_else(|e| panic!("espera inesperada {other:?}: {e:?}"));
            }
        }
    }
}

#[test]
fn nick_fury_parses_without_gaps() {
    let gaps = gaps(
        "Nick Fury, Spymaster",
        &["First strike"],
        &["Legendary", "Creature"],
        NICK_FURY,
    );
    assert!(gaps.is_empty(), "lacunas: {gaps:?}");
}

/// A criatura de valor de mana 2 entra virada, atacando e indestrutível; a que
/// atacou sozinha não ganha indestrutível, e P0 comprou uma carta.
#[test]
fn nick_fury_put_creature_enters_attacking_and_gains_indestructible() {
    let Setup {
        mut runner,
        attacker,
        small,
        big,
        ..
    } = setup();
    let hand_before = runner.state().players[0].hand.len();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataque");
    resolve_trigger(&mut runner, true, small);
    let obj = &runner.state().objects[&small];
    assert_eq!(obj.zone, Zone::Battlefield, "a pequena entra");
    assert!(obj.tapped, "entra virada");
    assert!(attacking(&runner, small), "entra atacando");
    assert!(indestructible(&runner, small), "ganha indestrutível");
    assert!(
        !indestructible(&runner, attacker),
        "o atacante não ganha indestrutível"
    );
    assert_eq!(runner.state().objects[&big].zone, Zone::Hand);
    // Comprou uma carta e pôs uma no campo: a mão fica do mesmo tamanho.
    assert_eq!(runner.state().players[0].hand.len(), hand_before);
}

/// Controle: recusar o "you may" não põe nada e não dá indestrutível a ninguém.
#[test]
fn nick_fury_declined_puts_nothing() {
    let Setup {
        mut runner,
        attacker,
        small,
        big,
        ..
    } = setup();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataque");
    resolve_trigger(&mut runner, false, small);
    assert_eq!(runner.state().objects[&small].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&big].zone, Zone::Hand);
    assert!(!indestructible(&runner, attacker));
}

/// Controle: dois atacantes não atacam sozinhos (CR 506.5), então o gatilho
/// não dispara.
#[test]
fn nick_fury_two_attackers_do_not_trigger() {
    let Setup {
        mut runner,
        attacker,
        second,
        small,
        ..
    } = setup();
    let hand_before = runner.state().players[0].hand.len();
    runner
        .declare_attackers(&[
            (attacker, AttackTarget::Player(P1)),
            (second, AttackTarget::Player(P1)),
        ])
        .expect("ataque");
    assert!(runner.state().stack.is_empty(), "nenhum gatilho");
    assert_eq!(runner.state().objects[&small].zone, Zone::Hand);
    assert_eq!(runner.state().players[0].hand.len(), hand_before);
}
