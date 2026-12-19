//! Cobertura do motor, bloco mec2 (sessão manual de 19/12/2026): as cartas que
//! o bloco mec1 deixou bloqueadas por falta de peça no motor. Cada correção tem
//! um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn give_mana(runner: &mut GameRunner, player: PlayerId, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn counters(runner: &GameRunner, id: ObjectId, kind: CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(0)
}

/// Responde os prompts com `pick` (ou a primeira ação legal) e passa a
/// prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            let result = runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            if std::env::var("MF_DEBUG").is_ok() {
                println!("PASS EVENTS {:?}", result.events);
            }
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}\nACTIONS {actions:?}");
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        let result = runner.act(action).expect("responde o prompt");
        if std::env::var("MF_DEBUG").is_ok() {
            println!("EVENTS {:?}", result.events);
        }
    }
}

// ---------------------------------------------------------------------------
// Ulamog's Despoiler
// ---------------------------------------------------------------------------

const ULAMOGS_DESPOILER: &str = "As this creature enters, you may put two cards your opponents own from exile into their owners' graveyards. If you do, this creature enters with four +1/+1 counters on it.";

/// P0 conjura Ulamog's Despoiler com `exiled` cards de P1 no exílio e aceita
/// (ou recusa) a ação opcional. Devolve os marcadores +1/+1 do Despoiler e
/// quantos cards de P1 foram do exílio para o cemitério.
fn ulamogs_despoiler(exiled: usize, accept: bool) -> (u32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let in_exile: Vec<ObjectId> = (0..exiled)
        .map(|i| {
            s.add_creature_to_exile(P1, &format!("Exilado {i}"), 1, 1)
                .id()
        })
        .collect();
    let despoiler = {
        let mut b =
            s.add_creature_to_hand_from_oracle(P0, "Ulamog's Despoiler", 5, 5, ULAMOGS_DESPOILER);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let mut runner = s.build();
    cast(&mut runner, despoiler).expect("conjura o Despoiler");
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| match a {
                GameAction::DecideOptionalEffect { accept: a } => *a == accept,
                _ => false,
            })
            .cloned()
    });
    assert_eq!(zone(&runner, despoiler), Zone::Battlefield);
    let moved = in_exile
        .iter()
        .filter(|id| zone(&runner, **id) == Zone::Graveyard)
        .count();
    (counters(&runner, despoiler, CounterType::Plus1Plus1), moved)
}

/// CR 614.1c + CR 608.2c: aceitando, dois cards do oponente vão do exílio ao
/// cemitério e o Despoiler entra com quatro marcadores +1/+1.
#[test]
fn ulamogs_despoiler_processes_two_cards_and_enters_with_four_counters() {
    assert_eq!(ulamogs_despoiler(3, true), (4, 2));
}

/// Controle: recusando, nada sai do exílio e não há marcadores.
#[test]
fn ulamogs_despoiler_declined_enters_without_counters() {
    assert_eq!(ulamogs_despoiler(3, false), (0, 0));
}

/// CR 608.2c: com um só card no exílio a ação não pode ser feita inteira, e o
/// Despoiler não ganha os marcadores.
#[test]
fn ulamogs_despoiler_with_one_exiled_card_gets_no_counters() {
    let (count, _) = ulamogs_despoiler(1, true);
    assert_eq!(count, 0);
}

// ---------------------------------------------------------------------------
// Blight Herder (mesmo custo de processador, no gatilho de conjuração)
// ---------------------------------------------------------------------------

const BLIGHT_HERDER: &str = "When you cast this spell, you may put two cards your opponents own from exile into their owners' graveyards. If you do, create three 1/1 colorless Eldrazi Scion creature tokens. They have \"Sacrifice this token: Add {C}.\"";

/// P0 conjura o Blight Herder com `exiled` cards de P1 no exílio e aceita a
/// ação. Devolve quantos cards foram ao cemitério e quantas fichas P0 criou.
fn blight_herder(exiled: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let in_exile: Vec<ObjectId> = (0..exiled)
        .map(|i| {
            s.add_creature_to_exile(P1, &format!("Exilado {i}"), 1, 1)
                .id()
        })
        .collect();
    let herder = {
        let mut b = s.add_creature_to_hand_from_oracle(P0, "Blight Herder", 4, 5, BLIGHT_HERDER);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let mut runner = s.build();
    let before = runner.state().battlefield.len();
    cast(&mut runner, herder).expect("conjura o Blight Herder");
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
            .cloned()
    });
    let moved = in_exile
        .iter()
        .filter(|id| zone(&runner, **id) == Zone::Graveyard)
        .count();
    let tokens = runner.state().battlefield.len() - before - 1;
    (moved, tokens)
}

