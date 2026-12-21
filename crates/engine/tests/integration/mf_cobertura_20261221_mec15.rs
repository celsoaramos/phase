//! Cobertura (MEC, bloco mec15): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::AbilityCost;
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const TITANIA: &str = "As an additional cost to cast this spell, discard a card or pay {2}.\nWard—Discard a card or pay {2}.";

/// Which leg of Titania's ward the targeting player picks.
#[derive(Clone, Copy, Debug)]
enum WardLeg {
    Discard,
    Mana,
    Decline,
}

/// What the board looks like once Murder and its ward trigger are done.
#[derive(Debug, PartialEq, Eq)]
struct WardOutcome {
    titania: Zone,
    spare_in_graveyard: bool,
    lands_tapped: usize,
}

/// Titania, Rugged Rumbler (P0) is targeted by P1's Murder. P1 holds
/// `spare` (a card it may discard) when asked and controls `lands` Plains.
/// Ward offers its two legs; P1 picks `leg`.
fn titania_ward(spare: bool, lands: usize, leg: WardLeg) -> WardOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let titania = sc
        .add_creature(P0, "Titania, Rugged Rumbler", 5, 5)
        .from_oracle_text_with_keywords(&["Ward"], TITANIA)
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P1, "Murder", true, "Destroy target creature.")
        .id();
    let spare_card = spare.then(|| sc.add_card_to_hand(P1, "Spare Card"));
    let lands: Vec<ObjectId> = (0..lands)
        .map(|_| sc.add_basic_land(P1, ManaColor::White))
        .collect();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.cast(murder).target_objects(&[titania]).commit();
    runner.advance_until_stack_empty();

    for _ in 0..8 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPaymentChooseCost { player, costs, .. } => {
                assert_eq!(*player, P1, "the targeting player pays Ward");
                assert_eq!(costs.len(), 2, "both ward legs are offered: {costs:?}");
                let index = match leg {
                    WardLeg::Decline => None,
                    WardLeg::Discard => costs
                        .iter()
                        .position(|c| matches!(c, AbilityCost::Discard { .. })),
                    WardLeg::Mana => costs
                        .iter()
                        .position(|c| matches!(c, AbilityCost::Mana { .. })),
                };
                GameAction::ChooseUnlessCostBranch {
                    choice: match index {
                        Some(index) => UnlessCostBranch::Pay { index },
                        None => UnlessCostBranch::Decline,
                    },
                }
            }
            WaitingFor::UnlessPayment { .. } => GameAction::PayUnlessCost { pay: true },
            WaitingFor::WardDiscardChoice { .. } => GameAction::SelectCards {
                cards: spare_card.into_iter().collect(),
            },
            _ => break,
        };
        if runner.act(action).is_err() {
            break;
        }
        runner.advance_until_stack_empty();
    }

    let state = runner.state();
    WardOutcome {
        titania: state.objects[&titania].zone,
        spare_in_graveyard: spare_card.is_some_and(|id| state.objects[&id].zone == Zone::Graveyard),
        lands_tapped: lands.iter().filter(|id| state.objects[id].tapped).count(),
    }
}

/// CR 702.21a + CR 118.12a: "Ward—Discard a card or pay {2}." lets the
/// targeting player choose either leg. Discarding or paying {2} lets Murder
/// resolve; declining, or having neither, counters it.
#[test]
fn titania_rugged_rumbler() {
    // Discard leg: the spare card goes to the graveyard, no mana is spent.
    assert_eq!(
        titania_ward(true, 2, WardLeg::Discard),
        WardOutcome {
            titania: Zone::Graveyard,
            spare_in_graveyard: true,
            lands_tapped: 0,
        }
    );
    // Mana leg: two lands are tapped, the hand is kept.
    assert_eq!(
        titania_ward(true, 2, WardLeg::Mana),
        WardOutcome {
            titania: Zone::Graveyard,
            spare_in_graveyard: false,
            lands_tapped: 2,
        }
    );
    // Control: declining counters Murder; Titania stays.
    assert_eq!(
        titania_ward(true, 2, WardLeg::Decline),
        WardOutcome {
            titania: Zone::Battlefield,
            spare_in_graveyard: false,
            lands_tapped: 0,
        }
    );
    // Control: one land and no card to discard — the {2} leg can't be paid.
    assert_eq!(
        titania_ward(false, 1, WardLeg::Mana),
        WardOutcome {
            titania: Zone::Battlefield,
            spare_in_graveyard: false,
            lands_tapped: 0,
        }
    );
}
