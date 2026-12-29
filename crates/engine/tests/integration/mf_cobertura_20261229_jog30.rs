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

// ---------------------------------------------------------------------------
// Transmutation Font
// ---------------------------------------------------------------------------

const TRANSMUTATION_FONT: &str = "{T}: Create your choice of a Blood token, a Clue token, or a \
Food token.\n{3}, {T}, Sacrifice three artifact tokens with different names: Search your library \
for an artifact card, put it onto the battlefield, then shuffle. Activate only as a sorcery.";

/// Three players, P0's main phase with {3} floating. P0 controls
/// Transmutation Font and one artifact token per name in `tokens`; its library
/// holds an artifact card and an instant. Returns the runner, the font, the
/// tokens (in `tokens` order) and the library artifact.
fn transmutation_font(tokens: &[&str]) -> (GameRunner, ObjectId, Vec<ObjectId>, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let font = sc
        .add_artifact_from_oracle(P0, "Transmutation Font", TRANSMUTATION_FONT)
        .id();
    let token_ids: Vec<ObjectId> = tokens
        .iter()
        .map(|name| sc.add_artifact_from_oracle(P0, name, "").id())
        .collect();
    sc.add_spell_to_library_top(P0, "Raio", true);
    let relic = {
        let mut b = sc.add_spell_to_library_top(P0, "Relíquia", false);
        b.as_artifact();
        b.id()
    };
    sc.add_creature(P1, "Urso de P1", 2, 2);
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    for id in &token_ids {
        runner.state_mut().objects.get_mut(id).unwrap().is_token = true;
    }
    (runner, font, token_ids, relic)
}

/// Activates the font's second ability; returns the prompt's sacrifice
/// choices.
fn activate_font(runner: &mut GameRunner, font: ObjectId) -> Vec<ObjectId> {
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: font,
            ability_index: 1,
            payment_mode: Default::default(),
        },
    );
    match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, count, .. } => {
            assert_eq!(*count, 3, "three tokens are sacrificed");
            choices.clone()
        }
        other => panic!("expected the sacrifice prompt, got {other:?}"),
    }
}

/// Pays the sacrifice with `pick`, then resolves the ability, finding `relic`.
fn finish_font(runner: &mut GameRunner, pick: Vec<ObjectId>, relic: ObjectId) {
    act(runner, GameAction::SelectCards { cards: pick });
    for _ in 0..12 {
        let st = runner.state();
        match &st.waiting_for {
            WaitingFor::SearchChoice { cards, .. } => {
                assert!(cards.contains(&relic), "the artifact card can be found");
                act(runner, GameAction::SelectCards { cards: vec![relic] });
            }
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
}

/// CR 601.2h + CR 602.2b: three artifact tokens with three different names
/// pay the cost, and the search puts the artifact card onto the battlefield.
/// A set with two tokens of the same name is refused.
#[test]
fn transmutation_font_sacrifices_three_differently_named_tokens() {
    let (mut runner, font, tokens, relic) = transmutation_font(&["Clue", "Clue", "Food", "Blood"]);
    let choices = activate_font(&mut runner, font);
    assert_eq!(choices.len(), 4, "every artifact token is offered");
    let same_name = vec![tokens[0], tokens[1], tokens[2]];
    let refused = runner.act(GameAction::SelectCards { cards: same_name });
    assert!(refused.is_err(), "two Clues do not have different names");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    finish_font(&mut runner, vec![tokens[1], tokens[2], tokens[3]], relic);
    let state = runner.state();
    assert_eq!(state.objects[&relic].zone, Zone::Battlefield);
    assert_eq!(state.objects[&relic].controller, P0);
    assert!(state.objects[&font].tapped);
    for gone in [tokens[1], tokens[2], tokens[3]] {
        assert!(
            state
                .objects
                .get(&gone)
                .is_none_or(|obj| obj.zone != Zone::Battlefield),
            "the three sacrificed tokens are gone"
        );
    }
    assert_eq!(state.objects[&tokens[0]].zone, Zone::Battlefield);
}

/// Control case: four artifact tokens with only two names can't pay the cost,
/// so the ability can't be activated.
#[test]
fn transmutation_font_cannot_activate_without_three_different_names() {
    let (mut runner, font, _, relic) = transmutation_font(&["Clue", "Clue", "Food", "Food"]);
    let attempt = runner.act(GameAction::ActivateAbility {
        source_id: font,
        ability_index: 1,
        payment_mode: Default::default(),
    });
    assert!(attempt.is_err(), "the cost can't be paid");
    let state = runner.state();
    assert!(!state.objects[&font].tapped);
    assert_eq!(state.objects[&relic].zone, Zone::Library);
}
