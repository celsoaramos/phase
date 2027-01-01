//! Cobertura do motor, bloco cel68: Tawnos's Coffin. A criatura exilada volta
//! virada com os marcadores anotados e as Auras exiladas com ela voltam presas
//! a ela, tanto quando o artefato desvira quanto quando sai do campo.
#![allow(dead_code)]

use engine::game::effects::attach;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

/// Oracle text as in the card data.
const TAWNOS_COFFIN: &str = "You may choose not to untap this artifact during your untap step.\n{3}, {T}: Exile target creature and all Auras attached to it. Note the number and kind of counters that were on that creature. When this artifact leaves the battlefield or becomes untapped, return that exiled card to the battlefield under its owner's control tapped with the noted number and kind of counters on it. If you do, return the other exiled cards to the battlefield under their owner's control attached to that permanent.";

struct Board {
    runner: GameRunner,
    coffin: ObjectId,
    victim: ObjectId,
    on_victim: ObjectId,
    bystander: ObjectId,
}

fn aura(scenario: &mut GameScenario, owner: PlayerId, name: &str) -> ObjectId {
    scenario
        .add_enchantment_from_oracle(
            owner,
            name,
            "Enchant creature\nEnchanted creature gets +1/+1.",
        )
        .with_subtypes(vec!["Aura"])
        .id()
}

/// P1's creature carries two +1/+1 counters and a stun counter and wears an
/// Aura; an unrelated creature carries a +1/+1 counter. P0 controls the
/// Coffin, with {3} floating for the activation and `spell` in hand.
fn board(spell_oracle: &str) -> (Board, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Victim", 2, 2).id();
    let bystander = scenario.add_creature(P1, "Bystander", 1, 1).id();
    let on_victim = aura(&mut scenario, P1, "Victim's Aura");
    let coffin = scenario
        .add_artifact_from_oracle(P0, "Tawnos's Coffin", TAWNOS_COFFIN)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Spell", true, spell_oracle)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    scenario
        .with_counter(victim, CounterType::Plus1Plus1, 2)
        .with_counter(victim, CounterType::Stun, 1)
        .with_counter(bystander, CounterType::Plus1Plus1, 1);
    // CR 602.2b: the activation's {3} is paid from the pool.
    scenario.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, coffin, false, Vec::new()))
            .collect(),
    );
    let mut runner = scenario.build();
    attach::attach_to(runner.state_mut(), on_victim, victim);
    (
        Board {
            runner,
            coffin,
            victim,
            on_victim,
            bystander,
        },
        spell,
    )
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..128 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority pass accepted");
            }
            WaitingFor::OrderTriggers { triggers, .. } => {
                let order: Vec<usize> = (0..triggers.len()).collect();
                let _ = runner.act(GameAction::OrderTriggers { order });
            }
            other => panic!("unexpected prompt while settling: {other:?}"),
        }
    }
    panic!("the board never settled: {:?}", runner.state().waiting_for);
}

/// Activate the Coffin on the Victim and let it resolve.
fn exile_victim(b: &mut Board) {
    let outcome = b
        .runner
        .activate(b.coffin, 0)
        .target_object(b.victim)
        .resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "{:?}",
        outcome.final_waiting_for()
    );
    settle(&mut b.runner);
    let state = b.runner.state();
    assert_eq!(state.objects[&b.victim].zone, Zone::Exile);
    assert_eq!(state.objects[&b.on_victim].zone, Zone::Exile);
    assert!(state.objects[&b.coffin].tapped, "{{T}} is part of the cost");
}

/// CR 122.2 + CR 607.2e: the counters ceased to exist when the Victim left the
/// battlefield; the note survives the loss of its last known information, as
/// when the Coffin stays tapped past the turn's cleanup.
fn forget_last_known_information(b: &mut Board) {
    b.runner.state_mut().lki_cache.clear();
}

