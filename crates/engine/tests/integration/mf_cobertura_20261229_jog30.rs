//! Cobertura 29/12, faixa A (jogadores e escolhas), bloco 30. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

// ---------------------------------------------------------------------------
// Getaway Barrel
// ---------------------------------------------------------------------------

const GETAWAY_BARREL: &str = "When this artifact is put into a graveyard from the battlefield, \
reveal the top thirteen cards of your library. Put a random creature card from among them onto \
the battlefield. Put the rest on the bottom of your library in a random order.";

/// After Getaway Barrel's trigger: where each creature card of the top
/// thirteen went, and P0's library from top to bottom.
struct Barrel {
    creatures: Vec<(ObjectId, Zone)>,
    library: Vec<ObjectId>,
    below: Vec<ObjectId>,
    revealed: Vec<ObjectId>,
}

/// Three players. P0's library, top first: the thirteen cards the barrel
/// reveals (`creatures` of them creature cards, the rest instants), then
/// three cards below them. P0 destroys its own Getaway Barrel.
fn getaway_barrel(creatures: usize) -> Barrel {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let barrel = sc
        .add_artifact_from_oracle(P0, "Getaway Barrel", GETAWAY_BARREL)
        .id();
    // Added bottom first: the last one added is the top card.
    let below: Vec<ObjectId> = (0..3)
        .map(|i| {
            sc.add_spell_to_library_top(P0, &format!("Fundo {i}"), true)
                .id()
        })
        .collect();
    let mut revealed = Vec::new();
    let mut creature_ids = Vec::new();
    for i in 0..13 {
        if i < creatures {
            let id = sc
                .add_creature_to_library_top(P0, &format!("Criatura {i}"), 2, 2)
                .id();
            creature_ids.push(id);
            revealed.push(id);
        } else {
            revealed.push(
                sc.add_spell_to_library_top(P0, &format!("Feitiço {i}"), true)
                    .id(),
            );
        }
    }
    sc.add_creature(P1, "Urso de P1", 2, 2);
    let shatter = sc
        .add_spell_to_hand_from_oracle(P0, "Shatter", true, "Destroy target artifact.")
        .with_mana_cost(engine::types::mana::ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(shatter).target_object(barrel).resolve();
    for _ in 0..10 {
        let st = runner.state();
        match st.waiting_for {
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(&mut runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&barrel].zone, Zone::Graveyard);
    assert!(
        state.stack.is_empty(),
        "the trigger resolved without a prompt"
    );
    Barrel {
        creatures: creature_ids
            .iter()
            .map(|id| (*id, state.objects[id].zone))
            .collect(),
        library: state.players[0].library.iter().copied().collect(),
        below,
        revealed,
    }
}

/// CR 608.2d + CR 701.20e: the game puts one random creature card of the
/// thirteen onto the battlefield, with no choice offered; the other twelve
/// go to the bottom, under the three cards that were never revealed.
#[test]
fn getaway_barrel_puts_one_random_creature_and_the_rest_on_the_bottom() {
    let run = getaway_barrel(3);
    let entered: Vec<ObjectId> = run
        .creatures
        .iter()
        .filter(|(_, zone)| *zone == Zone::Battlefield)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(entered.len(), 1, "exactly one creature card enters");
    assert_eq!(run.library.len(), 15);
    let mut below = run.below.clone();
    below.reverse();
    assert_eq!(
        run.library[..3],
        below[..],
        "unrevealed cards are now on top"
    );
    let mut rest: Vec<ObjectId> = run.library[3..].to_vec();
    rest.sort();
    let mut expected: Vec<ObjectId> = run
        .revealed
        .iter()
        .copied()
        .filter(|id| *id != entered[0])
        .collect();
    expected.sort();
    assert_eq!(rest, expected, "the other twelve are on the bottom");
}

/// Control case: with no creature card among the thirteen, nothing enters
/// and all thirteen go to the bottom.
#[test]
fn getaway_barrel_without_a_creature_card_puts_all_thirteen_on_the_bottom() {
    let run = getaway_barrel(0);
    assert_eq!(run.library.len(), 16);
    let mut below = run.below.clone();
    below.reverse();
    assert_eq!(run.library[..3], below[..]);
    let mut rest: Vec<ObjectId> = run.library[3..].to_vec();
    rest.sort();
    let mut expected = run.revealed.clone();
    expected.sort();
    assert_eq!(rest, expected);
}
