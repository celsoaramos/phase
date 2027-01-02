//! CR 601.2b + CR 601.2h: Liquid Fire — "As an additional cost to
//! cast this spell, choose a number between 0 and 5. Liquid Fire deals X damage
//! to target creature and 5 minus X damage to that creature's controller, where
//! X is the chosen number."

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const LIQUID_FIRE: &str = "As an additional cost to cast this spell, choose a number between 0 and 5.\nLiquid Fire deals X damage to target creature and 5 minus X damage to that creature's controller, where X is the chosen number.";

const THIRD: PlayerId = PlayerId(2);

struct Outcome {
    runner: GameRunner,
    giant: ObjectId,
    offered: Vec<String>,
}

/// P0 casts Liquid Fire at the third player's 4/6 creature, choosing `number`.
fn liquid_fire(number: u32) -> Outcome {
    let mut scenario = GameScenario::new_n_player(3, 5);
    scenario.at_phase(Phase::PreCombatMain);
    let giant = scenario.add_creature(THIRD, "Stone Giant", 4, 6).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Liquid Fire", false, LIQUID_FIRE)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            // CR 601.2b: the number is chosen while the spell is cast.
            WaitingFor::CostTypeChoice {
                player, options, ..
            } => {
                assert_eq!(*player, P0, "the caster chooses the number");
                offered = options.clone();
                GameAction::ChooseOption {
                    choice: number.to_string(),
                }
            }
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(giant)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    assert!(runner.state().stack.is_empty(), "the spell resolved");
    Outcome {
        runner,
        giant,
        offered,
    }
}

fn damage(outcome: &Outcome) -> u32 {
    outcome.runner.state().objects[&outcome.giant].damage_marked
}

/// X goes to the creature and 5 − X to its controller.
#[test]
fn liquid_fire_splits_five_damage_by_the_chosen_number() {
    let outcome = liquid_fire(2);
    assert_eq!(outcome.offered, ["0", "1", "2", "3", "4", "5"]);
    assert_eq!(damage(&outcome), 2);
    assert_eq!(outcome.runner.life(THIRD), 17);
    assert_eq!(
        outcome.runner.life(P1),
        20,
        "the other opponent is untouched"
    );
    assert_eq!(outcome.runner.life(P0), 20);
}

/// Choosing 5 puts all of it on the creature; its controller takes none.
#[test]
fn liquid_fire_choosing_five_hits_only_the_creature() {
    let outcome = liquid_fire(5);
    assert_eq!(outcome.runner.life(THIRD), 20);
    assert_eq!(
        outcome.runner.state().objects[&outcome.giant].zone,
        Zone::Battlefield,
        "5 damage does not kill a 4/6"
    );
    assert_eq!(damage(&outcome), 5);
}

/// Control: choosing 0 deals all five to the controller.
#[test]
fn liquid_fire_choosing_zero_hits_only_the_controller() {
    let outcome = liquid_fire(0);
    assert_eq!(damage(&outcome), 0);
    assert_eq!(outcome.runner.life(THIRD), 15);
}

/// CR 733.1: backing out of the cast after the number was chosen reverses that
/// choice, so casting the spell again asks for the number again.
#[test]
fn liquid_fire_cancelled_cast_asks_for_the_number_again() {
    use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new_n_player(3, 5);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::Red);
    let giant = scenario.add_creature(THIRD, "Stone Giant", 4, 6).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Liquid Fire", false, LIQUID_FIRE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    let cast = GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: vec![],
        payment_mode: CastPaymentMode::Manual,
    };
    let asks_for_the_number = |runner: &mut GameRunner| -> bool {
        for _ in 0..10 {
            match &runner.state().waiting_for {
                WaitingFor::CostTypeChoice { .. } => return true,
                WaitingFor::TargetSelection { .. } => runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(giant)),
                    })
                    .expect("legal target"),
                _ => return false,
            };
        }
        false
    };
    runner.act(cast.clone()).expect("castable");
    assert!(asks_for_the_number(&mut runner), "the first cast asks");
    runner
        .act(GameAction::ChooseOption {
            choice: "3".to_string(),
        })
        .expect("legal number");
    assert!(
        !matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "the manual payment is still open: {:?}",
        runner.state().waiting_for
    );
    runner.act(GameAction::CancelCast).expect("cancel");
    assert_eq!(runner.state().objects[&spell].zone, Zone::Hand);
    runner.act(cast).expect("castable again");
    assert!(
        asks_for_the_number(&mut runner),
        "the second cast asks again: {:?}",
        runner.state().waiting_for
    );
}
