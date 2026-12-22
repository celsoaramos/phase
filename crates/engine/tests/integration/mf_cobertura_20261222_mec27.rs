//! Cobertura MagicFinder, faixa C (mec27), cartas jogadas pelo motor.
//!
//! - **Wayta, Trainer Prodigy**: "{2}{G}, {T}: Target creature you control
//!   fights another target creature. This ability costs {2} less to activate
//!   if it targets two creatures you control." O desconto conta os alvos
//!   escolhidos que casam com a classe (CR 115.1, CR 601.2c, CR 601.2f,
//!   CR 602.2b).
//! - **Battlefield Thaumaturge**: "Each instant and sorcery spell you cast
//!   costs {1} less to cast for each creature it targets." Conta só alvos
//!   criatura distintos da mágica (CR 115.3, CR 601.2c, CR 601.2f).
//! - **Hinata, Dawn-Crowned**: "Spells you cast cost {1} less to cast for each
//!   target. Spells your opponents cast cost {1} more to cast for each target."
//!   Um mesmo alvo escolhido duas vezes conta uma (CR 115.3, CR 601.2f).
//! - **Nemesis Phoenix**: "Activate only during the declare attackers step and
//!   only if you're attacking two or more opponents." Conta os oponentes que
//!   uma criatura sua está atacando agora (CR 508.6, CR 602.5).
//! - **Enthralling Hold**: "You can't choose an untapped creature as this
//!   spell's target as you cast it." A restrição vale só ao conjurar
//!   (CR 113.6e, CR 601.2c); na resolução o alvo é checado só pelo "Enchant
//!   creature" (CR 303.4a, CR 608.2b).
//! - **Enchanter's Bane**: "… to its controller unless that player sacrifices
//!   it." Quem paga é o controlador do alvo e o "it" é o próprio alvo
//!   (CR 118.12a, CR 701.21a, CR 115.1).
//! - **Commander Liara Portyr**: "spells you cast from exile this turn cost
//!   {X} less …, where X is the number of players being attacked" — o X é
//!   travado na resolução (CR 601.2f, CR 608.2h).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;

const WAYTA: &str = "Haste\n{2}{G}, {T}: Target creature you control fights another target creature. This ability costs {2} less to activate if it targets two creatures you control.\nIf a creature you control being dealt damage causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";

fn mana(kind: ManaType, n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(kind, ObjectId(0), false, Vec::new()))
        .collect()
}

/// Ativa a habilidade de luta de `wayta` escolhendo `picks` nos prompts de
/// alvo, na ordem, e resolve a pilha. `Err` quando a ativação é recusada.
fn activate_fight(
    runner: &mut GameRunner,
    wayta: ObjectId,
    picks: [ObjectId; 2],
) -> Result<(), String> {
    runner
        .act(GameAction::ActivateAbility {
            source_id: wayta,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .map_err(|e| format!("{e:?}"))?;
    let mut next = picks.iter();
    for _ in 0..30 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return Ok(()),
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(*next.next().expect("alvo pedido"))),
            },
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).map_err(|e| format!("{e:?}"))?;
    }
    panic!("a ativação não terminou");
}

struct Board {
    runner: GameRunner,
    wayta: ObjectId,
    bear: ObjectId,
    rival: ObjectId,
}

fn board(pool: Vec<ManaUnit>) -> Board {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let wayta = s
        .add_creature_from_oracle(P0, "Wayta, Trainer Prodigy", 1, 4, WAYTA)
        .id();
    let bear = s.add_creature(P0, "Test Bear", 3, 3).id();
    let rival = s.add_creature(P1, "Test Rival", 2, 2).id();
    s.with_mana_pool(P0, pool);
    Board {
        runner: s.build(),
        wayta,
        bear,
        rival,
    }
}

#[test]
fn wayta_fight_between_two_own_creatures_costs_only_green() {
    let Board {
        mut runner,
        wayta,
        bear,
        ..
    } = board(mana(ManaType::Green, 1));
    activate_fight(&mut runner, wayta, [bear, wayta])
        .expect("com dois alvos seus, {G} paga a habilidade");
    let state = runner.state();
    // Luta: o Urso (3/3) causa 3 à Wayta (1/4), que causa 1 ao Urso.
    assert_eq!(state.objects[&wayta].damage_marked, 3);
    assert_eq!(state.objects[&bear].damage_marked, 1);
    assert!(state.players[0].mana_pool.is_empty());
}

