//! Relatos da mesa, rodada de 23/12/2026 14h.

use engine::ai_support::legal_actions;
use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const MERRY: &str = "Haste\nMerry has first strike as long as it's equipped.\nWhenever you attack with Merry and another legendary creature, draw a card.";
const VIVIEN: &str = "You may look at the top card of your library any time.\nYou may cast creature spells from the top of your library.\n[+1]: Create a 3/3 green Beast creature token. Put your choice of a vigilance counter, a reach counter, or a trample counter on it.\n[−2]: When you next cast a creature spell this turn, search your library for a creature card with lesser mana value, put it onto the battlefield, then shuffle.";
const FUTURE: &str = "Each creature you control enters with an additional +1/+1 counter on it for each land that entered the battlefield under your control this turn.";
const TOPH: &str = "Nontoken artifacts you control are lands in addition to their other types. (They don't gain the ability to {T} for mana.)";
const ONSLAUGHT: &str = "Monstrous Onslaught deals X damage divided as you choose among any number of target creatures, where X is the greatest power among creatures you control as you cast this spell.";
const NARSET: &str = "Creatures you control have prowess.";

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Merry, Esquire of Rohan (relato 9b2d6e1f): attacking with Merry and another
/// legendary creature drew nothing. A nonlegendary partner still draws nothing.
#[test]
fn merry_draws_when_attacking_with_another_legendary() {
    for (legendary, with_partner, drawn) in [(true, true, 1), (false, true, 0), (true, false, 0)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["Plains", "Plains", "Plains"]);
        let merry = scenario
            .add_creature_from_oracle(P0, "Merry, Esquire of Rohan", 2, 2, MERRY)
            .as_legendary()
            .id();
        let partner = {
            let mut builder = scenario.add_creature(P0, "Syr Gwyn, Hero of Ashvale", 5, 5);
            if legendary {
                builder.as_legendary();
            }
            builder.id()
        };
        let mut runner = scenario.build();
        let hand = runner.state().players[0].hand.len();
        runner.advance_to_combat();
        let mut attacks = vec![(merry, AttackTarget::Player(P1))];
        if with_partner {
            attacks.push((partner, AttackTarget::Player(P1)));
        }
        runner.declare_attackers(&attacks).expect("legal attack");
        runner.advance_until_stack_empty();
        assert_eq!(
            runner.state().players[0].hand.len() - hand,
            drawn,
            "legendary={legendary} with_partner={with_partner}"
        );
    }
}

/// Vivien, Monsters' Advocate (relato aadc556a): the chosen counter went on
/// Vivien. CR 608.2c: "it" is the Beast the same ability created.
#[test]
fn vivien_puts_the_chosen_counter_on_the_beast() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let vivien = scenario
        .add_planeswalker_from_oracle(P0, "Vivien, Monsters' Advocate", "Vivien", 3, VIVIEN)
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: vivien,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("+1");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { .. } => {
                runner
                    .act(GameAction::ChooseBranch { index: 1 })
                    .expect("a counter kind");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let beast = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].is_token)
        .expect("the Beast");
    let keyword_counters = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .iter()
            .filter(|(kind, _)| matches!(kind, CounterType::Keyword(_)))
            .count()
    };
    assert_eq!(keyword_counters(beast), 1, "the Beast has the counter");
    assert_eq!(keyword_counters(vivien), 0, "Vivien does not");
}

fn future_board(scenario: &mut GameScenario) {
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Bioengineered Future", FUTURE);
    scenario.add_creature_from_oracle(P0, "Toph, the First Metalbender", 3, 3, TOPH);
}

/// Bioengineered Future + Toph (relato a1e128b4): an artifact is a land as it
/// enters (CR 611.3c), so it counts.
#[test]
fn bioengineered_future_counts_an_artifact_toph_makes_a_land() {
    let mut scenario = GameScenario::new();
    future_board(&mut scenario);
    let flask = scenario
        .add_artifact_to_hand_from_oracle(P0, "Elsewhere Flask", "")
        .id();
    let bear = scenario.add_creature_to_hand(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.cast(flask).free_cast().resolve();
    assert!(runner.state().objects[&flask]
        .card_types
        .core_types
        .contains(&CoreType::Land));
    runner.cast(bear).free_cast().resolve();
    assert_eq!(plus_counters(&runner, bear), 1);
}

/// The reported line: the earthbent artifact dies, comes back, and a land is
/// played before the creature.
#[test]
fn bioengineered_future_counts_a_returned_earthbent_artifact() {
    let mut scenario = GameScenario::new();
    future_board(&mut scenario);
    let flask = scenario
        .add_artifact_from_oracle(
            P0,
            "Elsewhere Flask",
            "Sacrifice this artifact: You gain 1 life.",
        )
        .id();
    let bend = scenario
        .add_spell_to_hand_from_oracle(P0, "Earthbending Lesson", false, "Earthbend 4.")
        .id();
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let bear = scenario.add_creature_to_hand(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner.cast(bend).free_cast().target_object(flask).resolve();
    runner.activate(flask, 0).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&flask].zone, Zone::Battlefield);
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("land");
    runner.cast(bear).free_cast().resolve();
    assert_eq!(plus_counters(&runner, bear), 2, "the Flask and the Forest");
}

