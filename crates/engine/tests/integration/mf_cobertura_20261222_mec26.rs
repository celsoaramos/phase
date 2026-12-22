//! Cobertura MagicFinder, faixa C (mec26), cartas jogadas pelo motor.
//!
//! - **Wonderscape Sage**: "{T}, Return a land you control to its owner's
//!   hand: Draw a card. Then discard a card unless that land had a nonbasic
//!   land type." O terreno devolvido como custo é lido com as características
//!   do momento do pagamento (CR 205.3i, CR 608.2k, CR 602.2).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const WONDERSCAPE_SAGE: &str = "Flying\n{T}, Return a land you control to its owner's hand: Draw a card. Then discard a card unless that land had a nonbasic land type.";

/// Answers prompts until the stack is empty: pays the return cost with
/// `land`, discards the first offered card. Returns whether a discard was
/// asked for.
fn resolve_activation(runner: &mut GameRunner, land: ObjectId) -> bool {
    let mut discarded = false;
    for _ in 0..30 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            return discarded;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::PayCost { choices, .. } => {
                assert!(choices.contains(&land), "o terreno é pagável: {choices:?}");
                GameAction::SelectCards { cards: vec![land] }
            }
            other => {
                if format!("{other:?}").contains("Discard") {
                    discarded = true;
                }
                engine::ai_support::legal_actions(st)
                    .into_iter()
                    .find(|a| !matches!(a, GameAction::SelectCards { cards } if cards.is_empty()))
                    .expect("ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("a ativação não terminou");
}

/// Activates the Sage returning a land with `subtypes`. Returns (asked to
/// discard, cards in P0's graveyard, the land's zone).
fn wonderscape_sage(subtypes: Vec<&str>) -> (bool, usize, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E"]);
    let sage = sc
        .add_creature(P0, "Wonderscape Sage", 1, 3)
        .from_oracle_text_with_keywords(&["Flying"], WONDERSCAPE_SAGE)
        .id();
    let land = sc
        .add_land(P0, "Returned Land")
        .with_subtypes(subtypes)
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&sage)
        .unwrap()
        .summoning_sick = false;
    let graveyard_before = runner.state().players[0].graveyard.len();
    let result = runner
        .act(GameAction::ActivateAbility {
            source_id: sage,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("ativa o Sage");
    let _ = result;
    let asked = resolve_activation(&mut runner, land);
    let st = runner.state();
    (
        asked,
        st.players[0].graveyard.len() - graveyard_before,
        st.objects[&land].zone,
    )
}

/// Um Deserto tem tipo de terreno não-básico: compra sem descartar.
#[test]
fn wonderscape_sage_keeps_the_card_when_the_land_had_a_nonbasic_type() {
    assert_eq!(wonderscape_sage(vec!["Desert"]), (false, 0, Zone::Hand));
}

/// Controle: uma Floresta (tipo básico) e um terreno sem tipo obrigam o
/// descarte.
#[test]
fn wonderscape_sage_discards_after_returning_a_basic_typed_or_untyped_land() {
    assert_eq!(wonderscape_sage(vec!["Forest"]), (true, 1, Zone::Hand));
    assert_eq!(wonderscape_sage(vec![]), (true, 1, Zone::Hand));
}
