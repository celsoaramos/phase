//! Cobertura (MEC, bloco mec16): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Cast `spell` (P0, free) and answer every prompt until the stack is empty:
/// each voter casts the vote `votes` gives it, and any other prompt takes the
/// first legal answer.
fn cast_and_vote(
    runner: &mut GameRunner,
    spell: ObjectId,
    votes: &[(engine::types::player::PlayerId, &str)],
) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    for _ in 0..60 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::VoteChoice { player, .. } => {
                let (_, choice) = votes
                    .iter()
                    .find(|(voter, _)| voter == player)
                    .unwrap_or_else(|| panic!("no vote scripted for {player:?}"));
                GameAction::ChooseOption {
                    choice: choice.to_string(),
                }
            }
            // CR 701.23a: a search finds every card it can.
            WaitingFor::SearchChoice { cards, count, .. } => GameAction::SelectCards {
                cards: cards.iter().take(*count).copied().collect(),
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
}

const LIEUTENANTS: &str = "Council's dilemma \u{2014} When this creature enters, starting with you, each player votes for strength or numbers. Put a +1/+1 counter on this creature for each strength vote and create a 1/1 white Soldier creature token for each numbers vote.";

/// P0 casts Lieutenants of the Guard; P0 and P1 vote. Returns the
/// Lieutenants' +1/+1 counters and the number of Soldier tokens P0 controls.
fn lieutenants(p0_vote: &str, p1_vote: &str) -> (u32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let lieutenants = sc
        .add_creature_to_hand(P0, "Lieutenants of the Guard", 2, 2)
        .with_subtypes(vec!["Human", "Soldier"])
        .from_oracle_text(LIEUTENANTS)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    cast_and_vote(&mut runner, lieutenants, &[(P0, p0_vote), (P1, p1_vote)]);
    let state = runner.state();
    let counters = state.objects[&lieutenants]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let soldiers = state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.controller == P0 && obj.is_token && obj.name == "Soldier"
        })
        .count();
    (counters, soldiers)
}

/// CR 701.38a + CR 122.1 + CR 111.1: "Put a +1/+1 counter on this creature for
/// each strength vote and create a 1/1 white Soldier creature token for each
/// numbers vote." One vote each gives one counter and one Soldier.
#[test]
fn lieutenants_of_the_guard() {
    assert_eq!(lieutenants("strength", "numbers"), (1, 1));
    // Control: two strength votes give two counters and no Soldier.
    assert_eq!(lieutenants("strength", "strength"), (2, 0));
}
