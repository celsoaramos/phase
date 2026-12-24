//! Cobertura da faixa C (mec35).
//!
//! - Stunning Reversal: a mágica cria um escudo de uma vez só — "The next time
//!   you would lose the game this turn, instead …" (CR 614.1a + CR 614.5 +
//!   CR 611.2a). A derrota por vida 0 (CR 104.3b + CR 704.5a) é substituída por
//!   comprar sete cards e a vida virar 1; uma segunda derrota no mesmo turno
//!   acontece, e o escudo acaba com o turno (CR 514.2).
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
