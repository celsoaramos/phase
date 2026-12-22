//! Cobertura MagicFinder, bloco mec28 (faixa C).
//!
//! - **Academy Loremaster**: "At the beginning of each player's draw step,
//!   that player may draw an additional card. If they do, spells they cast
//!   this turn cost {2} more to cast." O aumento vale para as mágicas do
//!   jogador da etapa, pelo turno (CR 601.2f, CR 608.2c, CR 611.2a).
//! - **Myth Unbound**: "Your commander costs {1} less to cast for each time
//!   it's been cast from the command zone this game" conta só as conjurações
//!   daquele comandante (CR 601.2f, CR 903.8), e "Whenever your commander is
//!   put into the command zone from anywhere, draw a card" dispara na volta
//!   para a zona de comando (CR 903.9a, CR 603.2).
//! - **Selenia, the Cursed Heart**: a Maldição criada quando ela morre encanta
//!   o oponente, e "If enchanted player would lose life, they lose twice that
//!   much life instead" dobra só a perda de vida desse jogador (CR 303.4m,
//!   CR 614.1a).
//! - **Blazing Torch** e **Ninja's Kunai**: na habilidade concedida "Sacrifice
//!   <equipamento>: <equipamento> deals N damage to any target", o equipamento
//!   sacrificado é a fonte do dano, lida pela última informação conhecida
//!   (CR 201.5a, CR 113.7a, CR 608.2h).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;

const ACADEMY_LOREMASTER: &str = "At the beginning of each player's draw step, that player may draw an additional card. If they do, spells they cast this turn cost {2} more to cast.";

/// P0 controla Academy Loremaster; P1 tem três Montanhas e uma instantânea
/// {R} na mão. Avança da etapa final de P0 até a etapa de compra de P1,
/// responde ao "may draw" com `accept` e devolve o jogo com prioridade de P1.
fn loremaster_board(accept: bool) -> (GameRunner, ObjectId, [ObjectId; 3]) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    s.add_creature_from_oracle(P0, "Academy Loremaster", 2, 3, ACADEMY_LOREMASTER);
    let lands = [
        s.add_basic_land(P1, ManaColor::Red),
        s.add_basic_land(P1, ManaColor::Red),
        s.add_basic_land(P1, ManaColor::Red),
    ];
    let spark = {
        let mut card = s.add_spell_to_hand(P1, "Kindled Spark", true);
        card.from_oracle_text("You gain 1 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 0,
            });
        card.id()
    };
    let mut runner = s.build();
    let mut answered = false;
    for _ in 0..40 {
        let st = runner.state();
        if answered
            && st.phase == Phase::Draw
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { player } if player == P1)
        {
            return (runner, spark, lands);
        }
        let action = match &st.waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P1, "quem decide comprar é o jogador da etapa");
                answered = true;
                GameAction::DecideOptionalEffect { accept }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("avança");
    }
    panic!("não chegou à etapa de compra de P1 com a escolha respondida");
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura");
}

fn tapped(runner: &GameRunner, lands: &[ObjectId]) -> usize {
    lands
        .iter()
        .filter(|id| runner.state().objects[id].tapped)
        .count()
}

/// P1 compra a carta extra: a mágica {R} passa a custar {2}{R} e vira as três
/// Montanhas.
#[test]
fn academy_loremaster_taxes_the_drawing_players_spells() {
    let (mut runner, spark, lands) = loremaster_board(true);
    let hand_before = runner.state().players[1].hand.len();
    assert!(hand_before >= 3, "comprou a carta normal e a extra");
    cast(&mut runner, spark);
    assert_eq!(tapped(&runner, &lands), 3, "pagou {{2}}{{R}}");
}

/// Controle: P1 recusa a compra extra e a mesma mágica custa só {R}.
#[test]
fn academy_loremaster_no_tax_when_the_draw_is_declined() {
    let (mut runner, spark, lands) = loremaster_board(false);
    cast(&mut runner, spark);
    assert_eq!(tapped(&runner, &lands), 1, "pagou só {{R}}");
}

