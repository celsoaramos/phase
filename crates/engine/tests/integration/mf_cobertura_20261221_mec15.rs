//! Cobertura (MEC, bloco mec15): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::{AbilityCost, TargetRef};
use engine::types::actions::{GameAction, UnlessCostBranch};
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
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

const TYRANNIC_WAR: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} You may put a creature card from your hand onto the battlefield. If its mana cost contains {X}, it enters with a number of +1/+1 counters on it equal to the number of lands you control.\nII, III \u{2014} Double the number of each kind of counter on target creature you control.";

/// P0 (three Forests) casts The First Tyrannic War for free; chapter I puts
/// the creature card from hand onto the battlefield. `x_cost` gives that card
/// the mana cost {X}{G} (else {2}{G}). Returns the creature's zone and its
/// +1/+1 counters.
fn chapter_one_put(x_cost: bool) -> (Zone, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let saga = sc
        .add_spell_to_hand(P0, "The First Tyrannic War", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(TYRANNIC_WAR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let shards = if x_cost {
        vec![ManaCostShard::X, ManaCostShard::Green]
    } else {
        vec![ManaCostShard::Green]
    };
    let creature = sc
        .add_creature_to_hand(P0, "Hand Beast", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards,
            generic: if x_cost { 0 } else { 2 },
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&saga].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: saga,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the Saga is cast");
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(state);
                actions
                    .iter()
                    .find(|a| match a {
                        GameAction::SelectCards { cards } => cards == &vec![creature],
                        GameAction::ChooseTarget {
                            target: Some(TargetRef::Object(id)),
                        } => *id == creature,
                        GameAction::SelectTargets { targets } => {
                            targets == &vec![TargetRef::Object(creature)]
                        }
                        _ => false,
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("no action for {:?}", state.waiting_for))
            }
        };
        runner.act(action).expect("legal action");
    }
    let obj = &runner.state().objects[&creature];
    (
        obj.zone,
        obj.counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
    )
}

/// CR 614.1c + CR 614.12 + CR 107.3a: chapter I puts the creature card onto
/// the battlefield; one whose mana cost contains {X} enters with a +1/+1
/// counter per land P0 controls (three), any other enters with none.
#[test]
fn the_first_tyrannic_war() {
    assert_eq!(chapter_one_put(true), (Zone::Battlefield, 3));
    // Control: a mana cost without {X} gets no counters.
    assert_eq!(chapter_one_put(false), (Zone::Battlefield, 0));
}

const GARZAS_ASSASSIN: &str = "Sacrifice this creature: Destroy target nonblack creature.\nRecover\u{2014}Pay half your life, rounded up. (When another creature is put into your graveyard from the battlefield, you may pay half your life, rounded up. If you do, return this card from your graveyard to your hand. Otherwise, exile this card.)";

/// Garza's Assassin waits in P0's graveyard (P0 at 15 life). P0 sacrifices
/// another creature it owns, Recover triggers, and P0 answers `pay`.
/// Returns (Assassin's zone, P0's life).
fn recover_garzas_assassin(pay: bool) -> (Zone, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    sc.with_life(P0, 15);
    let assassin = sc
        .add_creature_to_graveyard(P0, "Garza's Assassin", 2, 2)
        .from_oracle_text_with_keywords(&["Recover"], GARZAS_ASSASSIN)
        .id();
    let fodder = sc
        .add_creature(P0, "Fodder", 1, 1)
        .from_oracle_text("Sacrifice this creature: Draw a card.")
        .id();
    let mut runner = sc.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: fodder,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("Fodder is sacrificed");
    runner.advance_until_stack_empty();
    for _ in 0..6 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, cost, .. } => {
                assert_eq!(*player, P0, "the Recover card's controller pays");
                assert!(
                    matches!(cost, AbilityCost::PayLife { .. }),
                    "Recover asks for life, got {cost:?}"
                );
                GameAction::PayUnlessCost { pay }
            }
            _ => break,
        };
        runner.act(action).expect("legal answer");
        runner.advance_until_stack_empty();
    }
    let state = runner.state();
    (state.objects[&assassin].zone, state.players[0].life)
}

/// CR 702.59a + CR 119.4 + CR 107.1a: "Recover—Pay half your life, rounded up." Paying
/// 8 of 15 life returns Garza's Assassin to the hand; declining exiles it.
#[test]
fn garzas_assassin() {
    assert_eq!(recover_garzas_assassin(true), (Zone::Hand, 7));
    // Control: declining the payment exiles the card and costs no life.
    assert_eq!(recover_garzas_assassin(false), (Zone::Exile, 15));
}

const SALVATION_COLOSSUS: &str = "Flying, vigilance, trample\nWhenever you attack, other creatures you control get +2/+2 and gain indestructible until end of turn.\nUnearth\u{2014}Pay eight {E}. (Pay eight energy counters: Return this card from your graveyard to the battlefield. It gains haste. Exile it at the beginning of the next end step or if it would leave the battlefield. Unearth only as a sorcery.)";

/// Salvation Colossus waits in P0's graveyard while P0 has `energy` energy
/// counters. If the engine offers its unearth, P0 activates it and the stack
/// resolves. Returns (Colossus's zone, P0's energy, whether it has haste).
fn unearth_salvation_colossus(energy: u32) -> (Zone, u32, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let colossus = sc
        .add_creature_to_graveyard(P0, "Salvation Colossus", 9, 9)
        .from_oracle_text_with_keywords(
            &["Flying", "Vigilance", "Unearth", "Trample"],
            SALVATION_COLOSSUS,
        )
        .id();
    let mut runner = sc.build();
    runner.state_mut().players[0].energy = energy;
    let offered: Vec<usize> = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .filter_map(|action| match action {
            GameAction::ActivateAbility {
                source_id,
                ability_index,
                ..
            } if source_id == colossus => Some(ability_index),
            _ => None,
        })
        .collect();
    if let [index] = offered[..] {
        runner
            .act(GameAction::ActivateAbility {
                source_id: colossus,
                ability_index: index,
                payment_mode: engine::types::game_state::CastPaymentMode::Auto,
            })
            .expect("unearth is activated");
        runner.advance_until_stack_empty();
    } else {
        assert!(offered.is_empty(), "at most one unearth, got {offered:?}");
    }
    let state = runner.state();
    (
        state.objects[&colossus].zone,
        state.players[0].energy,
        engine::game::keywords::has_haste(&state.objects[&colossus]),
    )
}

/// CR 702.84a + CR 107.14: "Unearth—Pay eight {E}." Eight energy counters
/// return Salvation Colossus to the battlefield with haste.
#[test]
fn salvation_colossus() {
    assert_eq!(unearth_salvation_colossus(8), (Zone::Battlefield, 0, true));
    // Control: seven energy cannot pay the cost, so unearth is not offered.
    assert_eq!(unearth_salvation_colossus(7), (Zone::Graveyard, 7, false));
}