#[test]
fn wayta_fight_against_an_opponents_creature_pays_full_cost() {
    // Controle: mirando a criatura do oponente não há desconto; só {G} não paga.
    let Board {
        mut runner,
        wayta,
        bear,
        rival,
    } = board(mana(ManaType::Green, 1));
    // Sem como pagar {2}{G}, a ativação é desfeita: nada luta, nada é pago.
    let _ = activate_fight(&mut runner, wayta, [bear, rival]);
    let state = runner.state();
    assert_eq!(state.objects[&rival].damage_marked, 0);
    assert_eq!(state.objects[&bear].damage_marked, 0);
    assert!(!state.objects[&wayta].tapped);
    assert_eq!(state.players[0].mana_pool.total(), 1);

    let Board {
        mut runner,
        wayta,
        bear,
        rival,
    } = board(
        mana(ManaType::Green, 1)
            .into_iter()
            .chain(mana(ManaType::Colorless, 2))
            .collect(),
    );
    activate_fight(&mut runner, wayta, [bear, rival]).expect("{2}{G} paga a habilidade cheia");
    let state = runner.state();
    assert!(state.players[0].mana_pool.is_empty());
    // O Urso (3/3) causa 3 à rival (2/2), que causa 2 ao Urso.
    assert_eq!(state.objects[&bear].damage_marked, 2);
}

const THAUMATURGE: &str = "Each instant and sorcery spell you cast costs {1} less to cast for each creature it targets.\nHeroic — Whenever you cast a spell that targets this creature, this creature gains hexproof until end of turn.";
const HINATA: &str = "Flying, trample\nSpells you cast cost {1} less to cast for each target.\nSpells your opponents cast cost {1} more to cast for each target.";
/// Dois alvos de classes diferentes: uma criatura e um jogador.
const TAP_AND_DRAW: &str = "Tap target creature. Target player draws a card.";
/// Dois alvos criatura, que podem ser a mesma.
const PUMP_AND_TAP: &str = "Target creature gets +1/+1 until end of turn. Tap target creature.";

fn blue_spell_cost() -> engine::types::mana::ManaCost {
    engine::types::mana::ManaCost::Cost {
        shards: vec![engine::types::mana::ManaCostShard::Blue],
        generic: 2,
    }
}

/// Conjura `spell` escolhendo `picks` nos prompts de alvo e resolve a pilha.
/// Devolve se a mágica chegou a resolver (o feitiço foi ao cemitério).
fn cast_with_targets(runner: &mut GameRunner, spell: ObjectId, picks: &[TargetRef]) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    if runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err()
    {
        return false;
    }
    let mut next = picks.iter();
    for _ in 0..30 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(next.next().expect("alvo pedido").clone()),
            },
            other => panic!("prompt inesperado: {other:?}"),
        };
        if runner.act(action).is_err() {
            return false;
        }
    }
    runner.state().objects[&spell].zone == engine::types::zones::Zone::Graveyard
}

struct SpellBoard {
    runner: GameRunner,
    spell: ObjectId,
    bear: ObjectId,
    rival: ObjectId,
}

/// `caster` conjura um feitiço {2}{U} com `oracle`; P0 controla `static_card`.
fn spell_board(
    static_card: (&str, &str),
    caster: engine::types::player::PlayerId,
    oracle: &str,
    pool: Vec<ManaUnit>,
) -> SpellBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    s.add_creature_from_oracle(P0, static_card.0, 2, 2, static_card.1);
    let bear = s.add_creature(P0, "Test Bear", 3, 3).id();
    let rival = s.add_creature(P1, "Test Rival", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(caster, "Test Spell", false, oracle)
        .with_mana_cost(blue_spell_cost())
        .id();
    s.with_mana_pool(caster, pool);
    let mut runner = s.build();
    if caster == P1 {
        runner.state_mut().active_player = P1;
        runner.state_mut().priority_player = P1;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    }
    SpellBoard {
        runner,
        spell,
        bear,
        rival,
    }
}

fn blue_plus(n: usize) -> Vec<ManaUnit> {
    mana(ManaType::Blue, 1)
        .into_iter()
        .chain(mana(ManaType::Colorless, n))
        .collect()
}