fn assert_returned_with_note(b: &Board) {
    let state = b.runner.state();
    let victim = &state.objects[&b.victim];
    assert_eq!(victim.zone, Zone::Battlefield, "the exiled card returns");
    assert_eq!(victim.controller, P1, "under its owner's control");
    assert!(victim.tapped, "it returns tapped");
    assert_eq!(
        victim.counters.get(&CounterType::Plus1Plus1).copied(),
        Some(2),
        "with the noted +1/+1 counters"
    );
    assert_eq!(
        victim.counters.get(&CounterType::Stun).copied(),
        Some(1),
        "and the noted stun counter: every kind is noted"
    );
    let on_victim = &state.objects[&b.on_victim];
    assert_eq!(on_victim.zone, Zone::Battlefield, "the Aura returns too");
    assert_eq!(
        on_victim.attached_to,
        Some(AttachTarget::Object(b.victim)),
        "attached to the returned permanent"
    );
    assert_eq!(
        state.objects[&b.bystander]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(1),
        "the note names only the exiled creature's counters"
    );
}

/// CR 603.7a + CR 607.2e + CR 122.6: "When this artifact … becomes untapped" —
/// untapping the Coffin returns the Victim tapped with the noted counters, its
/// Aura attached to it.
#[test]
fn tawnos_coffin_returns_the_creature_with_its_noted_counters_when_it_untaps() {
    let (mut b, untap) = board("Untap target artifact.");
    exile_victim(&mut b);
    forget_last_known_information(&mut b);
    let outcome = b.runner.cast(untap).target_object(b.coffin).resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "{:?}",
        outcome.final_waiting_for()
    );
    settle(&mut b.runner);
    assert!(!b.runner.state().objects[&b.coffin].tapped);
    assert_returned_with_note(&b);
}

/// CR 603.7a + CR 607.2e + CR 122.6: "When this artifact leaves the
/// battlefield" — destroying the Coffin returns the Victim the same way.
#[test]
fn tawnos_coffin_returns_the_creature_with_its_noted_counters_when_it_leaves() {
    let (mut b, shatter) = board("Destroy target artifact.");
    exile_victim(&mut b);
    forget_last_known_information(&mut b);
    let outcome = b.runner.cast(shatter).target_object(b.coffin).resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "{:?}",
        outcome.final_waiting_for()
    );
    settle(&mut b.runner);
    assert_eq!(b.runner.state().objects[&b.coffin].zone, Zone::Graveyard);
    assert_returned_with_note(&b);
}

/// Control: a creature exiled with no counters on it comes back with none.
#[test]
fn tawnos_coffin_returns_a_creature_without_counters_with_none() {
    let (mut b, untap) = board("Untap target artifact.");
    b.runner
        .state_mut()
        .objects
        .get_mut(&b.victim)
        .expect("victim")
        .counters
        .clear();
    exile_victim(&mut b);
    let outcome = b.runner.cast(untap).target_object(b.coffin).resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "{:?}",
        outcome.final_waiting_for()
    );
    settle(&mut b.runner);
    let victim = &b.runner.state().objects[&b.victim];
    assert_eq!(victim.zone, Zone::Battlefield);
    assert!(victim.tapped);
    assert!(
        victim.counters.values().all(|count| *count == 0),
        "{:?}",
        victim.counters
    );
    assert!(b.runner.state().pending_etb_counters.is_empty());
}

/// CR 400.7 + CR 608.2c: "If you do" — when the exiled creature card has left
/// exile before the Coffin untaps, nothing returns: the Aura stays in exile and
/// no noted counter waits for a later entry.
#[test]
fn tawnos_coffin_returns_no_aura_when_the_creature_card_left_exile() {
    let (mut b, untap) = board("Untap target artifact.");
    exile_victim(&mut b);
    engine::game::zones::move_to_zone(
        b.runner.state_mut(),
        b.victim,
        Zone::Graveyard,
        &mut Vec::new(),
    );
    let outcome = b.runner.cast(untap).target_object(b.coffin).resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "{:?}",
        outcome.final_waiting_for()
    );
    settle(&mut b.runner);
    let state = b.runner.state();
    assert_eq!(state.objects[&b.victim].zone, Zone::Graveyard);
    assert_eq!(state.objects[&b.on_victim].zone, Zone::Exile);
    assert!(state.pending_etb_counters.is_empty());
}
