//! Coverage block jog19 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

// ---------------------------------------------------------------------------
// Taste of Paradise {3}{G} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const TASTE_OF_PARADISE: &str = "As an additional cost to cast this spell, you may pay {1}{G} \
any number of times.\nYou gain 3 life plus an additional 3 life for each additional {1}{G} you \
paid.";

/// Casts Taste of Paradise from eight Forests, paying the {1}{G} additional
/// cost `repeats` times. Returns the life gained and the Forests left untapped.
fn taste_of_paradise(repeats: u32) -> (i32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let forests: Vec<_> = (0..8)
        .map(|_| sc.add_basic_land(P0, engine::types::mana::ManaColor::Green))
        .collect();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Taste of Paradise", false, TASTE_OF_PARADISE)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    let before = runner.state().players[0].life;
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut paid = 0;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                // CR 601.2b: the caster announces each further payment.
                let pay = paid < repeats;
                paid += u32::from(pay);
                act(
                    &mut runner,
                    GameAction::DecideOptionalCost {
                        index: if pay { 0 } else { 1 },
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                let untapped = forests
                    .iter()
                    .filter(|id| !runner.state().objects[id].tapped)
                    .count();
                return (runner.state().players[0].life - before, untapped);
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Taste of Paradise never resolved");
}

#[test]
fn taste_of_paradise_gains_three_more_life_per_extra_payment() {
    // CR 601.2f: two extra {1}{G} payments cost 4 more mana: 8 of 8 Forests.
    assert_eq!(taste_of_paradise(2), (9, 0));
}

#[test]
fn taste_of_paradise_without_extra_payments_gains_three() {
    assert_eq!(taste_of_paradise(0), (3, 4));
}
