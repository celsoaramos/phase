//! Telemetria do motor, rodada de 25/12/2026 00h UTC.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SELVALAS_STAMPEDE: &str = "Council's dilemma \u{2014} Starting with you, each player votes for wild or free. Reveal cards from the top of your library until you reveal a creature card for each wild vote. Put those creature cards onto the battlefield, then shuffle the rest into your library. You may put a permanent card from your hand onto the battlefield for each free vote.";

/// Resolves Selvala's Stampede with `votes`, every revealed creature reading `entrant`, and
/// answers each prompt with its first legal action. Returns the prompts in order, and where
/// the first revealed creature and the creature in hand ended.
fn stampede(votes: [&str; 2], entrant: &str) -> (Vec<&'static str>, Zone, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_land_to_library_top(P0, "Land");
    scenario
        .add_creature_to_library_top(P0, "Wild Two", 2, 2)
        .from_oracle_text(entrant);
    let wild = scenario
        .add_creature_to_library_top(P0, "Wild One", 1, 1)
        .from_oracle_text(entrant)
        .id();
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let in_hand = scenario.add_creature_to_hand(P0, "Hand Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Selvala's Stampede", false, SELVALAS_STAMPEDE)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).commit();
    for _ in 0..4 {
        if matches!(runner.state().waiting_for, WaitingFor::VoteChoice { .. }) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passes");
    }
    for vote in votes {
        runner
            .act(GameAction::ChooseOption {
                choice: vote.to_string(),
            })
            .expect("the vote is cast");
    }
    let mut prompts = Vec::new();
    for _ in 0..12 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => break,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, .. } => GameAction::SelectCards {
                cards: cards.iter().copied().take(1).collect(),
            },
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("the prompt has an answer"),
        };
        prompts.push(runner.waiting_for_kind());
        runner.act(action).expect("the prompt is answered");
    }
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
    let zone = |id| runner.state().objects[&id].zone;
    (prompts, zone(wild), zone(in_hand))
}

/// CR 608.2c: the "wild" creature's as-enters decision comes first, then the "free" pick.
/// The free outcome used to run over the open decision, and the engine panicked ("resumed
/// batch member has no terminal completion").
#[test]
fn a_free_vote_waits_for_the_wild_creatures_entry_choice() {
    for votes in [["wild", "free"], ["free", "wild"]] {
        for entrant in [
            "As this creature enters, choose a creature type.",
            "As this creature enters, you may pay 2 life. If you don't, it enters tapped.",
        ] {
            let (prompts, wild, in_hand) = stampede(votes, entrant);
            assert_eq!(wild, Zone::Battlefield, "{votes:?} {entrant} {prompts:?}");
            assert_eq!(
                in_hand,
                Zone::Battlefield,
                "{votes:?} {entrant} {prompts:?}"
            );
            assert!(prompts.len() >= 2, "{prompts:?}");
        }
    }
}

#[test]
fn without_a_free_vote_the_hand_is_untouched() {
    let (_, wild, in_hand) = stampede(
        ["wild", "wild"],
        "As this creature enters, choose a creature type.",
    );
    assert_eq!((wild, in_hand), (Zone::Battlefield, Zone::Hand));
}
