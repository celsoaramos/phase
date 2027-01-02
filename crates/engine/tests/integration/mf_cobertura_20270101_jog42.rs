//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 42: o gatilho
//! "quando uma mágica ou habilidade é posta na pilha" e a troca de alvo ao
//! acaso, jogados pelo motor com o texto Oracle verbatim.

use std::collections::BTreeSet;

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const GRIP_OF_CHAOS: &str = "Whenever a spell or ability is put onto the stack, if it has a single target, reselect its target at random. (Select from among all legal targets.)";

const DESTROY_ONE: &str = "Destroy target creature.";
const TAP_TWO: &str = "Tap two target creatures.";
const DRAW_ONE: &str = "Draw a card.";
const PINGER: &str = "{T}: This creature deals 1 damage to any target.";

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn drain_stack(runner: &mut GameRunner) {
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(runner, GameAction::PassPriority);
    }
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[usize::from(player.0)].life
}

fn grip_triggers_on_stack(runner: &GameRunner, grip: ObjectId) -> usize {
    runner
        .state()
        .stack
        .iter()
        .filter(|entry| {
            matches!(entry.kind, StackEntryKind::TriggeredAbility { .. }) && entry.source_id == grip
        })
        .count()
}

struct Table {
    runner: GameRunner,
    grip: Option<ObjectId>,
    bears: [ObjectId; 2],
    spell: ObjectId,
}

/// Three players. P2 controls Grip of Chaos (when `with_grip`), P1 controls two
/// bears, P0 holds a free instant with `oracle`.
fn table(seed: u64, with_grip: bool, oracle: &str) -> Table {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let grip = with_grip.then(|| {
        sc.add_enchantment_from_oracle(P2, "Grip of Chaos", GRIP_OF_CHAOS)
            .id()
    });
    let bears = [
        sc.add_creature(P1, "Bear A", 2, 2).id(),
        sc.add_creature(P1, "Bear B", 2, 2).id(),
    ];
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Test Spell", true, oracle)
        .id();
    Table {
        runner: sc.build(),
        grip,
        bears,
        spell,
    }
}

/// CR 405.1 + CR 603.4 + CR 115.7: the one-target spell is put onto the stack,
/// Grip of Chaos triggers above it, and its target is reselected at random
/// among the legal targets: over several games each bear dies at least once,
/// always exactly one of them.
#[test]
fn grip_of_chaos_reselects_a_single_target_spell_at_random() {
    let mut victims = BTreeSet::new();
    for seed in 0..16 {
        let mut t = table(seed, true, DESTROY_ONE);
        let grip = t.grip.unwrap();
        t.runner.cast(t.spell).target_object(t.bears[0]).commit();
        assert_eq!(
            grip_triggers_on_stack(&t.runner, grip),
            1,
            "Grip of Chaos triggers for the one-target spell"
        );
        assert!(
            matches!(
                t.runner.state().stack.last().map(|entry| &entry.kind),
                Some(StackEntryKind::TriggeredAbility { .. })
            ),
            "the trigger sits above the spell"
        );
        drain_stack(&mut t.runner);
        let dead: Vec<usize> = (0..2)
            .filter(|&i| zone(&t.runner, t.bears[i]) == Zone::Graveyard)
            .collect();
        assert_eq!(dead.len(), 1, "exactly one bear dies (seed {seed})");
        victims.insert(dead[0]);
    }
    assert_eq!(
        victims,
        BTreeSet::from([0, 1]),
        "the new target is picked at random among the legal targets"
    );
}

/// Control: without Grip of Chaos, the chosen bear always dies.
#[test]
fn without_grip_the_chosen_target_stays() {
    for seed in 0..6 {
        let mut t = table(seed, false, DESTROY_ONE);
        t.runner.cast(t.spell).target_object(t.bears[0]).commit();
        drain_stack(&mut t.runner);
        assert_eq!(zone(&t.runner, t.bears[0]), Zone::Graveyard);
        assert_eq!(zone(&t.runner, t.bears[1]), Zone::Battlefield);
    }
}

/// CR 603.4 + CR 115.9a: a spell with two targets, or none, doesn't make the
/// intervening "if it has a single target" true, so Grip of Chaos doesn't
/// trigger; nor does its own target-less trigger retrigger it.
#[test]
fn grip_of_chaos_ignores_spells_without_a_single_target() {
    let mut t = table(1, true, TAP_TWO);
    let grip = t.grip.unwrap();
    t.runner.cast(t.spell).target_objects(&t.bears).commit();
    assert_eq!(grip_triggers_on_stack(&t.runner, grip), 0, "two targets");
    drain_stack(&mut t.runner);
    assert!(t
        .bears
        .iter()
        .all(|&bear| t.runner.state().objects[&bear].tapped));

    let mut t = table(1, true, DRAW_ONE);
    let grip = t.grip.unwrap();
    t.runner.cast(t.spell).commit();
    assert_eq!(grip_triggers_on_stack(&t.runner, grip), 0, "no target");
    assert_eq!(t.runner.state().stack.len(), 1, "only the spell");
}