/// Monstrous Onslaught (relato 20a987f8) with lands and floating mana.
#[test]
fn monstrous_onslaught_is_offered() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Ghalta, Primal Hunger", 12, 12);
    scenario.add_creature(P1, "Linvala, the Preserver", 5, 5);
    for _ in 0..2 {
        scenario.add_land_from_oracle(P0, "Forest", "{T}: Add {G}.");
    }
    for _ in 0..2 {
        scenario.add_land_from_oracle(P0, "Rogue's Passage", "{T}: Add {C}.");
    }
    let spell = {
        let mut builder =
            scenario.add_spell_to_hand_from_oracle(P0, "Monstrous Onslaught", false, ONSLAUGHT);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 3,
        });
        builder.id()
    };
    let mut runner = scenario.build();
    for _ in 0..3 {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            ManaType::Green,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    assert!(legal_actions(runner.state()).iter().any(
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == spell)
    ));
}

/// Same class on an activated ability: Endurance Bobblehead's X is locked "as you
/// activate this ability".
#[test]
fn an_activation_with_x_locked_at_announcement_is_offered() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bobblehead = scenario
        .add_artifact_from_oracle(P0, "Endurance Bobblehead", "{T}: Up to X target creatures you control get +1/+0 and gain indestructible until end of turn, where X is the number of Bobbleheads you control as you activate this ability. Activate only as a sorcery.")
        .with_subtypes(vec!["Bobblehead"])
        .id();
    let lukka = scenario
        .add_planeswalker_from_oracle(P0, "Lukka, Bound to Ruin", "Lukka", 5, "[−4]: Lukka deals X damage divided as you choose among any number of target creatures and/or planeswalkers, where X is the greatest power among creatures you control as you activate this ability.")
        .id();
    scenario.add_creature(P0, "Bear", 2, 2);
    let runner = scenario.build();
    let actions = legal_actions(runner.state());
    for source in [bobblehead, lukka] {
        assert!(
            actions.iter().any(
                |action| matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == source)
            ),
            "{}",
            runner.state().objects[&source].name
        );
        let mut announced = GameRunner::from_state(runner.state().clone());
        announced
            .act(GameAction::ActivateAbility {
                source_id: source,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("the activation is announced");
        assert!(matches!(
            announced.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ));
    }
}

/// Prowess granted by Narset, Enlightened Exile (relato 5f544b21): an artifact
/// spell pumps every creature, and the pump ends with the turn (CR 702.108a).
#[test]
fn granted_prowess_counts_artifacts_and_wears_off() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Plains", "Plains"]);
    scenario.with_library_top(P1, &["Plains", "Plains"]);
    let narset = scenario
        .add_creature_from_oracle(P0, "Narset, Enlightened Exile", 3, 3, NARSET)
        .id();
    let infantry = scenario
        .add_creature(P0, "Electrostatic Infantry", 1, 2)
        .id();
    let sphere = scenario
        .add_artifact_to_hand_from_oracle(P0, "Commander's Sphere", "")
        .id();
    let mut runner = scenario.build();
    runner.cast(sphere).free_cast().resolve();
    runner.advance_until_stack_empty();
    let pt = |runner: &GameRunner, id: ObjectId| {
        let object = &runner.state().objects[&id];
        (object.power, object.toughness)
    };
    assert_eq!(pt(&runner, narset), (Some(4), Some(4)));
    assert_eq!(pt(&runner, infantry), (Some(2), Some(3)));
    for _ in 0..60 {
        if runner.state().active_player == P1 {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attack");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    assert_eq!(runner.state().active_player, P1);
    assert_eq!(pt(&runner, narset), (Some(3), Some(3)));
    assert_eq!(pt(&runner, infantry), (Some(1), Some(2)));
}
