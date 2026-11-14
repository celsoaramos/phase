//! Per-opponent superlative choice — Highcliff Felidar.
//!
//! Oracle text: "Vigilance / When this creature enters, for each opponent,
//! choose a creature with the greatest power among creatures that player
//! controls. Destroy those creatures."
//!
//! The controller makes one choice per opponent (CR 608.2c + CR 608.2d), none of
//! them a target (CR 115.10a). The "greatest power" comparison is measured among
//! THAT opponent's creatures only, so a bigger creature elsewhere (the
//! controller's, or another opponent's) never empties an opponent's pool; ties
//! are all offered. Every chosen creature is then destroyed (CR 701.8a).
//! Field report (2026-12-06): the clause was unparsed and nothing was destroyed.

use engine::game::scenario::{GameRunner, GameScenario};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{Effect, PerPlayerScope, ZoneOwner};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor, ZoneOpponentChooserPurpose};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const FELIDAR: &str = "Vigilance\nWhen this creature enters, for each opponent, choose a creature with the greatest power among creatures that player controls. Destroy those creatures.";

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn on_battlefield(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().battlefield.contains(&id)
}

fn controller(runner: &GameRunner, id: ObjectId) -> PlayerId {
    runner.state().objects[&id].controller
}

fn cast_felidar(runner: &mut GameRunner, felidar: ObjectId) {
    let pool = &mut runner
        .state_mut()
        .players
        .iter_mut()
        .find(|p| p.id == P0)
        .expect("P0 exists")
        .mana_pool;
    for _ in 0..5 {
        pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    for _ in 0..2 {
        pool.add(ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]));
    }
    let card_id = runner.state().objects[&felidar].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: felidar,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Highcliff Felidar");
}

/// Resolve everything, answering each per-opponent pool prompt with `pick`.
/// Returns each pool prompt's offered cards.
fn resolve_with(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[ObjectId]) -> Vec<ObjectId>,
) -> Vec<Vec<ObjectId>> {
    let mut prompts = Vec::new();
    for _ in 0..300 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneOpponentChooser {
                candidates,
                purpose: ZoneOpponentChooserPurpose::PerPlayerChoiceOrder,
                ..
            } => {
                runner
                    .act(GameAction::ChooseZoneOpponentChooser {
                        opponent: candidates[0],
                    })
                    .expect("order pick");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the Felidar's controller makes every choice");
                prompts.push(cards.clone());
                let chosen = pick(runner, &cards);
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("a legal pick is accepted");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            _ => break,
        }
    }
    prompts
}

#[test]
fn felidar_trigger_parses_to_per_opponent_choice() {
    let parsed = parse_oracle_text(
        FELIDAR,
        "Highcliff Felidar",
        &["Vigilance".to_string()],
        &["Creature".to_string()],
        &[],
    );
    let trigger = parsed.triggers.first().expect("ETB trigger");
    let execute = trigger.execute.as_deref().expect("trigger body");
    assert!(
        matches!(
            &*execute.effect,
            Effect::ChooseFromZone {
                zone_owner: ZoneOwner::Each(PerPlayerScope::Opponents),
                ..
            }
        ),
        "{:?}",
        execute.effect
    );
    let sub = execute.sub_ability.as_deref().expect("destroy follow-up");
    assert!(
        matches!(&*sub.effect, Effect::DestroyAll { .. }),
        "{:?}",
        sub.effect
    );
}

#[test]
fn felidar_destroys_greatest_power_creature_of_each_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let p0_giant = scenario.add_creature(P0, "P0 Giant", 7, 7).id();
    let p1_big_a = scenario.add_creature(P1, "P1 Big A", 4, 4).id();
    let p1_big_b = scenario.add_creature(P1, "P1 Big B", 4, 1).id();
    let p1_small = scenario.add_creature(P1, "P1 Small", 2, 2).id();
    let p2_only = scenario.add_creature(P2, "P2 Only", 1, 1).id();
    let felidar = {
        let mut builder =
            scenario.add_creature_to_hand_from_oracle(P0, "Highcliff Felidar", 5, 5, FELIDAR);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 5,
        });
        builder.id()
    };
    let mut runner = scenario.build();

    cast_felidar(&mut runner, felidar);
    let prompts = resolve_with(&mut runner, |r, cards| {
        if controller(r, cards[0]) == P1 {
            vec![p1_big_a]
        } else {
            vec![cards[0]]
        }
    });

    assert_eq!(prompts.len(), 2, "one choice per opponent: {prompts:?}");
    let mut p1_pool = prompts
        .iter()
        .find(|cards| cards.contains(&p1_big_a))
        .expect("P1's pool was offered")
        .clone();
    p1_pool.sort();
    let mut expected = vec![p1_big_a, p1_big_b];
    expected.sort();
    assert_eq!(p1_pool, expected, "only P1's tied greatest-power creatures");
    assert!(
        prompts.iter().any(|cards| cards == &vec![p2_only]),
        "P2's only creature is its greatest: {prompts:?}"
    );

    assert!(
        !on_battlefield(&runner, p1_big_a),
        "chosen creature destroyed"
    );
    assert!(
        !on_battlefield(&runner, p2_only),
        "chosen creature destroyed"
    );
    assert!(on_battlefield(&runner, p1_big_b), "unchosen tie survives");
    assert!(
        on_battlefield(&runner, p1_small),
        "smaller creature survives"
    );
    assert!(
        on_battlefield(&runner, p0_giant),
        "the controller's creature survives"
    );
    assert!(on_battlefield(&runner, felidar), "the Felidar survives");
}
