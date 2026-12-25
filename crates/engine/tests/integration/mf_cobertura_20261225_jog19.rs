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

// ---------------------------------------------------------------------------
// Psychic Allergy {3}{U}{U} Enchantment, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const PSYCHIC_ALLERGY: &str = "As this enchantment enters, choose a color.\nAt the beginning of \
each opponent's upkeep, this enchantment deals X damage to that player, where X is the number of \
nontoken permanents of the chosen color they control.\nAt the beginning of your upkeep, destroy \
this enchantment unless you sacrifice two Islands.";

/// P0's Psychic Allergy names `color`. P1 controls two blue creatures, a blue
/// token and a red creature; P0 controls a blue creature. Runs from P0's end
/// step to P1's upkeep trigger and returns the damage P1 and P0 took.
fn psychic_allergy(color: ManaColor) -> (i32, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::End);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let allergy = sc
        .add_enchantment_from_oracle(P0, "Psychic Allergy", PSYCHIC_ALLERGY)
        .id();
    sc.add_creature(P1, "Drake", 2, 2)
        .with_color(vec![ManaColor::Blue]);
    sc.add_creature(P1, "Merfolk", 1, 1)
        .with_color(vec![ManaColor::Blue]);
    let token = sc
        .add_creature(P1, "Illusion", 1, 1)
        .with_color(vec![ManaColor::Blue])
        .id();
    sc.add_creature(P1, "Goblin", 1, 1)
        .with_color(vec![ManaColor::Red]);
    sc.add_creature(P0, "Sprite", 1, 1)
        .with_color(vec![ManaColor::Blue]);
    let mut runner = sc.build();
    // CR 614.12: the color chosen as it entered.
    runner
        .state_mut()
        .objects
        .get_mut(&allergy)
        .unwrap()
        .chosen_attributes
        .push(ChosenAttribute::Color(color));
    // CR 111.1: the Illusion is a token.
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    let life = |runner: &GameRunner| {
        (
            runner.state().players[1].life,
            runner.state().players[0].life,
        )
    };
    let before = life(&runner);
    runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(runner.state().active_player, P1);
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let after = life(&runner);
    (before.0 - after.0, before.1 - after.1)
}

#[test]
fn psychic_allergy_counts_that_players_nontoken_permanents_of_the_color() {
    // CR 603.2 + CR 109.4: two blue nontoken permanents P1 controls; not the
    // token, not P0's Sprite.
    assert_eq!(psychic_allergy(ManaColor::Blue), (2, 0));
}

#[test]
fn psychic_allergy_reads_the_chosen_color() {
    assert_eq!(psychic_allergy(ManaColor::Red), (1, 0));
}
