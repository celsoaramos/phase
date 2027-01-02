//! CR 111.1 + CR 608.2c + CR 122.1b: Invoke the Ancients — "Create two 4/5
//! green Spirit creature tokens. For each of them, put your choice of a reach
//! counter, a vigilance counter, or a trample counter on it." Each token gets
//! its own choice of keyword counter.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::KeywordKind;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const INVOKE_THE_ANCIENTS: &str = "Create two 4/5 green Spirit creature tokens. For each of them, put your choice of a reach counter, a vigilance counter, or a trample counter on it.";

/// Three players; P1 and P2 each control a creature that must stay
/// untouched. P0 casts Invoke the Ancients and answers each branch prompt
/// with the next index of `picks`. Returns the runner, the prompted choosers,
/// and the Spirit tokens P0 controls after resolution.
fn invoke(picks: &[usize]) -> (GameRunner, Vec<PlayerId>, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P1, "Opposing Bear", 2, 2);
    sc.add_creature(P2, "Other Bear", 2, 2);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Invoke the Ancients", false, INVOKE_THE_ANCIENTS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).commit();
    let mut choosers = Vec::new();
    let mut picks = picks.iter().copied();
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseOneOfBranch {
                player,
                branch_descriptions,
                ..
            } => {
                assert_eq!(branch_descriptions.len(), 3, "{branch_descriptions:?}");
                choosers.push(*player);
                GameAction::ChooseBranch {
                    index: picks.next().expect("one pick per token"),
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("action accepted");
    }
    assert!(
        runner.state().stack.is_empty(),
        "Invoke the Ancients resolved"
    );
    let tokens: Vec<ObjectId> = runner
        .state()
        .objects
        .values()
        .filter(|obj| obj.zone == Zone::Battlefield && obj.controller == P0 && obj.name == "Spirit")
        .map(|obj| obj.id)
        .collect();
    (runner, choosers, tokens)
}

fn keyword_counters(runner: &GameRunner, id: ObjectId) -> Vec<KeywordKind> {
    let mut kinds: Vec<KeywordKind> = runner.state().objects[&id]
        .counters
        .iter()
        .filter_map(|(counter, count)| match counter {
            CounterType::Keyword(kind) => {
                assert_eq!(*count, 1, "one counter of the chosen kind");
                Some(*kind)
            }
            _ => None,
        })
        .collect();
    kinds.sort_by_key(|kind| format!("{kind:?}"));
    kinds
}

/// P0 is asked once per token and picks reach for one and trample for the
/// other: each token carries exactly the counter chosen for it.
#[test]
fn invoke_the_ancients_gives_each_token_its_own_counter_choice() {
    let (runner, choosers, tokens) = invoke(&[0, 2]);
    assert_eq!(choosers, vec![P0, P0], "one choice per token, made by P0");
    assert_eq!(tokens.len(), 2, "two Spirit tokens");
    let mut all: Vec<Vec<KeywordKind>> = tokens
        .iter()
        .map(|id| keyword_counters(&runner, *id))
        .collect();
    all.sort_by_key(|kinds| format!("{kinds:?}"));
    assert_eq!(
        all,
        vec![vec![KeywordKind::Reach], vec![KeywordKind::Trample]],
        "each token has only its own chosen counter"
    );
    for id in &tokens {
        let obj = &runner.state().objects[id];
        assert_eq!((obj.power, obj.toughness), (Some(4), Some(5)));
    }
}

/// Control: the same pick for both tokens puts that counter on each, and no
/// other player's creature gets a counter.
#[test]
fn invoke_the_ancients_same_choice_reaches_both_tokens_only() {
    let (runner, choosers, tokens) = invoke(&[1, 1]);
    assert_eq!(choosers.len(), 2);
    assert_eq!(tokens.len(), 2);
    for id in &tokens {
        assert_eq!(keyword_counters(&runner, *id), vec![KeywordKind::Vigilance]);
    }
    for obj in runner.state().objects.values() {
        if obj.zone == Zone::Battlefield && obj.controller != P0 {
            assert!(obj.counters.is_empty(), "{} got no counter", obj.name);
        }
    }
}