#[test]
fn thaumaturge_discounts_one_per_creature_target_only() {
    // Uma criatura e um jogador como alvos: {1} a menos, sobra {1}{U}.
    let SpellBoard {
        mut runner,
        spell,
        rival,
        ..
    } = spell_board(
        ("Battlefield Thaumaturge", THAUMATURGE),
        P0,
        TAP_AND_DRAW,
        blue_plus(1),
    );
    assert!(cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(rival), TargetRef::Player(P0)],
    ));
    assert!(runner.state().objects[&rival].tapped);
    assert!(runner.state().players[0].mana_pool.is_empty());

    // Controle: o jogador alvo não conta; só {U} não paga {1}{U}.
    let SpellBoard {
        mut runner,
        spell,
        rival,
        ..
    } = spell_board(
        ("Battlefield Thaumaturge", THAUMATURGE),
        P0,
        TAP_AND_DRAW,
        blue_plus(0),
    );
    assert!(!cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(rival), TargetRef::Player(P0)],
    ));
    assert!(!runner.state().objects[&rival].tapped);
}

#[test]
fn thaumaturge_two_creature_targets_cost_only_blue() {
    let SpellBoard {
        mut runner,
        spell,
        bear,
        rival,
    } = spell_board(
        ("Battlefield Thaumaturge", THAUMATURGE),
        P0,
        PUMP_AND_TAP,
        blue_plus(0),
    );
    assert!(cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(bear), TargetRef::Object(rival)],
    ));
    assert!(runner.state().objects[&rival].tapped);
}

#[test]
fn hinata_counts_each_distinct_target_once() {
    // Dois alvos distintos (criatura e jogador): {2}{U} vira {U}.
    let SpellBoard {
        mut runner,
        spell,
        rival,
        ..
    } = spell_board(
        ("Hinata, Dawn-Crowned", HINATA),
        P0,
        TAP_AND_DRAW,
        blue_plus(0),
    );
    assert!(cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(rival), TargetRef::Player(P0)],
    ));
    assert!(runner.state().objects[&rival].tapped);

    // A mesma criatura nas duas instâncias de "target" conta uma vez: {1}{U}.
    let SpellBoard {
        mut runner,
        spell,
        rival,
        ..
    } = spell_board(
        ("Hinata, Dawn-Crowned", HINATA),
        P0,
        PUMP_AND_TAP,
        blue_plus(0),
    );
    assert!(!cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(rival), TargetRef::Object(rival)],
    ));
    let SpellBoard {
        mut runner,
        spell,
        rival,
        ..
    } = spell_board(
        ("Hinata, Dawn-Crowned", HINATA),
        P0,
        PUMP_AND_TAP,
        blue_plus(1),
    );
    assert!(cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(rival), TargetRef::Object(rival)],
    ));
    assert!(runner.state().objects[&rival].tapped);
}

#[test]
fn hinata_taxes_opponents_per_target() {
    // O oponente paga {2}{U} + {2}: com {4}{U} não basta.
    let SpellBoard {
        mut runner,
        spell,
        bear,
        ..
    } = spell_board(
        ("Hinata, Dawn-Crowned", HINATA),
        P1,
        TAP_AND_DRAW,
        blue_plus(3),
    );
    assert!(!cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(bear), TargetRef::Player(P1)],
    ));
    assert!(!runner.state().objects[&bear].tapped);

    let SpellBoard {
        mut runner,
        spell,
        bear,
        ..
    } = spell_board(
        ("Hinata, Dawn-Crowned", HINATA),
        P1,
        TAP_AND_DRAW,
        blue_plus(4),
    );
    assert!(cast_with_targets(
        &mut runner,
        spell,
        &[TargetRef::Object(bear), TargetRef::Player(P1)],
    ));
    assert!(runner.state().objects[&bear].tapped);
    assert!(runner.state().players[1].mana_pool.is_empty());
}

const NEMESIS_PHOENIX: &str = "Flying\n{2}{R}: Return this card from your graveyard to the battlefield tapped and attacking. Activate only during the declare attackers step and only if you're attacking two or more opponents.";