/// CR 405.1 + CR 602.2a: an activated ability put onto the stack triggers Grip
/// of Chaos too. The pinger's single target is reselected at random among every
/// legal target (the three players and the creatures), so over several games
/// the damage lands somewhere other than the chosen player.
#[test]
fn grip_of_chaos_reselects_an_activated_ability() {
    let mut hit = BTreeSet::new();
    for seed in 0..16 {
        let mut sc = GameScenario::new_n_player(3, seed);
        sc.at_phase(Phase::PreCombatMain);
        let grip = sc
            .add_enchantment_from_oracle(P2, "Grip of Chaos", GRIP_OF_CHAOS)
            .id();
        let pinger = sc.add_creature_from_oracle(P0, "Pinger", 1, 1, PINGER).id();
        sc.add_creature(P1, "Bear A", 2, 2);
        let mut runner = sc.build();
        runner
            .state_mut()
            .objects
            .get_mut(&pinger)
            .unwrap()
            .summoning_sick = false;
        act(
            &mut runner,
            GameAction::ActivateAbility {
                source_id: pinger,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            },
        );
        if let WaitingFor::TargetSelection { .. } = runner.state().waiting_for {
            act(
                &mut runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            );
        }
        assert_eq!(
            grip_triggers_on_stack(&runner, grip),
            1,
            "the activated ability triggers Grip of Chaos"
        );
        drain_stack(&mut runner);
        let lost: Vec<PlayerId> = [P0, P1, P2]
            .into_iter()
            .filter(|&p| life(&runner, p) == 19)
            .collect();
        assert!(lost.len() <= 1, "one target at most (seed {seed})");
        hit.insert(lost.first().copied());
    }
    assert!(
        hit.len() >= 2,
        "the pinger's target moves at random: {hit:?}"
    );
}

const SPARKER: &str = "When this creature enters, it deals 1 damage to any target.";

/// CR 405.1 + CR 603.3: a triggered ability put onto the stack triggers Grip of
/// Chaos as well: the enters trigger's single target is reselected at random.
#[test]
fn grip_of_chaos_reselects_a_triggered_ability() {
    let mut hit = BTreeSet::new();
    for seed in 0..16 {
        let mut sc = GameScenario::new_n_player(3, seed);
        sc.at_phase(Phase::PreCombatMain);
        let grip = sc
            .add_enchantment_from_oracle(P2, "Grip of Chaos", GRIP_OF_CHAOS)
            .id();
        let sparker = sc
            .add_creature_to_hand_from_oracle(P0, "Sparker", 1, 1, SPARKER)
            .id();
        let mut runner = sc.build();
        runner.cast(sparker).commit();
        assert_eq!(
            grip_triggers_on_stack(&runner, grip),
            0,
            "the creature spell has no target"
        );
        let mut saw_grip = false;
        for _ in 0..40 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    act(
                        &mut runner,
                        GameAction::ChooseTarget {
                            target: Some(TargetRef::Player(P1)),
                        },
                    );
                }
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    saw_grip |= grip_triggers_on_stack(&runner, grip) == 1;
                    act(&mut runner, GameAction::PassPriority);
                }
                _ => break,
            }
        }
        assert!(
            saw_grip,
            "the enters trigger triggers Grip of Chaos (seed {seed})"
        );
        let lost: Vec<PlayerId> = [P0, P1, P2]
            .into_iter()
            .filter(|&p| life(&runner, p) == 19)
            .collect();
        assert!(lost.len() <= 1, "one target at most (seed {seed})");
        hit.insert(lost.first().copied());
    }
    assert!(
        hit.len() >= 2,
        "the trigger's target moves at random: {hit:?}"
    );
}

const COPY_IT: &str = "Copy target instant or sorcery spell.";

/// CR 707.10 + CR 405.1: a copy of a spell is put onto the stack without being
/// cast, and Grip of Chaos triggers for it as well. Three stack objects get a
/// single target here — the destroy spell, the copy spell aimed at it, and the
/// copy it makes — so three Grip of Chaos triggers go on the stack in turn.
#[test]
fn grip_of_chaos_triggers_for_a_copy_put_onto_the_stack() {
    let mut sc = GameScenario::new_n_player(3, 5);
    sc.at_phase(Phase::PreCombatMain);
    let grip = sc
        .add_enchantment_from_oracle(P2, "Grip of Chaos", GRIP_OF_CHAOS)
        .id();
    let bear = sc.add_creature(P1, "Bear A", 2, 2).id();
    let destroy = sc
        .add_spell_to_hand_from_oracle(P0, "Test Spell", true, DESTROY_ONE)
        .id();
    let copier = sc
        .add_spell_to_hand_from_oracle(P0, "Copier", true, COPY_IT)
        .id();
    let mut runner = sc.build();
    runner.cast(destroy).target_object(bear).commit();
    let spell_on_stack = runner
        .state()
        .stack
        .iter()
        .find(|entry| matches!(entry.kind, StackEntryKind::Spell { .. }))
        .map(|entry| entry.id)
        .expect("the destroy spell is on the stack");
    runner.cast(copier).target_object(spell_on_stack).commit();
    let mut seen = BTreeSet::new();
    for _ in 0..60 {
        if !matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            || runner.state().stack.is_empty()
        {
            break;
        }
        for entry in runner.state().stack.iter() {
            if matches!(entry.kind, StackEntryKind::TriggeredAbility { .. })
                && entry.source_id == grip
            {
                seen.insert(entry.id);
            }
        }
        act(&mut runner, GameAction::PassPriority);
    }
    assert_eq!(
        seen.len(),
        3,
        "destroy spell, copy spell and the copy: {seen:?}"
    );
    assert_eq!(
        zone(&runner, bear),
        Zone::Graveyard,
        "the only legal target dies"
    );
}