/// CR 608.2c: dois cards do oponente vão ao cemitério e o "if you do" cria as
/// três fichas.
#[test]
fn blight_herder_processes_two_cards_for_three_scions() {
    assert_eq!(blight_herder(3), (2, 3));
}

/// Controle: com um só card no exílio a ação não é feita, sem fichas.
#[test]
fn blight_herder_with_one_exiled_card_makes_no_scions() {
    assert_eq!(blight_herder(1).1, 0);
}

// ---------------------------------------------------------------------------
// Rescuer Sphinx (mesma classe: "As ~ enters, you may X. If you do, ~ enters
// with N counters")
// ---------------------------------------------------------------------------

const RESCUER_SPHINX: &str = "Flying\nAs this creature enters, you may return a nonland permanent you control to its owner's hand. If you do, this creature enters with a +1/+1 counter on it.";

/// P0 conjura Rescuer Sphinx controlando (ou não) um Grizzly Bears e aceita a
/// ação opcional. Devolve (marcadores da Sphinx, zona do urso, zona da Sphinx).
fn rescuer_sphinx(with_bear: bool) -> (u32, Option<Zone>, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let bear = with_bear.then(|| s.add_creature(P0, "Grizzly Bears", 2, 2).id());
    let sphinx = {
        let mut b = s.add_creature_to_hand_from_oracle(P0, "Rescuer Sphinx", 3, 2, RESCUER_SPHINX);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let mut runner = s.build();
    cast(&mut runner, sphinx).expect("conjura a Sphinx");
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
            .cloned()
    });
    (
        counters(&runner, sphinx, CounterType::Plus1Plus1),
        bear.map(|id| zone(&runner, id)),
        zone(&runner, sphinx),
    )
}

/// CR 614.12a + CR 608.2c: aceitando, o urso volta para a mão e a Sphinx entra
/// com um marcador +1/+1.
#[test]
fn rescuer_sphinx_returns_a_permanent_and_enters_with_a_counter() {
    assert_eq!(
        rescuer_sphinx(true),
        (1, Some(Zone::Hand), Zone::Battlefield)
    );
}

/// Controle (CR 614.12a + CR 608.2d): sem outro permanente não terreno, a
/// Sphinx não pode devolver a si mesma, fica no campo e entra sem marcador.
#[test]
fn rescuer_sphinx_alone_cannot_return_itself() {
    assert_eq!(rescuer_sphinx(false), (0, None, Zone::Battlefield));
}

// ---------------------------------------------------------------------------
// Liesa, Shroud of Dusk
// ---------------------------------------------------------------------------

const LIESA: &str = "Rather than pay {2} for each previous time you've cast this spell from the command zone this game, pay 2 life that many times.\nFlying, lifelink\nWhenever a player casts a spell, they lose 2 life.";

