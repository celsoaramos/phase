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

// ---------------------------------------------------------------------------
// Crown of Doom: "{2}: Target player other than this artifact's owner gains
// control of it. Activate only during your turn." O alvo exclui o DONO (não o
// controlador) e "it" é o próprio artefato (CR 108.3, CR 115.1, CR 608.2k).
// ---------------------------------------------------------------------------

const CROWN_OF_DOOM: &str = "Whenever a creature attacks you or a planeswalker you control, it gets +2/+0 until end of turn.\n{2}: Target player other than this artifact's owner gains control of it. Activate only during your turn.";

/// Activates the Crown for the active player (with {2} in pool) and returns
/// the legal targets offered (or, with a single legal target, the one the
/// engine declared), after choosing the first.
fn activate_crown(
    runner: &mut GameRunner,
    crown: ObjectId,
) -> Vec<engine::types::ability::TargetRef> {
    let mut offered = Vec::new();
    runner
        .act(GameAction::ActivateAbility {
            source_id: crown,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("ativa a Crown");
    for _ in 0..20 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                // CR 601.2c: a slot with a single legal target is chosen
                // without a prompt; read the declared target off the stack.
                if offered.is_empty() {
                    offered = st.stack[0].ability().expect("habilidade").targets.clone();
                }
                GameAction::PassPriority
            }
            WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots[0].legal_targets.clone();
                GameAction::SelectTargets {
                    targets: vec![offered[0].clone()],
                }
            }
            other => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação para {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("a ativação não terminou");
}

fn colorless(n: usize) -> Vec<engine::types::mana::ManaUnit> {
    (0..n)
        .map(|_| {
            engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                Vec::new(),
            )
        })
        .collect()
}

/// O dono passa a coroa: só o oponente é alvo legal e passa a controlá-la.
#[test]
fn crown_of_doom_owner_gives_it_to_the_only_other_player() {
    use engine::types::ability::TargetRef;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    sc.with_mana_pool(P0, colorless(2));
    let crown = sc
        .add_artifact_from_oracle(P0, "Crown of Doom", CROWN_OF_DOOM)
        .id();
    let mut runner = sc.build();
    let offered = activate_crown(&mut runner, crown);
    assert_eq!(offered, vec![TargetRef::Player(P1)], "o dono não é alvo");
    assert_eq!(runner.state().objects[&crown].controller, P1);
}

/// Controle: com a coroa nas mãos do oponente, no turno dele o dono (P0)
/// continua excluído — o único alvo é o próprio controlador; o filtro lê o
/// dono, não o controlador.
#[test]
fn crown_of_doom_never_offers_its_owner_even_to_a_new_controller() {
    use engine::types::ability::TargetRef;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    sc.with_mana_pool(P0, colorless(2));
    sc.with_mana_pool(P1, colorless(2));
    let crown = sc
        .add_artifact_from_oracle(P0, "Crown of Doom", CROWN_OF_DOOM)
        .id();
    let mut runner = sc.build();
    activate_crown(&mut runner, crown);
    assert_eq!(runner.state().objects[&crown].controller, P1);
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let offered = activate_crown(&mut runner, crown);
    assert_eq!(
        offered,
        vec![TargetRef::Player(P1)],
        "o dono segue excluído"
    );
    assert_eq!(runner.state().objects[&crown].controller, P1);
}
