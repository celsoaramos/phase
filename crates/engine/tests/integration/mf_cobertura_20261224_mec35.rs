//! Cobertura da faixa C (mec35).
//!
//! - Stunning Reversal: a mágica cria um escudo de uma vez só — "The next time
//!   you would lose the game this turn, instead …" (CR 614.1a + CR 614.5 +
//!   CR 611.2a). A derrota por vida 0 (CR 104.3b + CR 704.5a) é substituída por
//!   comprar sete cards e a vida virar 1; uma segunda derrota no mesmo turno
//!   acontece, e o escudo acaba com o turno (CR 514.2).
//! - Kaervek's Torch: "As long as ~ is on the stack, spells that target it cost
//!   {2} more to cast" é uma estática que funciona na pilha (CR 113.6b) e
//!   aumenta o custo de quem a mira (CR 601.2f).
//! - Shackles of Treachery: no gatilho concedido, "Equipment attached to it" é
//!   o Equipamento preso à própria criatura (CR 301.5 + CR 603.2).
//! - Animal Friend: "for each Aura and Equipment attached to this creature other
//!   than Animal Friend" exclui o concedente da contagem (CR 201.5a).
//! - Kaya, Bane of the Dead: "Your opponents and permanents your opponents
//!   control with hexproof can be the targets … as though they didn't have
//!   hexproof" vale para o hexproof de jogador (CR 702.11c) e de permanente
//!   (CR 702.11b), pela regra de "as though" (CR 609.4).
//! - Oscorp Industries: "Mayhem" sem custo num terreno (CR 702.187c) deixa
//!   jogar o terreno do cemitério no turno em que foi descartado (CR 116.2a);
//!   ao entrar vindo do cemitério, você perde 2 de vida.
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::cast`), com casos de controle.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Lacunas de cobertura da face montada a partir do texto Oracle.
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with(name, &[], types, &[], oracle)
}

/// Lacunas com as palavras-chave e os subtipos que o MTGJSON entrega junto
/// (o pipeline real passa os dois ao parser).
fn gaps_with(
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

fn colorless(n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
        .collect()
}

fn game_over(runner: &GameRunner) -> bool {
    matches!(runner.state().waiting_for, WaitingFor::GameOver { .. })
}

// ------------------------------------------------------------ Stunning Reversal

/// Stunning Reversal {3}{B} Instant — texto Oracle literal (Scryfall).
const STUNNING_REVERSAL: &str = "The next time you would lose the game this turn, instead draw \
     seven cards and your life total becomes 1.\nExile Stunning Reversal.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

const LIBRARY: [&str; 12] = [
    "Filler 1",
    "Filler 2",
    "Filler 3",
    "Filler 4",
    "Filler 5",
    "Filler 6",
    "Filler 7",
    "Filler 8",
    "Filler 9",
    "Filler 10",
    "Filler 11",
    "Filler 12",
];

struct ReversalSetup {
    runner: GameRunner,
    reversal: ObjectId,
    shocks: [ObjectId; 2],
}

/// P0 tem 2 de vida, o Stunning Reversal e dois Shocks grátis na mão; os dois
/// jogadores têm grimório.
fn reversal_setup() -> ReversalSetup {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_life(P0, 2);
    let reversal = sc
        .add_spell_to_hand_from_oracle(P0, "Stunning Reversal", true, STUNNING_REVERSAL)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let shock_a = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let shock_b = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let runner = sc.build();
    ReversalSetup {
        runner,
        reversal,
        shocks: [shock_a, shock_b],
    }
}

fn shock_self(runner: &mut GameRunner, shock: ObjectId) {
    runner.cast(shock).target_player(P0).commit();
    runner.advance_until_stack_empty();
}

#[test]
fn stunning_reversal_parses_without_gaps() {
    let gaps = gaps("Stunning Reversal", &["Instant"], STUNNING_REVERSAL);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 104.3b + CR 704.5a + CR 614.1a: a derrota por vida 0 é substituída —
/// P0 compra sete cards, a vida vira 1, e o jogo continua. A mágica vai para
/// o exílio.
#[test]
fn stunning_reversal_replaces_the_next_loss() {
    let ReversalSetup {
        mut runner,
        reversal,
        shocks,
    } = reversal_setup();
    runner.cast(reversal).commit();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&reversal].zone, Zone::Exile);

    let hand_before = runner.state().players[0].hand.len();
    shock_self(&mut runner, shocks[0]);

    assert!(!game_over(&runner), "a derrota devia ser substituída");
    assert_eq!(runner.life(P0), 1);
    // O Shock saiu da mão (-1) e sete cards entraram.
    assert_eq!(runner.state().players[0].hand.len(), hand_before - 1 + 7);
}

/// CR 614.5 + CR 611.2a: o escudo é de uma vez só — a segunda derrota do
/// mesmo turno acontece.
#[test]
fn stunning_reversal_second_loss_same_turn_loses() {
    let ReversalSetup {
        mut runner,
        reversal,
        shocks,
    } = reversal_setup();
    runner.cast(reversal).commit();
    runner.advance_until_stack_empty();
    shock_self(&mut runner, shocks[0]);
    assert_eq!(runner.life(P0), 1);

    // O segundo Shock é conduzido à mão: o driver de conjuração não trata o
    // fim de jogo.
    let card_id = runner.state().objects[&shocks[1]].card_id;
    runner
        .act(engine::types::actions::GameAction::CastSpell {
            object_id: shocks[1],
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("conjura o segundo Shock");
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                engine::types::actions::GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(P0)),
                }
            }
            WaitingFor::Priority { .. } => engine::types::actions::GameAction::PassPriority,
            WaitingFor::GameOver { .. } => break,
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("conduz o segundo Shock");
    }
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::GameOver { winner: Some(P1) }
        ),
        "a segunda derrota devia acontecer: {:?}",
        runner.state().waiting_for
    );
}

/// Controle: sem o Stunning Reversal, o Shock mata P0.
#[test]
fn without_stunning_reversal_the_loss_happens() {
    let ReversalSetup {
        mut runner, shocks, ..
    } = reversal_setup();
    shock_self(&mut runner, shocks[0]);
    assert!(game_over(&runner));
}

/// CR 514.2: o escudo vale só neste turno — no turno seguinte, a derrota
/// acontece.
#[test]
fn stunning_reversal_shield_ends_with_the_turn() {
    let ReversalSetup {
        mut runner,
        reversal,
        ..
    } = reversal_setup();
    runner.cast(reversal).commit();
    runner.advance_until_stack_empty();
    runner.advance_to_upkeep();
    assert_eq!(runner.state().active_player, P1);

    runner.state_mut().players[0].life = 0;
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    assert!(
        runner.state().players[0].is_eliminated,
        "a derrota no turno seguinte não devia ser substituída"
    );
}

// --------------------------------------------------------------- Kaervek's Torch

/// Kaervek's Torch {X}{R} Sorcery — texto Oracle literal (Scryfall).
const KAERVEKS_TORCH: &str = "As long as Kaervek's Torch is on the stack, spells that target it \
     cost {2} more to cast.\nKaervek's Torch deals X damage to any target.";

const CANCEL: &str = "Counter target spell.";

struct TorchSetup {
    runner: GameRunner,
    torch: ObjectId,
    cancel: ObjectId,
    shock: ObjectId,
}

/// P0 conjura Kaervek's Torch com X=1 mirando P1. P1 tem três manas incolores
/// e, na mão, um Cancel e um Shock de custo {0}.
fn torch_on_stack() -> TorchSetup {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let torch = sc
        .add_spell_to_hand_from_oracle(P0, "Kaervek's Torch", false, KAERVEKS_TORCH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let cancel = sc
        .add_spell_to_hand_from_oracle(P1, "Cancel", true, CANCEL)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut pool = vec![ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![])];
    pool.extend(colorless(1));
    sc.with_mana_pool(P0, pool);
    sc.with_mana_pool(P1, colorless(3));
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();
    runner.cast(torch).x(1).target_player(P1).commit();
    assert_eq!(runner.state().objects[&torch].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    runner
        .act(engine::types::actions::GameAction::PassPriority)
        .expect("P0 passa a prioridade");
    TorchSetup {
        runner,
        torch,
        cancel,
        shock,
    }
}

#[test]
fn kaerveks_torch_parses_without_gaps() {
    let gaps = gaps("Kaervek's Torch", &["Sorcery"], KAERVEKS_TORCH);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 113.6b + CR 601.2f: com a Torch na pilha, o Cancel que a mira custa {2}
/// a mais; ele resolve e anula a Torch.
#[test]
fn kaerveks_torch_taxes_spells_that_target_it() {
    let TorchSetup {
        mut runner,
        torch,
        cancel,
        ..
    } = torch_on_stack();
    runner.cast(cancel).target_object(torch).commit();
    assert_eq!(runner.state().players[1].mana_pool.total(), 1);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&torch].zone, Zone::Graveyard);
    assert_eq!(runner.life(P1), 20);
}

/// Controle: com a Torch na pilha, uma mágica que mira outra coisa paga só o
/// próprio custo, e a Torch resolve.
#[test]
fn kaerveks_torch_does_not_tax_other_targets() {
    let TorchSetup {
        mut runner, shock, ..
    } = torch_on_stack();
    runner.cast(shock).target_player(P0).commit();
    assert_eq!(runner.state().players[1].mana_pool.total(), 3);
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P0), 18);
    assert_eq!(runner.life(P1), 19);
}

// ---------------------------------------------------------- Shackles of Treachery

/// Shackles of Treachery {2}{R} Sorcery — texto Oracle literal (Scryfall).
const SHACKLES: &str = "Gain control of target creature until end of turn. Untap that \
     creature. Until end of turn, it gains haste and \"Whenever this creature deals damage, \
     destroy target Equipment attached to it.\"";

const EQUIPMENT: &str = "Equipped creature gets +1/+1.";

struct ShacklesSetup {
    runner: GameRunner,
    /// Criatura de P1 virada, com dois Equipamentos.
    stolen: ObjectId,
    /// Equipamentos presos à criatura roubada.
    own_gear: [ObjectId; 2],
    /// Equipamento preso a outra criatura de P1.
    other_gear: ObjectId,
}

fn equipment(sc: &mut GameScenario, name: &str) -> ObjectId {
    sc.add_artifact_from_oracle(P1, name, EQUIPMENT).id()
}

fn make_equipment(runner: &mut GameRunner, id: ObjectId, host: ObjectId) {
    let obj = runner
        .state_mut()
        .objects
        .get_mut(&id)
        .expect("equipamento");
    obj.card_types.subtypes.push("Equipment".to_string());
    obj.base_card_types = obj.card_types.clone();
    engine::game::effects::attach::attach_to(runner.state_mut(), id, host);
}

/// P0 conjura Shackles of Treachery na criatura virada de P1 e ataca P1 com
/// ela.
fn shackles_attack() -> ShacklesSetup {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let stolen = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let other = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let gear_a = equipment(&mut sc, "Gear A");
    let gear_b = equipment(&mut sc, "Gear B");
    let other_gear = equipment(&mut sc, "Gear C");
    let shackles = sc
        .add_spell_to_hand_from_oracle(P0, "Shackles of Treachery", false, SHACKLES)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();
    make_equipment(&mut runner, gear_a, stolen);
    make_equipment(&mut runner, gear_b, stolen);
    make_equipment(&mut runner, other_gear, other);
    runner.state_mut().objects.get_mut(&stolen).unwrap().tapped = true;

    runner.cast(shackles).target_object(stolen).commit();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&stolen].controller, P0);
    assert!(
        !runner.state().objects[&stolen].tapped,
        "a criatura desvira"
    );

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(stolen, engine::game::combat::AttackTarget::Player(P1))])
        .expect("a criatura roubada ataca com ímpeto");
    ShacklesSetup {
        runner,
        stolen,
        own_gear: [gear_a, gear_b],
        other_gear,
    }
}

#[test]
fn shackles_of_treachery_parses_without_gaps() {
    let gaps = gaps("Shackles of Treachery", &["Sorcery"], SHACKLES);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 603.2 + CR 701.3a + CR 115.1: ao causar dano, o gatilho concedido mira
/// um Equipamento preso à própria criatura; o preso a outra criatura não é
/// alvo legal.
#[test]
fn shackles_of_treachery_destroys_equipment_attached_to_it() {
    let ShacklesSetup {
        mut runner,
        stolen,
        own_gear,
        other_gear,
    } = shackles_attack();
    let mut chose = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                assert!(
                    runner
                        .act(engine::types::actions::GameAction::ChooseTarget {
                            target: Some(engine::types::ability::TargetRef::Object(other_gear)),
                        })
                        .is_err(),
                    "o Equipamento de outra criatura não pode ser alvo"
                );
                runner
                    .act(engine::types::actions::GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(own_gear[0])),
                    })
                    .expect("mira o Equipamento preso à criatura");
                chose = true;
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(engine::types::actions::GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("sem bloqueio");
            }
            WaitingFor::Priority { .. } if chose && runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(engine::types::actions::GameAction::PassPriority)
                    .expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    assert!(chose, "o gatilho de dano devia pedir o alvo");
    assert_eq!(runner.state().objects[&own_gear[0]].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&own_gear[1]].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&other_gear].zone, Zone::Battlefield);
    assert_eq!(
        runner.life(P1),
        20 - 5,
        "3 de poder mais +1/+1 de cada Equipamento"
    );
    assert_eq!(runner.state().objects[&stolen].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------- Animal Friend

/// Animal Friend {1}{G} Enchantment — Aura — texto Oracle literal (Scryfall).
const ANIMAL_FRIEND: &str = "Enchant creature\nEnchanted creature has \"Whenever this \
     creature attacks, create a 1/1 green Squirrel creature token. Put a +1/+1 counter on \
     that token for each Aura and Equipment attached to this creature other than Animal \
     Friend.\"";

fn make_attachment(runner: &mut GameRunner, id: ObjectId, subtype: &str, host: ObjectId) {
    let obj = runner.state_mut().objects.get_mut(&id).expect("anexo");
    obj.card_types.subtypes.push(subtype.to_string());
    obj.base_card_types = obj.card_types.clone();
    engine::game::effects::attach::attach_to(runner.state_mut(), id, host);
}

/// P0 ataca com uma criatura que tem Animal Friend e, se `extras`, mais uma
/// Aura e um Equipamento. Devolve os marcadores +1/+1 do Esquilo criado.
fn animal_friend_attack(extras: bool) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let bear = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let friend = sc
        .add_enchantment_from_oracle(P0, "Animal Friend", ANIMAL_FRIEND)
        .id();
    let others = extras.then(|| {
        (
            sc.add_enchantment_from_oracle(P0, "Other Aura", "Enchant creature")
                .id(),
            sc.add_artifact_from_oracle(P0, "Gear", EQUIPMENT).id(),
        )
    });
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();
    make_attachment(&mut runner, friend, "Aura", bear);
    if let Some((aura, gear)) = others {
        make_attachment(&mut runner, aura, "Aura", bear);
        make_attachment(&mut runner, gear, "Equipment", bear);
    }

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, engine::game::combat::AttackTarget::Player(P1))])
        .expect("o urso ataca");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(engine::types::actions::GameAction::PassPriority)
                    .expect("passa");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    let squirrels: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name.contains("Squirrel"))
        .collect();
    assert_eq!(squirrels.len(), 1, "o gatilho de ataque cria um Esquilo");
    squirrels[0]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn animal_friend_parses_without_gaps() {
    let gaps = gaps_with(
        "Animal Friend",
        &["Enchant"],
        &["Enchantment"],
        &["Aura"],
        ANIMAL_FRIEND,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 303.4 + CR 301.5 + CR 201.5a: conta a outra Aura e o Equipamento presos à
/// criatura, sem contar o próprio Animal Friend.
#[test]
fn animal_friend_counts_other_attachments() {
    assert_eq!(animal_friend_attack(true), 2);
}

/// Controle: só o Animal Friend preso — o Esquilo entra sem marcadores.
#[test]
fn animal_friend_alone_counts_nothing() {
    assert_eq!(animal_friend_attack(false), 0);
}

// ------------------------------------------------------- Kaya, Bane of the Dead

/// Kaya, Bane of the Dead {3}{W/B}{W/B}{W/B} Legendary Planeswalker — Kaya —
/// texto Oracle literal (Scryfall).
const KAYA: &str = "Your opponents and permanents your opponents control with hexproof can \
     be the targets of spells and abilities you control as though they didn't have \
     hexproof.\n\u{2212}3: Exile target creature.";

struct KayaSetup {
    runner: GameRunner,
    /// Shock de P0.
    shock: ObjectId,
    /// Criatura de P1 com hexproof.
    warded: ObjectId,
}

/// P1 tem hexproof (estática "You have hexproof.") e uma criatura com hexproof;
/// P0 tem um Shock na mão e, se `with_kaya`, Kaya no campo.
fn kaya_setup(with_kaya: bool) -> KayaSetup {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    if with_kaya {
        sc.add_planeswalker_from_oracle(P0, "Kaya, Bane of the Dead", "Kaya", 7, KAYA);
    }
    // Uma criatura de P0 garante mais de um alvo legal, para o Shock perguntar.
    sc.add_creature(P0, "Own Bear", 2, 2);
    sc.add_enchantment_from_oracle(P1, "Aegis of P1", "You have hexproof.");
    let warded = sc.add_creature(P1, "Warded Bear", 2, 2).hexproof().id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let runner = sc.build();
    KayaSetup {
        runner,
        shock,
        warded,
    }
}

/// Conjura o Shock e tenta mirar `target`; devolve se o alvo foi aceito.
fn shock_can_target(
    runner: &mut GameRunner,
    shock: ObjectId,
    target: engine::types::ability::TargetRef,
) -> bool {
    let card_id = runner.state().objects[&shock].card_id;
    runner
        .act(engine::types::actions::GameAction::CastSpell {
            object_id: shock,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("conjura o Shock");
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ),
        "o Shock pede o alvo: {:?}",
        runner.state().waiting_for
    );
    runner
        .act(engine::types::actions::GameAction::ChooseTarget {
            target: Some(target),
        })
        .is_ok()
}

#[test]
fn kaya_bane_of_the_dead_parses_without_gaps() {
    let gaps = gaps_with(
        "Kaya, Bane of the Dead",
        &[],
        &["Legendary", "Planeswalker"],
        &["Kaya"],
        KAYA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 702.11c + CR 609.4: com Kaya, o Shock de P0 pode mirar o oponente com
/// hexproof e causa o dano.
#[test]
fn kaya_lets_you_target_an_opponent_with_hexproof() {
    let KayaSetup {
        mut runner, shock, ..
    } = kaya_setup(true);
    assert!(shock_can_target(
        &mut runner,
        shock,
        engine::types::ability::TargetRef::Player(P1)
    ));
    runner.advance_until_stack_empty();
    assert_eq!(runner.life(P1), 18);
}

/// CR 702.11b + CR 609.4: com Kaya, o Shock de P0 pode mirar a criatura de P1
/// com hexproof.
#[test]
fn kaya_lets_you_target_a_permanent_with_hexproof() {
    let KayaSetup {
        mut runner,
        shock,
        warded,
    } = kaya_setup(true);
    assert!(shock_can_target(
        &mut runner,
        shock,
        engine::types::ability::TargetRef::Object(warded)
    ));
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&warded].zone, Zone::Graveyard);
}

/// Controle: sem Kaya, nem o oponente com hexproof nem a criatura com hexproof
/// podem ser alvo.
#[test]
fn without_kaya_hexproof_stops_the_targets() {
    let KayaSetup {
        mut runner,
        shock,
        warded,
    } = kaya_setup(false);
    assert!(!shock_can_target(
        &mut runner,
        shock,
        engine::types::ability::TargetRef::Player(P1)
    ));
    assert!(!shock_can_target_again(
        &mut runner,
        engine::types::ability::TargetRef::Object(warded)
    ));
}

/// Depois de um alvo recusado o Shock segue esperando o alvo; tenta outro.
fn shock_can_target_again(
    runner: &mut GameRunner,
    target: engine::types::ability::TargetRef,
) -> bool {
    runner
        .act(engine::types::actions::GameAction::ChooseTarget {
            target: Some(target),
        })
        .is_ok()
}

// ------------------------------------------------------------ Oscorp Industries

/// Oscorp Industries — Land, texto Oracle literal (Scryfall).
const OSCORP: &str = "This land enters tapped.\nWhen this land enters from a graveyard, you \
     lose 2 life.\n{T}: Add {U}, {B}, or {R}.\nMayhem (You may play this card from your graveyard \
     if you discarded it this turn. Timing rules still apply.)";

#[test]
fn oscorp_industries_parses_without_gaps() {
    let gaps = gaps_with("Oscorp Industries", &["Mayhem"], &["Land"], &[], OSCORP);
    assert!(gaps.is_empty(), "lacunas: {gaps:?}");
}

/// Joga uma mágica "Discard a card." com o Oscorp como única carta na mão.
fn discard_oscorp(runner: &mut GameRunner, looter: ObjectId) {
    runner.cast(looter).commit();
    for _ in 0..30 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            return;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => engine::types::actions::GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .find(|a| {
                    !matches!(a, engine::types::actions::GameAction::SelectCards { cards } if cards.is_empty())
                })
                .expect("ação legal"),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("o descarte não terminou");
}

fn play_land_offered(runner: &GameRunner, land: ObjectId) -> bool {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .any(|a| matches!(a, engine::types::actions::GameAction::PlayLand { object_id, .. } if object_id == land))
}

fn play_land(runner: &mut GameRunner, land: ObjectId) -> bool {
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(engine::types::actions::GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .is_ok()
}

/// CR 702.187c: descartado neste turno, o Oscorp sai do cemitério como a jogada
/// de terreno do turno, entra virado e o gatilho de "enters from a graveyard"
/// tira 2 de vida.
#[test]
fn oscorp_industries_is_played_from_the_graveyard_after_a_discard() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let oscorp = {
        let mut b = sc.add_land_to_hand(P0, "Oscorp Industries");
        b.from_oracle_text_with_keywords(&["Mayhem"], OSCORP);
        b.id()
    };
    let looter = sc
        .add_spell_to_hand_from_oracle(P0, "Careful Purge", true, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();

    discard_oscorp(&mut runner, looter);
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Graveyard);
    assert!(
        play_land_offered(&runner, oscorp),
        "o Oscorp é jogável do cemitério"
    );
    assert!(play_land(&mut runner, oscorp), "a jogada é aceita");
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Battlefield);
    assert!(runner.state().objects[&oscorp].tapped, "entra virado");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.life(P0),
        18,
        "perde 2 de vida ao entrar do cemitério"
    );
}

/// Controle: no cemitério sem ter sido descartado neste turno, o Oscorp não
/// pode ser jogado.
#[test]
fn oscorp_industries_not_discarded_this_turn_stays_in_the_graveyard() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let oscorp = {
        let mut b = sc.add_land_to_graveyard(P0, "Oscorp Industries");
        b.from_oracle_text_with_keywords(&["Mayhem"], OSCORP);
        b.id()
    };
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();

    assert!(!play_land_offered(&runner, oscorp));
    assert!(!play_land(&mut runner, oscorp));
    assert_eq!(runner.state().objects[&oscorp].zone, Zone::Graveyard);
    assert_eq!(runner.life(P0), 20);
}
