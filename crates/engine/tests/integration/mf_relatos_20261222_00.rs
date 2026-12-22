//! Relatos da mesa, rodada de 22/12/2026 00h.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, PileSide, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

fn play_land(runner: &mut GameRunner, land: ObjectId) {
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is played");
}

fn tokens_named(runner: &GameRunner, name: &str) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let object = &runner.state().objects[id];
            object.is_token && object.name == name
        })
        .collect()
}

const ASCENSION: &str = "Landfall — Whenever a land you control enters, put a quest counter on this enchantment. When you do, if it has four or more quest counters on it, put a +1/+1 counter on target creature you control. It gains trample until end of turn.";
const ALL_WILL_BE_ONE: &str = "Whenever you put one or more counters on a permanent or player, this enchantment deals that much damage to target opponent, creature an opponent controls, or planeswalker an opponent controls.";

/// Earthbender Ascension + All Will Be One (relato cca2d6d4): the quest counter
/// triggers All Will Be One while the player is asked for the reflexive's target.
/// CR 603.3b + CR 603.3d: All Will Be One waits for that choice; it used to take
/// over the pending trigger, and every answer was refused.
#[test]
fn a_counter_trigger_waits_while_the_reflexive_chooses_its_target() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ascension = scenario
        .add_enchantment_from_oracle(P0, "Earthbender Ascension", ASCENSION)
        .id();
    scenario.add_enchantment_from_oracle(P0, "All Will Be One", ALL_WILL_BE_ONE);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    scenario.add_creature(P0, "Other Bear", 2, 2);
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&ascension)
        .unwrap()
        .counters
        .insert(CounterType::Generic("quest".into()), 8);
    let life = runner.life(P1);

    play_land(&mut runner, land);
    let mut asked = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::TriggerTargetSelection { source_id, .. } => {
                let target = if source_id == Some(ascension) {
                    TargetRef::Object(bear)
                } else {
                    TargetRef::Player(P1)
                };
                asked.push(source_id == Some(ascension));
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(target),
                    })
                    .expect("the offered target is accepted");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty());
    assert_eq!(asked.first(), Some(&true), "the reflexive asks first");
    assert_eq!(
        runner.state().objects[&bear]
            .counters
            .get(&CounterType::Plus1Plus1),
        Some(&1)
    );
    // One damage for the quest counter, one for the +1/+1 counter.
    assert_eq!(runner.life(P1), life - 2);
}
