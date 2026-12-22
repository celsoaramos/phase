//! Cobertura, faixa A (jog7): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Hand-size gate on the target's controller and "the difference" count
// (CR 402.1 + CR 608.2c): Isildur's Fateful Strike
// ---------------------------------------------------------------------------

const ISILDUR: &str = "Destroy target creature. If its controller has more than four cards in hand, they exile cards from their hand equal to the difference.";

/// P0 casts Isildur's Fateful Strike at P1's creature; P1 holds `hand_size`
/// cards. Returns the runner, the creature, P1's hand, and how many cards P1
/// was asked to exile (`None` when no exile prompt appeared).
fn strike(hand_size: usize) -> (GameRunner, ObjectId, Vec<ObjectId>, Option<usize>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_vanilla(P1, 2, 2);
    let hand: Vec<ObjectId> = (0..hand_size)
        .map(|i| scenario.add_card_to_hand(P1, &format!("P1 card {i}")))
        .collect();
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Isildur's Fateful Strike", false, ISILDUR)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(creature).resolve();
    let mut asked = None;
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    break;
                }
            }
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P1, "the creature's controller picks the exiles");
                asked = Some(count);
                let chosen: Vec<ObjectId> = cards.into_iter().take(count).collect();
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("the exile choice is accepted");
            }
            other => panic!("unexpected prompt while resolving Isildur: {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "the spell fully resolves");
    (runner, creature, hand, asked)
}

fn in_zone(runner: &GameRunner, ids: &[ObjectId], zone: Zone) -> usize {
    ids.iter()
        .filter(|id| runner.state().objects[id].zone == zone)
        .count()
}

#[test]
fn isildurs_fateful_strike_exiles_down_to_four_cards() {
    let (runner, creature, hand, asked) = strike(7);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, Some(3), "seven in hand: the difference over four");
    assert_eq!(in_zone(&runner, &hand, Zone::Exile), 3);
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}

#[test]
fn isildurs_fateful_strike_spares_a_hand_of_four() {
    let (runner, creature, hand, asked) = strike(4);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, None, "four cards is not more than four");
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}

// ---------------------------------------------------------------------------
// The card directly above in a graveyard (CR 404.1 + CR 404.2): Death Spark
// ---------------------------------------------------------------------------

const DEATH_SPARK: &str = "Death Spark deals 1 damage to any target.\nAt the beginning of your upkeep, if this card is in your graveyard with a creature card directly above it, you may pay {1}. If you do, return this card to your hand.";

/// P1 owns Death Spark in the graveyard with `above_is_creature` deciding
/// whether a creature card or an instant card was put on top of it; a
/// creature card lies beneath it either way. Runs P1's upkeep, accepting the
/// optional payment, and returns Death Spark's zone, whether the trigger
/// offered the payment, and whether P1's land was tapped to pay it.
fn death_spark_after_upkeep(above_is_creature: bool) -> (Zone, bool, bool) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let land = scenario.add_basic_land(P1, ManaColor::Black);
    scenario.add_creature_to_graveyard(P1, "Buried Bear", 2, 2);
    let spark = scenario
        .add_spell_to_graveyard(P1, "Death Spark", true)
        .from_oracle_text(DEATH_SPARK)
        .id();
    if above_is_creature {
        scenario.add_creature_to_graveyard(P1, "Fallen Ogre", 3, 3);
    } else {
        scenario.add_spell_to_graveyard(P1, "Spent Shock", true);
    }
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    let mut offered = false;
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.resolve_top();
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P1, "Death Spark's owner decides");
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the payment");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("the prompt has an answer");
                runner.act(action).expect("answer the prompt");
            }
        }
    }
    let state = runner.state();
    (
        state.objects[&spark].zone,
        offered,
        state.objects[&land].tapped,
    )
}

#[test]
fn death_spark_returns_under_a_creature_card() {
    assert_eq!(death_spark_after_upkeep(true), (Zone::Hand, true, true));
}

#[test]
fn death_spark_stays_under_a_noncreature_card() {
    assert_eq!(
        death_spark_after_upkeep(false),
        (Zone::Graveyard, false, false)
    );
}