/// Partida de três: P0 ataca com duas criaturas, P1 e P2 (`split`) ou só P1.
/// Devolve o runner com prioridade na etapa de declarar atacantes e a Fênix
/// no cemitério.
fn phoenix_board(split: bool) -> (GameRunner, ObjectId, [ObjectId; 2]) {
    use engine::game::combat::{build_declare_attackers_waiting_for, AttackTarget};
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut s = GameScenario::new_n_player(3, 11);
    s.at_phase(Phase::DeclareAttackers);
    for p in 0..3 {
        s.with_library_top(PlayerId(p), &["Island"; 4]);
    }
    let a = s.add_creature(P0, "Raider A", 2, 2).id();
    let b = s.add_creature(P0, "Raider B", 2, 2).id();
    let phoenix = {
        let mut card = s.add_creature_to_graveyard(P0, "Nemesis Phoenix", 2, 2);
        card.from_oracle_text(NEMESIS_PHOENIX);
        card.id()
    };
    s.with_mana_pool(
        P0,
        mana(ManaType::Red, 1)
            .into_iter()
            .chain(mana(ManaType::Colorless, 2))
            .collect(),
    );
    let mut runner = s.build();
    let prompt = build_declare_attackers_waiting_for(runner.state());
    runner.state_mut().waiting_for = prompt;
    let second = if split { p2 } else { P1 };
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![
                (a, AttackTarget::Player(P1)),
                (b, AttackTarget::Player(second)),
            ],
            bands: vec![],
        })
        .expect("declara os atacantes");
    for _ in 0..10 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    (runner, phoenix, [a, b])
}

fn activate_phoenix(runner: &mut GameRunner, phoenix: ObjectId) -> bool {
    if runner
        .act(GameAction::ActivateAbility {
            source_id: phoenix,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err()
    {
        return false;
    }
    for _ in 0..10 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            // CR 508.4: quem a controla escolhe quem a Fênix está atacando.
            WaitingFor::EntryAttackTargetChoice { valid_targets, .. } => {
                GameAction::ChooseEntryAttackTarget {
                    target: valid_targets[0],
                }
            }
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    runner.state().objects[&phoenix].zone == engine::types::zones::Zone::Battlefield
}

#[test]
fn nemesis_phoenix_returns_when_attacking_two_opponents() {
    let (mut runner, phoenix, _) = phoenix_board(true);
    assert!(activate_phoenix(&mut runner, phoenix));
    let state = runner.state();
    assert!(state.objects[&phoenix].tapped);
    assert!(state.combat.as_ref().is_some_and(|combat| combat
        .attackers
        .iter()
        .any(|info| info.object_id == phoenix)));
}

#[test]
fn nemesis_phoenix_stays_when_attacking_one_opponent() {
    // Controle: dois atacantes no mesmo oponente não bastam.
    let (mut runner, phoenix, _) = phoenix_board(false);
    assert!(!activate_phoenix(&mut runner, phoenix));
    assert_eq!(
        runner.state().objects[&phoenix].zone,
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(runner.state().players[0].mana_pool.total(), 3);
}

const ENTHRALLING_HOLD: &str = "Enchant creature\nYou can't choose an untapped creature as this spell's target as you cast it.\nYou control enchanted creature.";

/// P0 com Enthralling Hold na mão e {3}{U}{U}; P1 controla `bear` (virado
/// quando `bear_tapped`) e `rival` (desvirado).
fn hold_board(bear_tapped: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 4]);
    }
    let hold = s
        .add_enchantment_to_hand_from_oracle(P0, "Enthralling Hold", "")
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant"], ENTHRALLING_HOLD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 3,
        })
        .id();
    let bear = s.add_creature(P1, "Bear", 2, 2).id();
    let rival = s.add_creature(P1, "Rival", 3, 3).id();
    s.with_mana_pool(
        P0,
        mana(ManaType::Blue, 2)
            .into_iter()
            .chain(mana(ManaType::Colorless, 3))
            .collect(),
    );
    let mut runner = s.build();
    runner.state_mut().objects.get_mut(&bear).unwrap().tapped = bear_tapped;
    (runner, hold, bear, rival)
}

fn begin_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..10 {
        let st = runner.state();
        match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return,
            WaitingFor::Priority { .. } => runner.act(GameAction::PassPriority).expect("passa"),
            other => panic!("prompt inesperado: {other:?}"),
        };
    }
}

