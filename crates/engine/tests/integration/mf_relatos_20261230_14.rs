//! Relatos da mesa de 30/12/2026 (rodada das 14h UTC).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const ESTRIDS_INVOCATION: &str = "You may have this enchantment enter as a copy of an enchantment you control, except it has \"At the beginning of your upkeep, you may exile this enchantment. If you do, return it to the battlefield under its owner's control.\"";
const PHYREXIAN_ARENA: &str = "At the beginning of your upkeep, you draw a card and lose 1 life.";
const HOWLING_MINE_LIKE: &str = "At the beginning of your end step, you gain 1 life.";

/// Responde a tudo até a pilha esvaziar: aceita as opções e copia `copy`.
fn answer_all(runner: &mut GameRunner, copy: Option<ObjectId>) -> usize {
    let mut copies = 0;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ReplacementChoice { .. } => GameAction::ChooseReplacement {
                index: usize::from(copy.is_none()),
            },
            WaitingFor::CopyTargetChoice { valid_targets, .. } => {
                copies += 1;
                let target = copy.expect("only an accepted copy asks what to copy");
                assert!(valid_targets.contains(&target), "{valid_targets:?}");
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return copies,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("the answer is legal");
    }
    panic!("the entry never settled");
}

fn board(copy: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let arena = scenario
        .add_enchantment_from_oracle(P0, "Phyrexian Arena", PHYREXIAN_ARENA)
        .id();
    let other = scenario
        .add_enchantment_from_oracle(P0, "Quiet Shrine", HOWLING_MINE_LIKE)
        .id();
    scenario.add_enchantment_from_oracle(P1, "Their Arena", PHYREXIAN_ARENA);
    let invocation = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Estrid's Invocation", ESTRIDS_INVOCATION)
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&invocation].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: invocation,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the enchantment is castable");
    let copies = answer_all(&mut runner, copy.then_some(arena));
    (runner, invocation, arena, other, copies)
}

/// Relato fe24329b: a Estrid's Invocation entrava como ela mesma, sem perguntar o que copiar,
/// e já com a habilidade de se exilar (CR 614.1c, CR 707.9a).
#[test]
fn estrids_invocation_asks_and_enters_as_the_copy() {
    let (runner, invocation, _, _, copies) = board(true);
    assert_eq!(copies, 1);
    let object = &runner.state().objects[&invocation];
    assert_eq!(object.zone, Zone::Battlefield);
    assert_eq!(object.name, "Phyrexian Arena");
    assert!(object
        .card_types
        .core_types
        .contains(&CoreType::Enchantment));
    // O gatilho copiado e o da exceção.
    assert_eq!(object.trigger_definitions.iter_unchecked().count(), 2);
}

#[test]
fn estrids_invocation_declined_has_no_ability() {
    let (runner, invocation, ..) = board(false);
    let object = &runner.state().objects[&invocation];
    assert_eq!(object.zone, Zone::Battlefield);
    assert_eq!(object.name, "Estrid's Invocation");
    assert_eq!(object.trigger_definitions.iter_unchecked().count(), 0);
}

/// Na manutenção ela sai, volta e escolhe de novo o que copiar.
#[test]
fn estrids_invocation_returns_and_copies_something_else() {
    let (mut runner, invocation, _, other, _) = board(true);
    for _ in 0..200 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::Upkeep && state.turn_number > 1 {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("an answer"),
        };
        runner.act(action).expect("legal");
    }
    assert_eq!(
        answer_all(&mut runner, Some(other)),
        1,
        "asked again on return"
    );
    let object = &runner.state().objects[&invocation];
    assert_eq!(object.zone, Zone::Battlefield);
    assert_eq!(object.name, "Quiet Shrine");
}