const MYTH_UNBOUND: &str = "Your commander costs {1} less to cast for each time it's been cast from the command zone this game.\nWhenever your commander is put into the command zone from anywhere, draw a card.";

/// P0 tem Myth Unbound, sete Florestas e dois comandantes {3} na zona de
/// comando; o primeiro já foi conjurado de lá duas vezes. Conjura `which`
/// (0 = o já conjurado, 1 = o novo) e devolve quantas Florestas virou.
fn myth_unbound_lands_for(which: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    s.add_enchantment_from_oracle(P0, "Myth Unbound", MYTH_UNBOUND);
    let lands: Vec<ObjectId> = (0..7)
        .map(|_| s.add_basic_land(P0, ManaColor::Green))
        .collect();
    let commanders: Vec<ObjectId> = ["Veteran Warden", "Fresh Warden"]
        .into_iter()
        .map(|name| {
            let id = {
                let mut card = s.add_creature_to_hand(P0, name, 3, 3);
                card.with_mana_cost(ManaCost::Cost {
                    shards: vec![],
                    generic: 3,
                });
                card.id()
            };
            s.with_commander(id);
            id
        })
        .collect();
    let mut runner = s.build();
    runner.state_mut().format_config.command_zone = true;
    runner
        .state_mut()
        .commander_cast_count
        .insert(commanders[0], 2);
    cast(&mut runner, commanders[which]);
    assert!(
        !matches!(
            runner.state().objects[&commanders[which]].zone,
            engine::types::zones::Zone::Command
        ),
        "o comandante foi conjurado"
    );
    tapped(&runner, &lands)
}

/// Já conjurado duas vezes: {3} + taxa {4} − {2} = 5 manas.
#[test]
fn myth_unbound_discounts_each_previous_command_zone_cast() {
    assert_eq!(myth_unbound_lands_for(0), 5);
}

/// Controle: o outro comandante nunca saiu da zona de comando; as conjurações
/// do primeiro não o barateiam (custa {3}).
#[test]
fn myth_unbound_counts_only_that_commanders_casts() {
    assert_eq!(myth_unbound_lands_for(1), 3);
}

/// O comandante de P0 em campo é destruído; P0 responde à escolha de zona de
/// comando com `to_command` e devolve quantas cartas a mão ganhou.
fn myth_unbound_cards_drawn(to_command: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    s.add_enchantment_from_oracle(P0, "Myth Unbound", MYTH_UNBOUND);
    let commander = s.add_creature(P0, "Veteran Warden", 3, 3).commander().id();
    let removal = {
        let mut card = s.add_spell_to_hand(P0, "Clean Cut", false);
        card.from_oracle_text("Destroy target creature.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 0,
            });
        card.id()
    };
    let mut runner = s.build();
    runner.state_mut().format_config.command_zone = true;
    let card_id = runner.state().objects[&removal].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: removal,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura");
    let hand_before = runner.state().players[0].hand.len();
    let mut answered = false;
    for _ in 0..20 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(commander)),
            },
            WaitingFor::CommanderZoneChoice { .. } => {
                answered = true;
                GameAction::DecideOptionalEffect { accept: to_command }
            }
            WaitingFor::Priority { .. } if st.stack.is_empty() && answered => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("avança");
    }
    assert!(answered, "a escolha da zona de comando foi oferecida");
    runner.state().players[0].hand.len() - hand_before
}

/// O comandante volta para a zona de comando: Myth Unbound compra uma carta.
#[test]
fn myth_unbound_draws_when_commander_returns_to_command_zone() {
    assert_eq!(myth_unbound_cards_drawn(true), 1);
}