/// Só a criatura virada pode ser escolhida ao conjurar; desvirá-la depois,
/// com a Aura já na pilha, não a torna ilegal (CR 601.2c, CR 608.2b).
#[test]
fn enthralling_hold_targets_only_a_tapped_creature_as_cast() {
    let (mut runner, hold, bear, rival) = hold_board(true);
    assert!(begin_cast(&mut runner, hold));
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        assert!(runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(rival)),
            })
            .is_err());
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bear)),
            })
            .expect("a criatura virada é escolhível");
    }
    assert_eq!(runner.state().stack.len(), 1);
    // O alvo desvira antes da resolução: a Aura resolve mesmo assim.
    runner.state_mut().objects.get_mut(&bear).unwrap().tapped = false;
    resolve_stack(&mut runner);
    let state = runner.state();
    assert_eq!(
        state.objects[&hold].zone,
        engine::types::zones::Zone::Battlefield
    );
    assert_eq!(
        state.objects[&hold].attached_to,
        Some(engine::game::game_object::AttachTarget::Object(bear))
    );
    assert_eq!(state.objects[&bear].controller, P0);
    assert_eq!(state.objects[&rival].controller, P1);
}

/// Controle: sem criatura virada não há alvo, e o conjurar é recusado.
#[test]
fn enthralling_hold_cannot_be_cast_on_an_untapped_creature() {
    let (mut runner, hold, bear, _) = hold_board(false);
    let card_id = runner.state().objects[&hold].card_id;
    let error = runner
        .act(GameAction::CastSpell {
            object_id: hold,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect_err("nenhuma criatura virada para mirar");
    assert!(
        error.to_string().contains("No legal targets for Aura"),
        "{error}"
    );
    assert_eq!(runner.state().objects[&bear].controller, P1);
}

const ENCHANTERS_BANE: &str = "At the beginning of your end step, target enchantment deals damage equal to its mana value to its controller unless that player sacrifices it.";

/// P0 controla Enchanter's Bane ({1}{R}); P1 controla um encantamento {2}{W}.
/// Avança até a etapa final de P0 mirando o encantamento de P1 e devolve o
/// prompt do "a menos que".
fn bane_board() -> (GameRunner, ObjectId) {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 4]);
    }
    s.add_enchantment_from_oracle(P0, "Enchanter's Bane", ENCHANTERS_BANE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        });
    let ward = s
        .add_enchantment_from_oracle(P1, "Glowing Ward", "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 2,
        })
        .id();
    let mut runner = s.build();
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P1, "quem paga é o controlador do alvo");
                return (runner, ward);
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(ward)),
                    })
                    .expect("mira o encantamento de P1")
            }
            WaitingFor::Priority { .. } => runner.act(GameAction::PassPriority).expect("passa"),
            other => panic!("prompt inesperado: {other:?}"),
        };
    }
    panic!("o gatilho da etapa final não pediu o pagamento");
}