/// P0 conjura do command zone um comandante {2}{W}{B} já conjurado `previous`
/// vezes, com exatamente {W}{B}{C}{C} no pool. Devolve se a conjuração foi
/// aceita, a zona final do comandante, a vida de P0 e o mana que sobrou.
fn cast_commander_with_tax(oracle: &str, previous: u32) -> (bool, Zone, i32, usize) {
    use engine::types::mana::ManaCostShard;
    let mut s =
        GameScenario::new_with_format(engine::types::format::FormatConfig::commander(), 2, 647);
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let commander = {
        let mut b = s.add_creature_to_hand_from_oracle(P0, "Liesa, Shroud of Dusk", 5, 5, oracle);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::Black],
            generic: 2,
        });
        b.id()
    };
    s.with_commander(commander);
    let mut runner = s.build();
    if previous > 0 {
        runner
            .state_mut()
            .commander_cast_count
            .insert(commander, previous);
    }
    give_mana(
        &mut runner,
        P0,
        &[
            ManaType::White,
            ManaType::Black,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let accepted = cast(&mut runner, commander).is_ok();
    if accepted {
        drive(&mut runner, |_, _| None);
    }
    let life = runner.state().players[0].life;
    let left = runner.state().players[0].mana_pool.total();
    (accepted, zone(&runner, commander), life, left)
}

/// CR 903.8 + CR 601.2f: conjurada pela terceira vez do command zone, Liesa
/// não paga {4} de taxa de comandante: paga 2 vidas duas vezes (40 → 36) e só
/// o custo impresso em mana.
#[test]
fn liesa_pays_life_instead_of_commander_tax() {
    assert_eq!(
        cast_commander_with_tax(LIESA, 2),
        (true, Zone::Battlefield, 36, 0)
    );
}

/// Controle: na primeira conjuração não há taxa, então nenhuma vida é paga.
#[test]
fn liesa_first_cast_pays_no_life() {
    assert_eq!(
        cast_commander_with_tax(LIESA, 0),
        (true, Zone::Battlefield, 40, 0)
    );
}

/// Controle: um comandante sem a linha de Liesa continua devendo {4} de taxa,
/// e {W}{B}{C}{C} não paga a conjuração.
#[test]
fn ordinary_commander_still_owes_mana_tax() {
    let (accepted, zone, life, _) = cast_commander_with_tax("Flying, lifelink", 2);
    assert!(
        !accepted || zone != Zone::Battlefield,
        "sem mana para a taxa"
    );
    assert_eq!(life, 40);
}

// ---------------------------------------------------------------------------
// Hulking Metamorph
// ---------------------------------------------------------------------------

const HULKING_METAMORPH: &str = "You may have this creature enter as a copy of an artifact or creature you control, except it's an artifact creature in addition to its other types, and its power and toughness are equal to this creature's power and toughness.";

/// P0 conjura Hulking Metamorph (normal ou protótipo {2}{U}{U} — 3/3) com um
/// Urso 2/2 no campo e aceita (ou recusa) a cópia. Devolve nome, P/T e se é
/// artefato.
fn hulking_metamorph(prototype: bool, accept: bool) -> (String, Option<i32>, Option<i32>, bool) {
    use engine::types::actions::AlternativeCastDecision;
    use engine::types::game_state::CastingVariant;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    s.add_creature(P0, "Urso", 2, 2);
    let metamorph = {
        let mut b =
            s.add_creature_to_hand_from_oracle(P0, "Hulking Metamorph", 7, 7, HULKING_METAMORPH);
        b.as_artifact_creature()
            .with_subtypes(vec!["Shapeshifter"])
            .with_keyword(Keyword::Prototype {
                cost: ManaCost::Cost {
                    shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
                    generic: 2,
                },
                power: Some(3),
                toughness: Some(3),
            })
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 0,
            });
        b.id()
    };
    let mut runner = s.build();
    give_mana(
        &mut runner,
        P0,
        &[
            ManaType::Blue,
            ManaType::Blue,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    let (variant, decision) = if prototype {
        (
            CastingVariant::Prototype,
            AlternativeCastDecision::Alternative,
        )
    } else {
        (CastingVariant::Normal, AlternativeCastDecision::Normal)
    };
    let _ = runner
        .cast(metamorph)
        .casting_variant(variant)
        .alternative_cast(decision)
        .commit();
    drive(&mut runner, |_, actions| {
        actions
            .iter()
            .find(|a| match a {
                GameAction::ChooseReplacement { index } => (*index == 0) == accept,
                _ => false,
            })
            .cloned()
    });
    let obj = &runner.state().objects[&metamorph];
    assert_eq!(obj.zone, Zone::Battlefield);
    (
        obj.name.clone(),
        obj.power,
        obj.toughness,
        obj.card_types.core_types.contains(&CoreType::Artifact),
    )
}

/// CR 707.9b: copiando o Urso 2/2, o Metamorph vira Urso artefato com o P/T
/// dele mesmo, 7/7.
#[test]
fn hulking_metamorph_copies_but_keeps_its_own_size() {
    assert_eq!(
        hulking_metamorph(false, true),
        ("Urso".to_string(), Some(7), Some(7), true)
    );
}

/// CR 718.3b + CR 707.9b: conjurado como protótipo, a cópia fica com o P/T do
/// protótipo, 3/3.
#[test]
fn prototyped_hulking_metamorph_copies_as_three_three() {
    assert_eq!(
        hulking_metamorph(true, true),
        ("Urso".to_string(), Some(3), Some(3), true)
    );
}

/// Controle: recusando a cópia, entra como ele mesmo.
#[test]
fn hulking_metamorph_declined_enters_as_itself() {
    assert_eq!(
        hulking_metamorph(false, false),
        ("Hulking Metamorph".to_string(), Some(7), Some(7), true)
    );
}