/// Controle: P0 deixa o comandante no cemitério; nada dispara.
#[test]
fn myth_unbound_no_draw_when_commander_stays_in_graveyard() {
    assert_eq!(myth_unbound_cards_drawn(false), 0);
}

const BLAZING_TORCH: &str = "Equipped creature can't be blocked by Vampires or Zombies.\nEquipped creature has \"{T}, Sacrifice Blazing Torch: Blazing Torch deals 2 damage to any target.\"\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)";
const NINJAS_KUNAI: &str = "Equipped creature has \"{1}, {T}, Sacrifice Ninja's Kunai: Ninja's Kunai deals 3 damage to any target.\"\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)";

/// P0 tem um Portador 2/2 com vínculo com a vida e toque mortífero, equipado
/// com `name`, e `lands` Florestas; P1 tem uma Muralha 4/4. Devolve o jogo, o
/// Portador, o equipamento, a Muralha e o índice da habilidade concedida.
fn equipped_bearer(
    name: &str,
    oracle: &str,
    lands: usize,
) -> (GameRunner, ObjectId, ObjectId, ObjectId, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let host = s
        .add_creature(P0, "Portador", 2, 2)
        .lifelink()
        .deathtouch()
        .id();
    let equipment = s
        .add_artifact_from_oracle(P0, name, oracle)
        .with_subtypes(vec!["Equipment"])
        .id();
    for _ in 0..lands {
        s.add_basic_land(P0, ManaColor::Green);
    }
    let wall = s.add_creature(P1, "Muralha", 4, 4).id();
    let mut runner = s.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), equipment, host);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let index = runner.state().objects[&host]
        .abilities
        .iter()
        .position(|a| a.cost.is_some())
        .expect("o Portador recebe a habilidade do equipamento");
    (runner, host, equipment, wall, index)
}

/// A Tocha é sacrificada e é ela quem causa o dano (CR 201.5a, CR 113.7a,
/// CR 608.2h): sem o vínculo com a vida nem o toque mortífero do Portador, a
/// Muralha fica com 2 de dano e P0 não ganha vida.
#[test]
fn blazing_torch_deals_the_damage_itself_after_being_sacrificed() {
    let (mut runner, host, torch, wall, index) = equipped_bearer("Blazing Torch", BLAZING_TORCH, 0);
    let outcome = runner
        .activate(host, index)
        .target_object(wall)
        .pay_with(&[torch])
        .resolve();
    assert_eq!(
        outcome.zone_of(torch),
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(
        outcome.zone_of(wall),
        engine::types::zones::Zone::Battlefield
    );
    assert_eq!(runner.state().objects[&wall].damage_marked, 2);
    assert_eq!(runner.life(P0), 20, "a Tocha não tem vínculo com a vida");
    assert!(runner.state().objects[&host].tapped);
}

/// Controle da medida: a mesma habilidade impressa no próprio Portador faz
/// dele a fonte, e o toque mortífero e o vínculo com a vida valem.
#[test]
fn a_bearer_sourced_ping_carries_its_lifelink_and_deathtouch() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let host = s
        .add_creature_from_oracle(
            P0,
            "Portador Feroz",
            2,
            2,
            "{T}: This creature deals 2 damage to any target.",
        )
        .lifelink()
        .deathtouch()
        .id();
    let wall = s.add_creature(P1, "Muralha", 4, 4).id();
    let mut runner = s.build();
    let outcome = runner.activate(host, 0).target_object(wall).resolve();
    assert_eq!(outcome.zone_of(wall), engine::types::zones::Zone::Graveyard);
    assert_eq!(runner.life(P0), 22);
}