/// P1 sacrifica o próprio encantamento mirado e não toma dano.
#[test]
fn enchanters_bane_controller_may_sacrifice_the_target() {
    let (mut runner, ward) = bane_board();
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("P1 aceita sacrificar");
    // Com um único permanente elegível (o alvo) a escolha pode ser direta.
    if let WaitingFor::WardSacrificeChoice { permanents, .. } = runner.state().waiting_for.clone() {
        assert_eq!(
            permanents,
            vec![ward],
            "só o encantamento mirado pode ser sacrificado"
        );
        runner
            .act(GameAction::SelectCards { cards: vec![ward] })
            .expect("sacrifica");
    }
    let state = runner.state();
    assert_eq!(
        state.objects[&ward].zone,
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(state.players[1].life, 20);
}

/// Controle: P1 recusa e toma dano igual ao valor de mana do alvo (3).
#[test]
fn enchanters_bane_deals_mana_value_damage_when_declined() {
    let (mut runner, ward) = bane_board();
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("P1 recusa");
    let state = runner.state();
    assert_eq!(
        state.objects[&ward].zone,
        engine::types::zones::Zone::Battlefield
    );
    assert_eq!(state.players[1].life, 17);
}

const LIARA: &str = "Whenever you attack, spells you cast from exile this turn cost {X} less to cast, where X is the number of players being attacked. Exile the top X cards of your library. Until end of turn, you may cast spells from among those exiled cards.";

/// Partida de três: P0 controla Liara e ataca um oponente (`split = false`)
/// ou dois (`split = true`). O topo do grimório é uma mágica instantânea
/// {3}{R} seguida de uma ilha; P0 tem só duas manas. Devolve o estado depois
/// de o gatilho resolver, com a mágica.
fn liara_board(split: bool) -> (GameRunner, ObjectId) {
    use engine::game::combat::{build_declare_attackers_waiting_for, AttackTarget};
    use engine::types::mana::{ManaCost, ManaCostShard};
    use engine::types::player::PlayerId;
    let mut s = GameScenario::new_n_player(3, 11);
    s.at_phase(Phase::DeclareAttackers);
    for p in 0..3 {
        s.with_library_top(PlayerId(p), &["Island"; 4]);
    }
    let lesson = {
        let mut card = s.add_spell_to_library_top(P0, "Fiery Lesson", true);
        card.from_oracle_text("You gain 2 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 3,
            });
        card.id()
    };
    s.add_creature_from_oracle(P0, "Commander Liara Portyr", 3, 3, LIARA);
    let a = s.add_creature(P0, "Raider A", 2, 2).id();
    let b = s.add_creature(P0, "Raider B", 2, 2).id();
    s.with_mana_pool(
        P0,
        mana(ManaType::Red, 1)
            .into_iter()
            .chain(mana(ManaType::Colorless, 1))
            .collect(),
    );
    let mut runner = s.build();
    let prompt = build_declare_attackers_waiting_for(runner.state());
    runner.state_mut().waiting_for = prompt;
    let second = if split { PlayerId(2) } else { P1 };
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![
                (a, AttackTarget::Player(P1)),
                (b, AttackTarget::Player(second)),
            ],
            bands: vec![],
        })
        .expect("declara os atacantes");
    resolve_stack(&mut runner);
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    (runner, lesson)
}

/// Atacando dois oponentes, X = 2: duas cartas vão para o exílio e a mágica
/// {3}{R} exilada custa {1}{R}, paga com as duas manas (CR 601.2f, CR 608.2h).
#[test]
fn liara_two_opponents_exiles_two_and_discounts_two() {
    use engine::types::zones::Zone;
    let (mut runner, lesson) = liara_board(true);
    let state = runner.state();
    assert_eq!(state.objects[&lesson].zone, Zone::Exile);
    let exiled = state
        .exile
        .iter()
        .filter(|id| state.objects[id].owner == P0)
        .count();
    assert_eq!(exiled, 2, "X = 2 cartas exiladas");
    assert!(
        begin_cast(&mut runner, lesson),
        "conjura do exílio com desconto"
    );
    resolve_stack(&mut runner);
    assert_eq!(runner.state().players[0].life, 22);
}

/// Controle: atacando um oponente só, X = 1: uma carta vai para o exílio e a
/// mágica custa {2}{R}, que duas manas não pagam.
#[test]
fn liara_one_opponent_discounts_only_one() {
    use engine::types::zones::Zone;
    let (mut runner, lesson) = liara_board(false);
    let state = runner.state();
    assert_eq!(state.objects[&lesson].zone, Zone::Exile);
    let exiled = state
        .exile
        .iter()
        .filter(|id| state.objects[id].owner == P0)
        .count();
    assert_eq!(exiled, 1, "X = 1 carta exilada");
    let _ = begin_cast(&mut runner, lesson);
    assert_ne!(
        runner.state().objects[&lesson].zone,
        Zone::Stack,
        "{{2}}{{R}} não cabe em duas manas"
    );
    assert_eq!(runner.state().players[0].life, 20);
}

/// O desconto é um efeito da habilidade já resolvida: continua valendo mesmo
/// que Liara deixe o campo de batalha depois (CR 611.2a).
#[test]
fn liara_discount_outlives_liara_leaving() {
    use engine::types::zones::Zone;
    let (mut runner, lesson) = liara_board(true);
    let liara = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Commander Liara Portyr")
        .expect("Liara no campo");
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), liara, Zone::Graveyard, &mut events);
    assert!(
        begin_cast(&mut runner, lesson),
        "o desconto sobrevive à saída de Liara"
    );
    resolve_stack(&mut runner);
    assert_eq!(runner.state().players[0].life, 22);
}
