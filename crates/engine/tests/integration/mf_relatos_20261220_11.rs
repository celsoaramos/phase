//! Relatos da mesa, rodada de 20/12/2026 11h.
//!
//! Repeated Reverberation: "When you next cast an instant spell, cast a sorcery
//! spell, or activate a loyalty ability this turn, copy that spell or ability
//! twice." The three-leg condition did not parse, so the whole line fell
//! through to a printed trigger with `TriggerMode::Unknown` and the spell did
//! nothing. It now creates the one-shot delayed trigger (CR 603.7) with an
//! instant-or-sorcery `SpellCast` leg and a loyalty-activation leg.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{DelayedTriggerCondition, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

const REVERBERATION: &str = "When you next cast an instant spell, cast a sorcery spell, or activate a loyalty ability this turn, copy that spell or ability twice. You may choose new targets for the copies.";
const DRAIN: &str = "Each opponent loses 3 life.";

fn pool(types: &[ManaType]) -> Vec<ManaUnit> {
    types
        .iter()
        .map(|t| ManaUnit::new(*t, ObjectId(0), false, vec![]))
        .collect()
}

fn mana(shards: &[ManaCostShard], generic: u32) -> ManaCost {
    ManaCost::Cost {
        shards: shards.to_vec(),
        generic,
    }
}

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

fn resolve_all(runner: &mut GameRunner) {
    for _ in 0..64 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: false }
            }
            other => panic!("unexpected prompt while resolving: {other:?}"),
        };
        runner.act(action).expect("resolve step");
    }
    panic!("stack did not settle");
}

#[test]
fn repeated_reverberation_parses_as_a_delayed_copy_trigger() {
    let parsed = parse_oracle_text(
        REVERBERATION,
        "Repeated Reverberation",
        &[],
        &["Instant".to_string()],
        &[],
    );
    assert!(parsed.triggers.is_empty(), "{:?}", parsed.triggers);
    let Effect::CreateDelayedTrigger {
        condition, effect, ..
    } = &*parsed.abilities[0].effect
    else {
        panic!(
            "expected CreateDelayedTrigger, got {:?}",
            parsed.abilities[0].effect
        );
    };
    let DelayedTriggerCondition::WhenNextEvent {
        trigger,
        or_trigger,
        ..
    } = condition
    else {
        panic!("expected WhenNextEvent, got {condition:?}");
    };
    assert_eq!(trigger.mode, TriggerMode::SpellCast);
    let alt = or_trigger.as_ref().expect("loyalty leg");
    assert_eq!(alt.mode, TriggerMode::LoyaltyAbilityActivated);
    assert!(alt.valid_card.is_none());
    assert!(
        matches!(*effect.effect, Effect::CopySpell { .. }),
        "{:?}",
        effect.effect
    );
}

#[test]
fn repeated_reverberation_copies_the_next_sorcery_twice() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let reverb = sc
        .add_spell_to_hand_from_oracle(P0, "Repeated Reverberation", true, REVERBERATION)
        .with_mana_cost(mana(&[ManaCostShard::Red, ManaCostShard::Red], 2))
        .id();
    let drain = sc
        .add_spell_to_hand_from_oracle(P0, "Drain", false, DRAIN)
        .with_mana_cost(mana(&[ManaCostShard::Black], 0))
        .id();
    sc.with_mana_pool(
        P0,
        pool(&[
            ManaType::Red,
            ManaType::Red,
            ManaType::Red,
            ManaType::Red,
            ManaType::Black,
        ]),
    );
    let mut runner = sc.build();
    let life = runner.state().players[P1.0 as usize].life;

    cast(&mut runner, reverb);
    resolve_all(&mut runner);
    assert_eq!(runner.state().objects[&reverb].zone, Zone::Graveyard);

    cast(&mut runner, drain);
    resolve_all(&mut runner);
    assert_eq!(
        runner.state().players[P1.0 as usize].life,
        life - 9,
        "the sorcery and its two copies each drain 3"
    );
}

// ---------------------------------------------------------------------------
// Expel the Interlopers
// ---------------------------------------------------------------------------

const EXPEL: &str = "Choose a number between 0 and 10. Destroy all creatures with power greater than or equal to the chosen number.";

#[derive(Default)]
struct Answers {
    target: Option<ObjectId>,
    x: Option<u32>,
    choice: Option<&'static str>,
}

/// Answers announcement and resolution prompts until the stack is empty.
fn drive(runner: &mut GameRunner, answers: &Answers) -> Vec<String> {
    let mut seen = Vec::new();
    for _ in 0..64 {
        let wf = runner.state().waiting_for.clone();
        seen.push(
            format!("{wf:?}")
                .split([' ', '{', '('])
                .next()
                .unwrap_or_default()
                .to_string(),
        );
        let action = match wf {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return seen,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { ref selection, .. } => {
                let want = TargetRef::Object(answers.target.expect("a target"));
                // A per-opponent seat header comes first when it is not
                // auto-filled: answer it with its only legal player.
                let pick = if selection.current_legal_targets.contains(&want) {
                    want
                } else {
                    selection.current_legal_targets[0].clone()
                };
                GameAction::ChooseTarget { target: Some(pick) }
            }
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX {
                value: answers.x.expect("an X value"),
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: answers.choice.expect("a named choice").to_string(),
            },
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the prompt accepts its answer");
    }
    panic!("did not settle");
}

#[test]
fn expel_the_interlopers_spares_creatures_below_the_chosen_number() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let small = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let mid = sc.add_creature(P0, "Hill Giant", 3, 3).id();
    let big = sc.add_creature(P1, "Craw Wurm", 6, 4).id();
    let expel = sc
        .add_spell_to_hand_from_oracle(P0, "Expel the Interlopers", false, EXPEL)
        .with_mana_cost(mana(&[ManaCostShard::White, ManaCostShard::White], 3))
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::White; 5]));
    let mut runner = sc.build();

    cast(&mut runner, expel);
    drive(
        &mut runner,
        &Answers {
            choice: Some("5"),
            ..Default::default()
        },
    );
    assert_eq!(runner.state().objects[&big].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&small].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&mid].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Shellshock
// ---------------------------------------------------------------------------

const SHELLSHOCK: &str = "For each opponent, choose up to one target creature that player controls. Shellshock deals X damage to each of those creatures. You create a Mutagen token for each creature dealt damage this way. (They're artifacts with \"{1}, {T}, Sacrifice this token: Put a +1/+1 counter on target creature. Activate only as a sorcery.\")";

#[test]
fn shellshock_damages_the_chosen_creature_and_makes_a_mutagen() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let augur = sc.add_creature(P1, "Undead Augur", 2, 2).id();
    let shell = sc
        .add_spell_to_hand_from_oracle(P0, "Shellshock", false, SHELLSHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::Red; 3]));
    let mut runner = sc.build();

    cast(&mut runner, shell);
    let seen = drive(
        &mut runner,
        &Answers {
            target: Some(augur),
            x: Some(2),
            ..Default::default()
        },
    );
    assert_eq!(
        runner.state().objects[&augur].zone,
        Zone::Graveyard,
        "X=2 kills the 2/2 (prompts: {seen:?})"
    );
    let mutagens = runner
        .state()
        .objects
        .values()
        .filter(|o| o.name == "Mutagen" && o.zone == Zone::Battlefield && o.controller == P0)
        .count();
    assert_eq!(mutagens, 1);
}