/// Ninja's Kunai: paga {1}, vira o Portador e sacrifica a Kunai, que causa 3
/// de dano por conta própria.
#[test]
fn ninjas_kunai_deals_three_damage_itself() {
    let (mut runner, host, kunai, wall, index) = equipped_bearer("Ninja's Kunai", NINJAS_KUNAI, 1);
    let outcome = runner
        .activate(host, index)
        .target_object(wall)
        .pay_with(&[kunai])
        .resolve();
    assert_eq!(
        outcome.zone_of(kunai),
        engine::types::zones::Zone::Graveyard
    );
    assert_eq!(
        outcome.zone_of(wall),
        engine::types::zones::Zone::Battlefield
    );
    assert_eq!(runner.state().objects[&wall].damage_marked, 3);
    assert_eq!(runner.life(P0), 20);
}

/// Controle: sem mana para o {1}, a habilidade não é ativada e a Kunai fica.
#[test]
fn ninjas_kunai_needs_its_mana() {
    let (mut runner, host, kunai, _wall, index) = equipped_bearer("Ninja's Kunai", NINJAS_KUNAI, 0);
    let _ = runner.act(GameAction::ActivateAbility {
        source_id: host,
        ability_index: index,
        payment_mode: CastPaymentMode::Auto,
    });
    assert_eq!(
        runner.state().objects[&kunai].zone,
        engine::types::zones::Zone::Battlefield
    );
    assert!(!runner.state().objects[&host].tapped);
}

const SELENIA: &str = "Flying, lifelink\nIf you would gain life, you gain twice that much life instead.\nWhen Selenia dies, create a legendary black Aura Curse enchantment token named Selenia's Curse attached to target opponent. The token has enchant player and \"If enchanted player would lose life, they lose twice that much life instead.\"";

/// Passa a prioridade até a pilha esvaziar, mirando P1 em todo alvo pedido.
fn drain_stack_targeting_p1(runner: &mut GameRunner) {
    for _ in 0..20 {
        let st = runner.state();
        match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::TargetRef::Player(P1)),
                    })
                    .expect("alvo P1");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    panic!("a pilha não esvaziou");
}

/// P0 controla a Selenia e tem na mão uma remoção e um "Target player loses 3
/// life."; a Selenia morre e a Maldição entra encantando P1. Devolve o jogo, a
/// mágica de perda de vida e a Maldição.
fn selenia_after_death() -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let selenia = s
        .add_creature_from_oracle(P0, "Selenia, the Cursed Heart", 2, 5, SELENIA)
        .id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Remoção", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let drain = s
        .add_spell_to_hand_from_oracle(P0, "Dreno", true, "Target player loses 3 life.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&kill].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: kill,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura a remoção");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(engine::types::TargetRef::Object(selenia)),
            })
            .expect("mira a Selenia");
    }
    drain_stack_targeting_p1(&mut runner);
    let curse = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Selenia's Curse")
        .expect("a Maldição foi criada");
    (runner, drain, curse)
}

fn cast_drain(runner: &mut GameRunner, drain: ObjectId, target: engine::types::player::PlayerId) {
    let card_id = runner.state().objects[&drain].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: drain,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura o dreno");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(engine::types::TargetRef::Player(target)),
            })
            .expect("mira o jogador");
    }
    drain_stack_targeting_p1(runner);
}

/// A Maldição encanta P1, e a perda de vida de P1 dobra: 3 vira 6
/// (CR 303.4m, CR 614.1a).
#[test]
fn selenias_curse_doubles_the_enchanted_players_life_loss() {
    let (mut runner, drain, curse) = selenia_after_death();
    assert_eq!(
        runner.state().objects[&curse].attached_to,
        Some(engine::game::game_object::AttachTarget::Player(P1))
    );
    cast_drain(&mut runner, drain, P1);
    assert_eq!(runner.life(P1), 14);
}

/// Controle: a Maldição não encanta P0, então a perda de vida dele não dobra.
#[test]
fn selenias_curse_leaves_other_players_life_loss_alone() {
    let (mut runner, drain, _curse) = selenia_after_death();
    cast_drain(&mut runner, drain, P0);
    assert_eq!(runner.life(P0), 17);
    assert_eq!(runner.life(P1), 20);
}
