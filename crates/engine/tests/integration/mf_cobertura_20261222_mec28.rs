//! Cobertura MagicFinder, bloco mec28 (faixa C).
//!
//! - **Academy Loremaster**: "At the beginning of each player's draw step,
//!   that player may draw an additional card. If they do, spells they cast
//!   this turn cost {2} more to cast." O aumento vale para as mágicas do
//!   jogador da etapa, pelo turno (CR 601.2f, CR 608.2c, CR 611.2a).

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
