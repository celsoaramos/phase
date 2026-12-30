//! Faixa C cobertura (mec53): defects found by the marcadas-C triage, each card
//! played through the production reducer with its printed Oracle text beside a
//! control case.

use engine::game::game_object::AttachTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityTag, ContinuousModification, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::{CoreType, Supertype};
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, GameRng, RandomDraw, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

use engine::types::zones::Zone;
use rand::Rng;

const P2: PlayerId = PlayerId(2);

/// Pin the run's RNG so the coin flips come out as `outcomes`, in order.
fn pin_outcomes(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("bounded seed search finds the requested outcome sequence");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// Hand the turn and priority to `player` in the precombat main phase.
fn give_turn(runner: &mut GameRunner, player: PlayerId) {
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = WaitingFor::Priority { player };
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

// ---------------------------------------------------------------- Planar Chaos

const PLANAR_CHAOS: &str = "At the beginning of your upkeep, flip a coin. If you lose the flip, sacrifice this enchantment.\nWhenever a player casts a spell, that player flips a coin. If they lose the flip, counter that spell.";

/// P0 controls Planar Chaos; on P1's turn, P1 casts "You gain 3 life." with the
/// caster's flip pinned to `won`. Returns P1's life gain, the zone of the spell
/// and who flipped.
fn planar_chaos_cast(won: bool) -> (i32, Zone, Vec<PlayerId>) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Planar Chaos", PLANAR_CHAOS);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Gift of Life", false, "You gain 3 life.")
        .id();
    let mut runner = scenario.build();
    give_turn(&mut runner, P1);
    pin_outcomes(&mut runner, &[won]);
    let before = life(&runner, P1);
    let outcome = runner.cast(spell).resolve();
    let flippers = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, .. } => Some(*player_id),
            _ => None,
        })
        .collect();
    (life(&runner, P1) - before, outcome.zone_of(spell), flippers)
}

/// CR 705.2 + CR 608.2c + CR 701.6a: the caster flips; losing the flip counters
/// the spell, so its effect never happens.
#[test]
fn planar_chaos_counters_the_spell_when_its_caster_loses_the_flip() {
    let (gain, zone, flippers) = planar_chaos_cast(false);
    assert_eq!(
        flippers,
        vec![P1],
        "the caster flips, not Planar Chaos' controller"
    );
    assert_eq!(gain, 0, "the countered spell gains no life");
    assert_eq!(zone, Zone::Graveyard);
}

/// Control: winning the flip leaves the spell alone and it resolves.
#[test]
fn planar_chaos_lets_the_spell_resolve_when_its_caster_wins_the_flip() {
    let (gain, zone, flippers) = planar_chaos_cast(true);
    assert_eq!(flippers, vec![P1]);
    assert_eq!(gain, 3, "the uncountered spell resolves");
    assert_eq!(zone, Zone::Graveyard);
}

// ------------------------------------------------------------- The Ninth Doctor

const NINTH_DOCTOR: &str = "Haste\nInto the TARDIS \u{2014} Whenever The Ninth Doctor becomes untapped during your untap step, you get an additional upkeep step after this step.";

/// Pass from P2's end step through P0's next turn up to its draw step,
/// counting the upkeep steps P0's turn begins.
fn upkeeps_of_p0_next_turn(runner: &mut GameRunner) -> usize {
    let mut upkeeps = 0;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::Draw {
            return upkeeps;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt before P0's draw step: {other:?}"),
        };
        let result = runner.act(action).expect("passing priority is legal");
        upkeeps += result
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    GameEvent::PhaseChanged {
                        phase: Phase::Upkeep
                    }
                )
            })
            .count();
    }
    panic!("P0's draw step was never reached");
}

/// P0's Ninth Doctor, `tapped` or not, at the end of P2's turn (P0 is next).
fn ninth_doctor_board(tapped: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::End);
    let doctor = scenario
        .add_creature_from_oracle(P0, "The Ninth Doctor", 3, 3, NINTH_DOCTOR)
        .id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    give_turn(&mut runner, P2);
    runner.state_mut().objects.get_mut(&doctor).unwrap().tapped = tapped;
    (runner, doctor)
}

/// CR 502.3 + CR 603.2 + CR 500.9: untapping in P0's untap step triggers, and
/// P0's turn gets a second upkeep step.
#[test]
fn ninth_doctor_untapping_in_your_untap_step_adds_an_upkeep() {
    let (mut runner, doctor) = ninth_doctor_board(true);
    assert_eq!(upkeeps_of_p0_next_turn(&mut runner), 2);
    assert!(!runner.state().objects[&doctor].tapped);
}

/// Control: nothing to untap, so the turn has its one upkeep.
#[test]
fn ninth_doctor_already_untapped_adds_no_upkeep() {
    let (mut runner, _) = ninth_doctor_board(false);
    assert_eq!(upkeeps_of_p0_next_turn(&mut runner), 1);
}

/// Control: an untap outside the untap step (a spell in the main phase) does
/// not trigger.
#[test]
fn ninth_doctor_untapped_by_a_spell_does_not_trigger() {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let doctor = scenario
        .add_creature_from_oracle(P0, "The Ninth Doctor", 3, 3, NINTH_DOCTOR)
        .id();
    let untap = scenario
        .add_spell_to_hand_from_oracle(P0, "Refresh", true, "Untap target creature.")
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&doctor).unwrap().tapped = true;
    let outcome = runner.cast(untap).target_object(doctor).resolve();
    assert_eq!(outcome.zone_of(untap), Zone::Graveyard);
    assert!(
        !runner.state().objects[&doctor].tapped,
        "the spell untaps it"
    );
    assert!(
        runner.state().stack.is_empty(),
        "no Into the TARDIS trigger"
    );
    assert!(runner.state().extra_phases.is_empty());
}

#[test]
fn ninth_doctor_parses_the_untap_step_window() {
    let parsed = engine::parser::parse_oracle_text(
        NINTH_DOCTOR,
        "The Ninth Doctor",
        &["Haste".to_string()],
        &["Creature".to_string()],
        &[],
    );
    let trigger = &parsed.triggers[0];
    assert_eq!(trigger.mode, engine::types::triggers::TriggerMode::Untaps);
    assert!(
        trigger.condition.is_some(),
        "the untap-step window is kept on the trigger"
    );
}

// ------------------------------------------------------------ The Eleventh Hour

const ELEVENTH_HOUR: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} Search your library for a Doctor card, reveal it, put it into your hand, then shuffle.\nII \u{2014} Create a Food token and a 1/1 white Human creature token with \"Doctor spells you cast cost {1} less to cast.\"\nIII \u{2014} Create a token that's a copy of target creature, except it's a legendary Alien named Prisoner Zero.";

/// P0's Eleventh Hour on chapter II, from P0's upkeep to its precombat main:
/// chapter III copies `target` (answering its target prompt). Returns the token.
fn eleventh_hour_copies(
    build: impl FnOnce(&mut GameScenario) -> ObjectId,
) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::Upkeep);
    let saga = scenario
        .add_creature(P0, "The Eleventh Hour", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(ELEVENTH_HOUR)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    let target = build(&mut scenario);
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    // The creature-type list is loaded from the card database in a real game;
    // the scenario starts with none, so name the ones this board uses (CR 205.3m).
    runner.state_mut().all_creature_types = vec!["Human".into(), "Soldier".into(), "Alien".into()];
    for _ in 0..200 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal action");
    }
    let token = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Prisoner Zero")
        .expect("chapter III creates Prisoner Zero");
    (runner, token)
}

/// CR 707.9b + CR 205.1a + CR 714.2b: the copy keeps the copied card types and
/// power, becomes legendary, and Alien replaces its creature types.
#[test]
fn eleventh_hour_copy_is_a_legendary_alien_named_prisoner_zero() {
    let (runner, token) = eleventh_hour_copies(|scenario| {
        scenario
            .add_creature(P1, "Veteran Soldier", 3, 2)
            .with_subtypes(vec!["Human", "Soldier"])
            .id()
    });
    let token = &runner.state().objects[&token];
    assert!(token.card_types.supertypes.contains(&Supertype::Legendary));
    assert_eq!(token.card_types.core_types, vec![CoreType::Creature]);
    assert_eq!(token.card_types.subtypes, vec!["Alien".to_string()]);
    assert_eq!((token.power, token.toughness), (Some(3), Some(2)));
    assert_eq!(token.controller, P0);
}

/// The card's ruling: the token keeps card types such as artifact but loses
/// any non-Alien subtype, Vehicle included. The original is untouched.
#[test]
fn eleventh_hour_copy_loses_non_alien_subtypes_but_keeps_card_types() {
    let mut original = ObjectId(0);
    let (runner, token) = eleventh_hour_copies(|scenario| {
        original = scenario
            .add_creature(P2, "Pilot Mech", 4, 4)
            .as_artifact_creature()
            .with_subtypes(vec!["Human", "Vehicle"])
            .id();
        original
    });
    let copy = &runner.state().objects[&token];
    assert!(copy.card_types.core_types.contains(&CoreType::Artifact));
    assert!(copy.card_types.core_types.contains(&CoreType::Creature));
    assert_eq!(copy.card_types.subtypes, vec!["Alien".to_string()]);
    let original = &runner.state().objects[&original];
    assert_eq!(original.name, "Pilot Mech");
    assert!(!original
        .card_types
        .supertypes
        .contains(&Supertype::Legendary));
    assert!(original
        .card_types
        .subtypes
        .iter()
        .any(|subtype| subtype == "Vehicle"));
}

// ---------------------------------------------------------------------------
// The Parting of the Ways
// ---------------------------------------------------------------------------

const PARTING_OF_THE_WAYS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI \u{2014} Exile the top five cards of your library. For each nonland card exiled this way, put a number of time counters on that card equal to its mana value. If it doesn't have suspend, it gains suspend.\nII \u{2014} Time travel, then time travel.\nIII \u{2014} For each opponent, destroy up to one target artifact that player controls.";

/// P0's Saga with `lore` counters at P0's upkeep; `build` stages the rest.
fn parting_board(lore: u32, build: impl FnOnce(&mut GameScenario)) -> GameRunner {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::Upkeep);
    let saga = scenario
        .add_creature(P0, "The Parting of the Ways", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(PARTING_OF_THE_WAYS)
        .id();
    scenario.with_counter(saga, CounterType::Lore, lore);
    build(&mut scenario);
    scenario.build()
}

/// Passes priority until P0's precombat main with an empty stack, answering
/// each prompt with `answer`.
fn run_to_main(runner: &mut GameRunner, mut answer: impl FnMut(&WaitingFor) -> GameAction) {
    for _ in 0..200 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => answer(other),
        };
        runner.act(action).expect("legal action");
    }
    panic!("did not reach the main phase");
}

fn time_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Time)
        .copied()
        .unwrap_or(0)
}

/// CR 714.2b + CR 702.62a: chapter I exiles the top five; each nonland card
/// gets time counters equal to its mana value and suspend unless it has it;
/// lands get nothing.
#[test]
fn parting_of_the_ways_chapter_one_suspends_each_nonland_card_by_mana_value() {
    use engine::game::keywords::{effective_suspend_cost, object_has_effective_keyword_kind};
    use engine::types::keywords::{Keyword, KeywordKind};
    use engine::types::mana::ManaCost;

    let mut ids = Vec::new();
    let mut runner = parting_board(0, |sc| {
        // Each add goes on top, so stage bottom-up. Library, top first:
        // Drawn Card (the draw step), L1, S3, S2 (has suspend), L2, S1, Below.
        let below = sc.add_card_to_library_top(P0, "Below The Five");
        let s1 = sc
            .add_spell_to_library_top(P0, "One Drop", false)
            .with_mana_cost(ManaCost::generic(1))
            .id();
        let l2 = sc.add_land_to_library_top(P0, "Land Two").id();
        let mut s2 = sc.add_spell_to_library_top(P0, "Two Drop", false);
        s2.with_keyword(Keyword::Suspend {
            count: 4,
            cost: ManaCost::generic(1),
        });
        let s2 = s2.with_mana_cost(ManaCost::generic(2)).id();
        let s3 = sc
            .add_spell_to_library_top(P0, "Three Drop", true)
            .with_mana_cost(ManaCost::generic(3))
            .id();
        let l1 = sc.add_land_to_library_top(P0, "Land One").id();
        let drawn = sc.add_card_to_library_top(P0, "Drawn Card");
        ids = vec![l1, s3, s2, l2, s1, below, drawn];
    });
    run_to_main(&mut runner, |other| panic!("unexpected prompt: {other:?}"));

    let [l1, s3, s2, l2, s1, below, drawn] = ids[..] else {
        unreachable!()
    };
    for id in [l1, s3, s2, l2, s1] {
        assert_eq!(
            runner.state().objects[&id].zone,
            Zone::Exile,
            "all five are exiled"
        );
    }
    assert_eq!(runner.state().objects[&drawn].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&below].zone, Zone::Library);
    assert_eq!(time_counters(&runner, s3), 3);
    assert_eq!(time_counters(&runner, s2), 2);
    assert_eq!(time_counters(&runner, s1), 1);
    assert_eq!(time_counters(&runner, l1), 0, "lands get no counters");
    assert_eq!(time_counters(&runner, l2), 0);
    for id in [s3, s2, s1] {
        assert!(
            object_has_effective_keyword_kind(runner.state(), id, KeywordKind::Suspend),
            "each nonland card is suspended"
        );
    }
    assert!(!object_has_effective_keyword_kind(
        runner.state(),
        l1,
        KeywordKind::Suspend
    ));
    // The card that already had suspend keeps its own printed suspend.
    assert_eq!(
        effective_suspend_cost(runner.state(), s2),
        Some(ManaCost::generic(1))
    );
}

/// CR 701.56a: chapter II time travels twice, so a suspended card can gain
/// (or lose) two time counters.
#[test]
fn parting_of_the_ways_chapter_two_time_travels_twice() {
    use engine::types::game_state::TimeTravelPhase;
    use engine::types::keywords::Keyword;
    use engine::types::mana::ManaCost;

    let mut card = ObjectId(0);
    let mut runner = parting_board(1, |sc| {
        let mut c = sc.add_spell_to_exile(P0, "Suspended Spell", false);
        c.with_keyword(Keyword::Suspend {
            count: 3,
            cost: ManaCost::generic(1),
        });
        card = c.id();
        sc.with_counter(card, CounterType::Time, 3);
        sc.with_library_top(P0, &["Drawn Card"]);
    });
    let mut adds = 0;
    run_to_main(&mut runner, |waiting| match waiting {
        WaitingFor::TimeTravelChoice {
            phase, eligible, ..
        } => match phase {
            TimeTravelPhase::Remove => GameAction::SelectTargets {
                targets: Vec::new(),
            },
            TimeTravelPhase::Add => {
                adds += 1;
                GameAction::SelectTargets {
                    targets: eligible.clone(),
                }
            }
        },
        other => panic!("unexpected prompt: {other:?}"),
    });
    assert_eq!(adds, 2, "two time travels");
    assert_eq!(time_counters(&runner, card), 5, "3 + 1 + 1 time counters");
}

/// Answers chapter III's per-opponent slots one at a time: each opponent slot
/// takes the wanted artifact that opponent controls, or is skipped ("up to one").
/// Picking the caster's own artifact would be illegal, so it is never offered.
fn pick_per_opponent(waiting: &WaitingFor, wanted: &[ObjectId]) -> GameAction {
    let WaitingFor::TriggerTargetSelection { selection, .. } = waiting else {
        panic!("unexpected prompt: {waiting:?}");
    };
    let pick = selection
        .current_legal_targets
        .iter()
        .find(|t| matches!(t, TargetRef::Object(id) if wanted.contains(id)))
        .cloned();
    GameAction::ChooseTarget { target: pick }
}

/// CR 115.1 + CR 701.8a: chapter III picks up to one artifact per opponent;
/// the caster's own artifact is not a legal choice.
#[test]
fn parting_of_the_ways_chapter_three_destroys_one_artifact_per_opponent() {
    let (mut a0, mut a1, mut a2) = (ObjectId(0), ObjectId(0), ObjectId(0));
    let mut runner = parting_board(2, |sc| {
        a0 = sc.add_artifact_from_oracle(P0, "Mine", "").id();
        a1 = sc.add_artifact_from_oracle(P1, "Theirs One", "").id();
        a2 = sc.add_artifact_from_oracle(P2, "Theirs Two", "").id();
        sc.with_library_top(P0, &["Drawn Card"]);
    });
    run_to_main(&mut runner, |waiting| {
        pick_per_opponent(waiting, &[a0, a1, a2])
    });
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    assert_eq!(zone(a1), Zone::Graveyard);
    assert_eq!(zone(a2), Zone::Graveyard);
    assert_eq!(zone(a0), Zone::Battlefield, "the caster's artifact stays");
}

/// Control: "up to one" lets the caster skip an opponent.
#[test]
fn parting_of_the_ways_chapter_three_may_skip_an_opponent() {
    let (mut a1, mut a2) = (ObjectId(0), ObjectId(0));
    let mut runner = parting_board(2, |sc| {
        a1 = sc.add_artifact_from_oracle(P1, "Theirs One", "").id();
        a2 = sc.add_artifact_from_oracle(P2, "Theirs Two", "").id();
        sc.with_library_top(P0, &["Drawn Card"]);
    });
    run_to_main(&mut runner, |waiting| pick_per_opponent(waiting, &[a2]));
    assert_eq!(runner.state().objects[&a1].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&a2].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Armed with Proof / Arterial Alchemy / Dan Lewis — "are Equipment in addition
// to their other types and have "Equipped creature gets +N/+0" and equip {N}".
// ---------------------------------------------------------------------------

const ARMED_WITH_PROOF: &str = "When this enchantment enters, investigate twice. (To investigate, create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")\nClues you control are Equipment in addition to their other types and have \"Equipped creature gets +2/+0\" and equip {2}.";
const ARTERIAL_ALCHEMY: &str = "When this enchantment enters, create a Blood token for each opponent you have. (It's an artifact with \"{1}, {T}, Discard a card, Sacrifice this token: Draw a card.\")\nBlood tokens you control are Equipment in addition to their other types and have \"Equipped creature gets +2/+0\" and equip {2}.";
const DAN_LEWIS: &str = "Noncreature, non-Equipment artifacts you control are Equipment in addition to their other types and have \"Equipped creature gets +1/+0\" and equip {1}.\nDoctor's companion (You can have two commanders if the other is the Doctor.)";
const CLUE: &str = "{2}, Sacrifice this token: Draw a card.";

fn equip_index(runner: &GameRunner, id: ObjectId) -> Option<usize> {
    runner.state().objects[&id]
        .abilities
        .iter()
        .position(|a| a.ability_tag == Some(AbilityTag::Equip))
}

fn equip_count(runner: &GameRunner, id: ObjectId) -> usize {
    runner.state().objects[&id]
        .abilities
        .iter()
        .filter(|a| a.ability_tag == Some(AbilityTag::Equip))
        .count()
}

fn is_equipment(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .card_types
        .subtypes
        .iter()
        .any(|s| s == "Equipment")
}

/// Activate `source`'s equip ability onto `creature` with auto payment and
/// resolve it.
fn equip_onto(runner: &mut GameRunner, source: ObjectId, creature: ObjectId) {
    let index = equip_index(runner, source).expect("an equip ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("equip is activatable");
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(creature)),
                    })
                    .expect("the creature is a legal equip target");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt while equipping: {other:?}"),
        }
    }
    runner.advance_until_stack_empty();
}

fn colorless(n: usize) -> Vec<ManaUnit> {
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
        .collect()
}

/// CR 702.6a + CR 205.1b + CR 301.5: a Clue under Armed with Proof is an
/// Equipment with exactly one equip {2}; equipping it gives +2/+0.
#[test]
fn armed_with_proof_clue_equips_for_two() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(P0, colorless(2));
    scenario.add_enchantment_from_oracle(P0, "Armed with Proof", ARMED_WITH_PROOF);
    let clue = scenario
        .add_artifact_from_oracle(P0, "Clue", CLUE)
        .with_subtypes(vec!["Clue"])
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    evaluate_layers(runner.state_mut());

    assert!(is_equipment(&runner, clue), "the Clue is an Equipment");
    assert_eq!(equip_count(&runner, clue), 1, "one equip ability, not two");
    equip_onto(&mut runner, clue, bear);
    assert_eq!(
        runner.state().objects[&clue].attached_to,
        Some(AttachTarget::Object(bear))
    );
    let obj = &runner.state().objects[&bear];
    assert_eq!((obj.power, obj.toughness), (Some(4), Some(2)));
}

/// Control: an artifact that is not a Clue gets neither the type nor equip.
#[test]
fn armed_with_proof_leaves_other_artifacts_alone() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Armed with Proof", ARMED_WITH_PROOF);
    let rock = scenario.add_artifact_from_oracle(P0, "Rock", "").id();
    let mut runner = scenario.build();
    evaluate_layers(runner.state_mut());
    assert!(!is_equipment(&runner, rock));
    assert_eq!(equip_index(&runner, rock), None);
}

/// CR 702.6a + CR 613.6: Dan Lewis's affected set is fixed when its type
/// change applies, so a noncreature artifact that becomes an Equipment still
/// receives the granted equip {1} and the +1/+0 static; a creature artifact
/// does not.
#[test]
fn dan_lewis_artifacts_equip_for_one() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(P0, colorless(1));
    scenario
        .add_creature_from_oracle(P0, "Dan Lewis", 2, 3, DAN_LEWIS)
        .with_subtypes(vec!["Human"]);
    let rock = scenario.add_artifact_from_oracle(P0, "Rock", "").id();
    let golem = scenario.add_creature(P0, "Golem", 3, 3).id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&golem)
        .unwrap()
        .card_types
        .core_types
        .push(CoreType::Artifact);
    evaluate_layers(runner.state_mut());

    assert!(is_equipment(&runner, rock));
    assert_eq!(equip_count(&runner, rock), 1);
    equip_onto(&mut runner, rock, bear);
    let obj = &runner.state().objects[&bear];
    assert_eq!((obj.power, obj.toughness), (Some(3), Some(2)));
    assert_eq!(
        equip_index(&runner, golem),
        None,
        "creature artifacts excluded"
    );
}

/// Parser: each printed line grants exactly one equip ability beside the
/// quoted static.
#[test]
fn equipment_grant_lines_parse_one_equip() {
    for (name, oracle, types) in [
        (
            "Armed with Proof",
            ARMED_WITH_PROOF,
            vec!["Enchantment".to_string()],
        ),
        (
            "Arterial Alchemy",
            ARTERIAL_ALCHEMY,
            vec!["Enchantment".to_string()],
        ),
        ("Dan Lewis", DAN_LEWIS, vec!["Creature".to_string()]),
    ] {
        let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
        let grant = parsed
            .statics
            .iter()
            .find(|s| {
                s.modifications
                    .iter()
                    .any(|m| matches!(m, ContinuousModification::AddSubtype { subtype } if subtype == "Equipment"))
            })
            .unwrap_or_else(|| panic!("{name}: Equipment type grant"));
        let equips = grant
            .modifications
            .iter()
            .filter(|m| matches!(m, ContinuousModification::GrantAbility { definition } if definition.ability_tag == Some(AbilityTag::Equip)))
            .count();
        assert_eq!(equips, 1, "{name}: one granted equip");
        assert!(
            grant
                .modifications
                .iter()
                .any(|m| matches!(m, ContinuousModification::GrantStaticAbility { .. })),
            "{name}: the quoted +N/+0 static"
        );
    }
}

// ---------------------------------------------------------------------------
// Haldir, Lórien Lieutenant — "{5}{G}: Until end of turn, other Elves you
// control gain vigilance and get +1/+1 for each +1/+1 counter on Haldir."
// ---------------------------------------------------------------------------

const HALDIR: &str = "Haldir enters with X +1/+1 counters on it.\nVigilance\n{5}{G}: Until end of turn, other Elves you control gain vigilance and get +1/+1 for each +1/+1 counter on Haldir.";

/// Returns (elf, non-elf, haldir) after activating Haldir with `counters`.
fn haldir_activated(counters: u32) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut mana = colorless(5);
    mana.push(ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]));
    scenario.with_mana_pool(P0, mana);
    let haldir = scenario
        .add_creature_from_oracle(P0, "Haldir, Lórien Lieutenant", 0, 0, HALDIR)
        .with_subtypes(vec!["Elf", "Soldier"])
        .id();
    scenario.with_counter(haldir, CounterType::Plus1Plus1, counters);
    let elf = scenario
        .add_creature(P0, "Elf Warrior", 2, 2)
        .with_subtypes(vec!["Elf"])
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    let index = runner.state().objects[&haldir]
        .abilities
        .iter()
        .position(|a| a.cost.is_some())
        .expect("Haldir's activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: haldir,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Haldir's ability is activatable");
    runner.advance_until_stack_empty();
    (runner, elf, bear, haldir)
}

/// CR 613.1f + CR 613.4c: other Elves gain vigilance and +1/+1 per counter.
#[test]
fn haldir_gives_other_elves_vigilance_and_counter_scaled_pump() {
    let (runner, elf, bear, haldir) = haldir_activated(3);
    let elf_obj = &runner.state().objects[&elf];
    assert_eq!((elf_obj.power, elf_obj.toughness), (Some(5), Some(5)));
    assert!(
        elf_obj.has_keyword(&Keyword::Vigilance),
        "the Elf gains vigilance"
    );
    let bear_obj = &runner.state().objects[&bear];
    assert_eq!((bear_obj.power, bear_obj.toughness), (Some(2), Some(2)));
    assert!(
        !bear_obj.has_keyword(&Keyword::Vigilance),
        "non-Elves are untouched"
    );
    let haldir_obj = &runner.state().objects[&haldir];
    assert_eq!(
        (haldir_obj.power, haldir_obj.toughness),
        (Some(3), Some(3)),
        "\"other\" Elves: Haldir keeps only its own counters"
    );
}

/// Control: with no counters the Elf still gains vigilance but no P/T.
#[test]
fn haldir_with_no_counters_grants_only_vigilance() {
    let (runner, elf, _, _) = haldir_activated(0);
    let elf_obj = &runner.state().objects[&elf];
    assert_eq!((elf_obj.power, elf_obj.toughness), (Some(2), Some(2)));
    assert!(elf_obj.has_keyword(&Keyword::Vigilance));
}

// ---------------------------------------------------------------------------
// Brotherhood Scribe — "Whenever you get one or more {E} during your turn,
// creatures you control get +1/+1 until end of turn."
// ---------------------------------------------------------------------------

const BROTHERHOOD_SCRIBE: &str = "Metalcraft — {T}: You get {E} (an energy counter). Activate only if you control three or more artifacts.\nWhenever you get one or more {E} during your turn, creatures you control get +1/+1 until end of turn.";

/// Taps the Scribe for energy on P0's turn or on P1's turn; returns the
/// Scribe's and a second creature's power afterwards.
fn scribe_energy(on_own_turn: bool) -> (Option<i32>, Option<i32>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scribe = scenario
        .add_creature_from_oracle(P0, "Brotherhood Scribe", 1, 3, BROTHERHOOD_SCRIBE)
        .with_subtypes(vec!["Human", "Artificer"])
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    for name in ["Rock A", "Rock B", "Rock C"] {
        scenario.add_artifact_from_oracle(P0, name, "");
    }
    let mut runner = scenario.build();
    if !on_own_turn {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    let index = runner.state().objects[&scribe]
        .abilities
        .iter()
        .position(|a| a.cost.is_some())
        .expect("the energy ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: scribe,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("metalcraft is met");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().players[0].energy,
        1,
        "reach: the energy arrived"
    );
    let power = |id: ObjectId| runner.state().objects[&id].power;
    (power(scribe), power(bear))
}

/// CR 603.2: energy gained on your own turn triggers the pump.
#[test]
fn brotherhood_scribe_pumps_on_own_turn() {
    assert_eq!(scribe_energy(true), (Some(2), Some(3)));
}

/// Control: energy gained on an opponent's turn does not trigger.
#[test]
fn brotherhood_scribe_ignores_energy_on_opponents_turn() {
    assert_eq!(scribe_energy(false), (Some(1), Some(2)));
}

// ---------------------------------------------------------------------------
// Immovable Rod / Dimir Keyrune — a continuous predicate ("loses all
// abilities", "becomes a 2/2 …") followed by "and can't attack or block" /
// "and can't be blocked this turn".
// ---------------------------------------------------------------------------

const IMMOVABLE_ROD: &str = "You may choose not to untap this artifact during your untap step.\nWhenever this artifact becomes untapped, venture into the dungeon.\n{3}{W}, {T}: For as long as this artifact remains tapped, another target permanent loses all abilities and can't attack or block.";
const DIMIR_KEYRUNE: &str = "{T}: Add {U} or {B}.\n{U}{B}: This artifact becomes a 2/2 blue and black Horror artifact creature until end of turn and can't be blocked this turn.";

fn activate_costed(runner: &mut GameRunner, source: ObjectId, target: Option<ObjectId>) {
    let index = runner.state().objects[&source]
        .abilities
        .iter()
        .position(|a| matches!(a.cost, Some(ref cost) if !matches!(cost, engine::types::ability::AbilityCost::Tap)))
        .expect("the costed ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability is activatable");
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(target.expect("a target"))),
                    })
                    .expect("legal target");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.advance_until_stack_empty();
}

/// CR 613.1f + CR 611.2a: the target loses its abilities and can neither attack
/// nor block while the Rod stays tapped; another creature is untouched.
#[test]
fn immovable_rod_target_loses_abilities_and_cannot_attack_or_block() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut mana = colorless(3);
    mana.push(ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]));
    scenario.with_mana_pool(P0, mana);
    let rod = scenario
        .add_artifact_from_oracle(P0, "Immovable Rod", IMMOVABLE_ROD)
        .id();
    let drake = scenario
        .add_creature(P1, "Drake", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    let other = scenario.add_creature(P1, "Other", 2, 2).id();
    let attacker = scenario.add_creature(P0, "Attacker", 2, 2).id();
    let mut runner = scenario.build();
    activate_costed(&mut runner, rod, Some(drake));

    let state = runner.state();
    assert!(state.objects[&rod].tapped, "reach: the Rod paid {{T}}");
    assert!(!state.objects[&drake].has_keyword(&Keyword::Flying));
    assert!(engine::game::combat::creature_cant_attack(state, drake));
    assert!(!engine::game::combat::can_block_pair(
        state, drake, attacker
    ));
    assert!(!engine::game::combat::creature_cant_attack(state, other));
    assert!(engine::game::combat::can_block_pair(state, other, attacker));
}

/// CR 611.2a + CR 509.1b: the animated Keyrune can't be blocked this turn.
#[test]
fn dimir_keyrune_animates_unblockable() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]),
        ],
    );
    let keyrune = scenario
        .add_artifact_from_oracle(P0, "Dimir Keyrune", DIMIR_KEYRUNE)
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    assert!(!engine::game::combat::has_cant_be_blocked_static(
        runner.state(),
        keyrune
    ));
    activate_costed(&mut runner, keyrune, None);
    let state = runner.state();
    let obj = &state.objects[&keyrune];
    assert_eq!((obj.power, obj.toughness), (Some(2), Some(2)));
    assert!(obj.card_types.core_types.contains(&CoreType::Creature));
    assert!(engine::game::combat::has_cant_be_blocked_static(
        state, keyrune
    ));
    assert!(
        !engine::game::combat::has_cant_be_blocked_static(state, bear),
        "only the Keyrune"
    );
}

// ---------------------------------------------------------------------------
// Yennett, Cryptic Sovereign — "Whenever Yennett attacks, reveal the top card
// of your library. You may cast it without paying its mana cost if its mana
// value is odd. If you don't cast it, draw a card."
// ---------------------------------------------------------------------------

const YENNETT: &str = "Flying, vigilance, menace\nWhenever Yennett attacks, reveal the top card of your library. You may cast it without paying its mana cost if its mana value is odd. If you don't cast it, draw a card.";

/// Yennett attacks P1 (three players) with a creature card of mana value
/// `mana_value` on top of P0's library over two filler cards. Returns whether
/// the free cast was offered, where the top card ended up, and how many cards
/// P0's hand gained.
fn yennett_attacks_over(mana_value: u32) -> (bool, Zone, usize) {
    use engine::game::combat::AttackTarget;
    use engine::game::zones::create_object;
    use engine::types::identifiers::CardId;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let yennett = scenario
        .add_creature_from_oracle(P0, "Yennett, Cryptic Sovereign", 3, 5, YENNETT)
        .id();
    let mut runner = scenario.build();
    let state = runner.state_mut();
    let mut seed = |name: &str, generic: u32| {
        let id = create_object(
            state,
            CardId(state.next_object_id),
            P0,
            name.to_string(),
            Zone::Library,
        );
        let obj = state.objects.get_mut(&id).unwrap();
        obj.card_types.core_types = vec![CoreType::Creature];
        obj.base_card_types.core_types = vec![CoreType::Creature];
        obj.mana_cost = ManaCost::generic(generic);
        obj.power = Some(1);
        obj.toughness = Some(1);
        obj.base_power = Some(1);
        obj.base_toughness = Some(1);
        let player = state.players.iter_mut().find(|p| p.id == P0).unwrap();
        player.library.retain(|&o| o != id);
        player.library.insert(0, id);
        id
    };
    seed("Filler A", 1);
    seed("Filler B", 1);
    let top = seed("Revealed", mana_value);
    let hand_before = runner.state().players[0].hand.len();

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(yennett, AttackTarget::Player(P1))])
        .expect("Yennett attacks");
    let mut offered = false;
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && !matches!(
                runner.state().waiting_for,
                WaitingFor::OptionalEffectChoice { .. }
            )
            && runner.state().objects[&top].zone != Zone::Stack
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the free cast");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    (
        offered,
        state.objects[&top].zone,
        state.players[0].hand.len() - hand_before,
    )
}

/// CR 107.1 + CR 202.3 + CR 608.2c: an odd mana value lets Yennett's
/// controller cast the revealed card for free; having cast it, they draw
/// nothing.
#[test]
fn yennett_casts_an_odd_mana_value_card_for_free() {
    let (offered, zone, drawn) = yennett_attacks_over(3);
    assert!(offered, "an odd mana value offers the free cast");
    assert_eq!(zone, Zone::Battlefield, "the revealed creature was cast");
    assert_eq!(drawn, 0, "a cast card draws nothing");
}

/// Control: an even mana value offers no cast, so the "if you don't cast it"
/// draw puts the revealed card into the hand.
#[test]
fn yennett_draws_an_even_mana_value_card() {
    let (offered, zone, drawn) = yennett_attacks_over(2);
    assert!(!offered, "an even mana value offers no free cast");
    assert_eq!(zone, Zone::Hand, "the uncast card is drawn");
    assert_eq!(drawn, 1);
}

// ---------------------------------------------------------------------------
// Avatar of Fury / Tectonic Edge — "an opponent controls N or more lands" is
// checked one opponent at a time, never as the sum across opponents.
// ---------------------------------------------------------------------------

const AVATAR_OF_FURY: &str = "If an opponent controls seven or more lands, this spell costs {6} less to cast.\nFlying\n{R}: This creature gets +1/+0 until end of turn.";
const TECTONIC_EDGE: &str = "{T}: Add {C}.\n{1}, {T}, Sacrifice this land: Destroy target nonbasic land. Activate only if an opponent controls four or more lands.";

fn lands(scenario: &mut GameScenario, player: PlayerId, n: usize) -> Vec<ObjectId> {
    (0..n)
        .map(|i| {
            scenario
                .add_land(player, &format!("Land {}-{i}", player.0))
                .id()
        })
        .collect()
}

/// P0's Avatar of Fury in hand; P1 and P2 control `p1` and `p2` lands.
fn avatar_cost(p1: usize, p2: usize) -> engine::types::mana::ManaCost {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let avatar = {
        let mut builder = scenario.add_creature_to_hand(P0, "Avatar of Fury", 6, 6);
        builder
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red, ManaCostShard::Red],
                generic: 6,
            })
            .from_oracle_text_with_keywords(&["Flying"], AVATAR_OF_FURY);
        builder.id()
    };
    lands(&mut scenario, P1, p1);
    lands(&mut scenario, P2, p2);
    let runner = scenario.build();
    engine::game::casting::effective_spell_cost(runner.state(), P0, avatar)
        .expect("Avatar of Fury cost computes")
}

/// CR 102.3 + CR 601.2f: one opponent with seven lands takes {6} off.
#[test]
fn avatar_of_fury_discounted_by_one_opponent_with_seven_lands() {
    use engine::types::mana::{ManaCost, ManaCostShard};
    assert_eq!(
        avatar_cost(7, 0),
        ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Red],
            generic: 0,
        }
    );
}

/// Control: four and four lands across two opponents is eight in total, but
/// no single opponent controls seven, so the full cost stays.
#[test]
fn avatar_of_fury_not_discounted_by_lands_split_across_opponents() {
    use engine::types::mana::{ManaCost, ManaCostShard};
    assert_eq!(
        avatar_cost(4, 4),
        ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Red],
            generic: 6,
        }
    );
}

/// P0's Tectonic Edge with {1} floating; P1 and P2 control `p1` and `p2`
/// lands, P1's first one nonbasic. Returns whether the sacrifice ability
/// could be activated.
fn tectonic_edge_activates(p1: usize, p2: usize) -> bool {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let edge = scenario
        .add_land_from_oracle(P0, "Tectonic Edge", TECTONIC_EDGE)
        .id();
    lands(&mut scenario, P1, p1);
    lands(&mut scenario, P2, p2);
    scenario.with_mana_pool(P0, colorless(1));
    let mut runner = scenario.build();
    let index = runner.state().objects[&edge]
        .abilities
        .iter()
        .position(|a| {
            matches!(a.cost, Some(ref cost) if !matches!(cost, engine::types::ability::AbilityCost::Tap))
        })
        .expect("the sacrifice ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: edge,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 602.1b + CR 102.3: an opponent with four lands allows the activation.
#[test]
fn tectonic_edge_activates_against_one_opponent_with_four_lands() {
    assert!(tectonic_edge_activates(4, 0));
}

/// Control: two and two lands across two opponents is four in total, but no
/// single opponent controls four, so the activation is refused.
#[test]
fn tectonic_edge_refused_when_lands_are_split_across_opponents() {
    assert!(!tectonic_edge_activates(2, 2));
}

// ------------------------------------------------------- March of the Canonized

const MARCH_OF_THE_CANONIZED: &str = "When this enchantment enters, create X 1/1 white Vampire creature tokens with lifelink.\nAt the beginning of your upkeep, if your devotion to white and black is seven or greater, create a 4/3 white and black Vampire Demon creature token with flying.";

/// P0's March of the Canonized beside a permanent with `white` {W} and three
/// {B}, from the end of P2's turn through P0's upkeep. Before anything
/// resolves in that upkeep, `raise` more {W} are added to the devotee's cost.
/// Returns whether the upkeep trigger ever went on the stack and how many
/// Vampire Demon tokens P0 ends up with by P0's draw step.
fn march_upkeep(white: usize, raise: usize) -> (bool, usize) {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let shards = |w: usize| {
        let mut shards = vec![ManaCostShard::White; w];
        shards.extend([ManaCostShard::Black; 3]);
        shards
    };
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::End);
    scenario
        .add_creature(P0, "March of the Canonized", 0, 0)
        .as_enchantment()
        .from_oracle_text(MARCH_OF_THE_CANONIZED);
    let devotee = {
        let mut builder = scenario.add_creature(P0, "Devotee", 1, 1);
        builder.with_mana_cost(ManaCost::Cost {
            shards: shards(white),
            generic: 0,
        });
        builder.id()
    };
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    give_turn(&mut runner, P2);
    let mut on_stack = false;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::Draw {
            break;
        }
        if state.active_player == P0 && state.phase == Phase::Upkeep && !state.stack.is_empty() {
            if !on_stack {
                runner
                    .state_mut()
                    .objects
                    .get_mut(&devotee)
                    .unwrap()
                    .mana_cost = ManaCost::Cost {
                    shards: shards(white + raise),
                    generic: 0,
                };
            }
            on_stack = true;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt before P0's draw step: {other:?}"),
        };
        runner.act(action).expect("passing priority is legal");
    }
    let demons = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[id].name == "Vampire Demon")
        .count();
    (on_stack, demons)
}

/// CR 700.5 + CR 603.4: devotion to white and black of seven (four {W} and
/// three {B}) at the beginning of upkeep creates the Vampire Demon.
#[test]
fn march_of_the_canonized_creates_the_demon_at_seven_devotion() {
    assert_eq!(march_upkeep(4, 0), (true, 1));
}

/// CR 603.4: the condition is an intervening-if. With devotion six when the
/// upkeep begins the ability doesn't trigger at all, so devotion reaching
/// seven before the step's priority passes creates nothing.
#[test]
fn march_of_the_canonized_does_not_trigger_below_seven_devotion() {
    assert_eq!(march_upkeep(3, 1), (false, 0));
}

// ------------------------------------------------------------ Vraska the Unseen

const VRASKA_THE_UNSEEN: &str = "+1: Until your next turn, whenever a creature deals combat damage to Vraska the Unseen, destroy that creature.\n\u{2212}3: Destroy target nonland permanent.\n\u{2212}7: Create three 1/1 black Assassin creature tokens with \"Whenever this token deals combat damage to a player, that player loses the game.\"";

/// P0 activates Vraska's +1; on P1's turn one 2/2 attacks Vraska and another
/// attacks P0. Returns whether each attacker is still on the battlefield after
/// combat (Vraska-attacker, player-attacker).
fn vraska_plus_one_then_attacked() -> (bool, bool) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let vraska = scenario
        .add_planeswalker_from_oracle(P0, "Vraska the Unseen", "Vraska", 5, VRASKA_THE_UNSEEN)
        .id();
    let at_vraska = scenario.add_creature(P1, "Raider A", 2, 2).id();
    let at_player = scenario.add_creature(P1, "Raider B", 2, 2).id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: vraska,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the +1 is activatable");
    runner.advance_until_stack_empty();
    {
        let state = runner.state_mut();
        state.phase = Phase::PreCombatMain;
        state.turn_number += 1;
        for id in [at_vraska, at_player] {
            state.objects.get_mut(&id).unwrap().summoning_sick = false;
        }
    }
    give_turn(&mut runner, P1);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (at_vraska, AttackTarget::Planeswalker(vraska)),
            (at_player, AttackTarget::Player(P0)),
        ])
        .expect("the attack is accepted");
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            _ => break,
        }
    }
    runner.combat_damage();
    runner.advance_until_stack_empty();
    let on_battlefield = |id| runner.state().battlefield.contains(&id);
    (on_battlefield(at_vraska), on_battlefield(at_player))
}

/// CR 120.1 + CR 603.2: only the creature that dealt combat damage to Vraska
/// is destroyed; the one that hit P0 (control) survives.
#[test]
fn vraska_destroys_only_the_creature_that_damaged_her() {
    assert_eq!(vraska_plus_one_then_attacked(), (false, true));
}

const MILA: &str = "Whenever an opponent attacks one or more planeswalkers you control, put a loyalty counter on each planeswalker you control.\nWhenever a permanent you control becomes the target of a spell or ability an opponent controls, you may draw a card.";

/// P0 controls Mila and a planeswalker; P2 controls a planeswalker too. On
/// P1's turn a 2/2 attacks `target`. Returns the loyalty of P0's and P2's
/// planeswalkers after the declaration's triggers resolve.
fn mila_after_attack(attack_p0_walker: bool, attack_p2_walker: bool) -> (u32, u32) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Mila, Crafty Companion", 2, 3, MILA);
    let own = scenario
        .add_planeswalker_from_oracle(P0, "Walker A", "Ajani", 3, "+1: You gain 1 life.")
        .id();
    let other = scenario
        .add_planeswalker_from_oracle(P2, "Walker B", "Chandra", 3, "+1: You gain 1 life.")
        .id();
    let raider = scenario.add_creature(P1, "Raider", 2, 2).id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&raider)
        .unwrap()
        .summoning_sick = false;
    give_turn(&mut runner, P1);
    runner.advance_to_combat();
    let target = if attack_p0_walker {
        AttackTarget::Planeswalker(own)
    } else if attack_p2_walker {
        AttackTarget::Planeswalker(other)
    } else {
        AttackTarget::Player(P0)
    };
    runner
        .declare_attackers(&[(raider, target)])
        .expect("the attack is accepted");
    runner.advance_until_stack_empty();
    let loyalty = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Loyalty)
            .copied()
            .unwrap_or(0)
    };
    (loyalty(own), loyalty(other))
}

/// CR 508.3d + CR 506.2: an opponent attacking a planeswalker P0 controls
/// puts a loyalty counter on each planeswalker P0 controls (not on P2's).
#[test]
fn mila_adds_loyalty_when_an_opponent_attacks_your_planeswalker() {
    assert_eq!(mila_after_attack(true, false), (4, 3));
}

/// Controls: attacking P2's planeswalker or P0 directly does not trigger Mila.
#[test]
fn mila_ignores_attacks_on_other_planeswalkers_and_on_you() {
    assert_eq!(mila_after_attack(false, true), (3, 3));
    assert_eq!(mila_after_attack(false, false), (3, 3));
}

const CONTAMINANT_GRAFTER: &str = "Trample, toxic 1\nWhenever one or more creatures you control deal combat damage to one or more players, proliferate.\nCorrupted \u{2014} At the beginning of your end step, if an opponent has three or more poison counters, draw a card, then you may put a land card from your hand onto the battlefield.";

/// P0's Grafter and a 2/2 attack (`at_players`: P1 and P2; otherwise both
/// attack P2's planeswalker). Returns how many Grafter triggers the combat
/// damage step put on the stack.
fn grafter_triggers_after_damage(at_players: bool) -> usize {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let grafter = scenario
        .add_creature_from_oracle(P0, "Contaminant Grafter", 5, 5, CONTAMINANT_GRAFTER)
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let walker = scenario
        .add_planeswalker_from_oracle(P2, "Walker B", "Chandra", 9, "+1: You gain 1 life.")
        .id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    for id in [grafter, bear] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    runner.advance_to_combat();
    let attacks = if at_players {
        vec![
            (grafter, AttackTarget::Player(P1)),
            (bear, AttackTarget::Player(P2)),
        ]
    } else {
        vec![
            (grafter, AttackTarget::Planeswalker(walker)),
            (bear, AttackTarget::Planeswalker(walker)),
        ]
    };
    runner
        .declare_attackers(&attacks)
        .expect("the attack is accepted");
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            _ => break,
        }
    }
    // Grafter is the only triggered ability on the board, so each push is one
    // of its triggers.
    runner
        .combat_damage()
        .events()
        .iter()
        .filter(|event| matches!(event, GameEvent::StackPushed { .. }))
        .count()
}

/// CR 603.2c + CR 510.2: combat damage to two players in one damage step is
/// one occurrence of "one or more players": Grafter triggers once.
#[test]
fn contaminant_grafter_triggers_once_for_damage_to_two_players() {
    assert_eq!(grafter_triggers_after_damage(true), 1);
}

/// Control: combat damage only to a planeswalker does not trigger Grafter.
#[test]
fn contaminant_grafter_ignores_combat_damage_to_a_planeswalker() {
    assert_eq!(grafter_triggers_after_damage(false), 0);
}

const ROAR_OF_RESISTANCE: &str = "Creature tokens you control have haste.\nWhenever one or more creatures attack, you may pay {1}{R}. If you do, creatures attacking your opponents and/or planeswalkers they control get +2/+0 until end of turn.";

/// P0 controls Roar of Resistance and two Mountains. On P1's turn (an
/// opponent's attack) one 2/2 attacks P2's planeswalker, one attacks P0 and
/// one attacks a battle P2 protects. P0 pays {1}{R}. Returns the attackers'
/// power (walker-attacker, P0-attacker, battle-attacker).
fn roar_on_an_opponents_attack() -> (i32, i32, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::ChosenAttribute;
    use engine::types::card_type::CoreType;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Roar of Resistance", ROAR_OF_RESISTANCE);
    scenario.add_basic_land(P0, ManaColor::Red);
    scenario.add_basic_land(P0, ManaColor::Red);
    let walker = scenario
        .add_planeswalker_from_oracle(P2, "Walker B", "Chandra", 9, "+1: You gain 1 life.")
        .id();
    let siege = scenario.add_creature(P0, "Placeholder Siege", 0, 0).id();
    let at_walker = scenario.add_creature(P1, "Raider A", 2, 2).id();
    let at_p0 = scenario.add_creature(P1, "Raider B", 2, 2).id();
    let at_battle = scenario.add_creature(P1, "Raider C", 2, 2).id();
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    {
        // CR 310.9b: a Siege P0 controls, protected by P2.
        let obj = runner.state_mut().objects.get_mut(&siege).unwrap();
        obj.card_types.core_types = vec![CoreType::Battle];
        obj.card_types.subtypes = vec!["Siege".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.power = None;
        obj.toughness = None;
        obj.base_power = None;
        obj.base_toughness = None;
        obj.defense = Some(5);
        obj.base_defense = Some(5);
        obj.counters.insert(CounterType::Defense, 5);
        obj.chosen_attributes.push(ChosenAttribute::Player(P2));
    }
    for id in [at_walker, at_p0, at_battle] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    give_turn(&mut runner, P1);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (at_walker, AttackTarget::Planeswalker(walker)),
            (at_p0, AttackTarget::Player(P0)),
            (at_battle, AttackTarget::Battle(siege)),
        ])
        .expect("the attack is accepted");
    let mut paid = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0);
                paid = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("P0 pays {1}{R}");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("auto-pay");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority passes");
            }
            _ => break,
        }
    }
    assert!(paid, "Roar triggers on an opponent's attack");
    let power = |id: ObjectId| runner.state().objects[&id].power.unwrap_or(0);
    (power(at_walker), power(at_p0), power(at_battle))
}

/// CR 508.3d + CR 603.2 + CR 506.3: Roar watches every player's attack.
/// Paying gives +2/+0 to the creature attacking an opponent's planeswalker;
/// the one attacking P0 (not P0's opponent) and the one attacking a battle
/// (neither an opponent nor a planeswalker) stay 2/2.
#[test]
fn roar_of_resistance_pumps_attackers_of_your_opponents_planeswalkers() {
    assert_eq!(roar_on_an_opponents_attack(), (4, 2, 2));
}

const URZAS_RAGE: &str = "Kicker {8}{R} (You may pay an additional {8}{R} as you cast this spell.)\nThis spell can't be countered.\nUrza's Rage deals 3 damage to any target. If this spell was kicked, instead it deals 10 damage to that permanent or player and the damage can't be prevented.";

const LIGHTNING_SURGE: &str = "Lightning Surge deals 4 damage to any target.\nThreshold \u{2014} If there are seven or more cards in your graveyard, instead Lightning Surge deals 6 damage to that permanent or player and the damage can't be prevented.\nFlashback {5}{R}{R} (You may cast this card from your graveyard for its flashback cost. Then exile it.)";

/// P0 casts Urza's Rage at P1's 1/12, which has "Prevent all damage that would
/// be dealt to this creature." when `shielded`. Returns the damage marked on it.
fn urzas_rage_damage(kicked: bool, shielded: bool) -> u32 {
    burn_damage(Burn::UrzasRage { kicked }, shielded)
}

#[derive(Clone, Copy)]
enum Burn {
    UrzasRage { kicked: bool },
    LightningSurge { graveyard: usize },
}

fn burn_damage(burn: Burn, shielded: bool) -> u32 {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let kicked = matches!(burn, Burn::UrzasRage { kicked: true });
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let (name, text, keyword, generic, instant) = match burn {
        Burn::UrzasRage { .. } => ("Urza's Rage", URZAS_RAGE, "Kicker", 2, true),
        Burn::LightningSurge { .. } => ("Lightning Surge", LIGHTNING_SURGE, "Flashback", 2, false),
    };
    let mut rage = scenario.add_spell_to_hand_from_oracle(P0, name, instant, "");
    rage.from_oracle_text_with_keywords(&[keyword], text);
    rage.with_mana_cost(ManaCost::Cost {
        generic,
        shards: vec![ManaCostShard::Red],
    });
    let rage = rage.id();
    if let Burn::LightningSurge { graveyard } = burn {
        let names: Vec<String> = (0..graveyard).map(|i| format!("Old Card {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        scenario.with_graveyard(P0, &names);
    }
    let giant = if shielded {
        scenario
            .add_creature_from_oracle(
                P1,
                "Shielded Giant",
                1,
                12,
                "Prevent all damage that would be dealt to this creature.",
            )
            .id()
    } else {
        scenario.add_creature(P1, "Plain Giant", 1, 12).id()
    };
    let mut mana = vec![ManaType::Red, ManaType::Red];
    mana.extend(std::iter::repeat_n(ManaType::Colorless, 10));
    scenario.with_mana_pool(
        P0,
        mana.into_iter()
            .map(|color| ManaUnit::new(color, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&rage].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: rage,
            card_id,
            targets: vec![giant],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P0 casts the burn spell");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: if kicked { 0 } else { 1 },
                    })
                    .expect("P0 decides the kicker");
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(giant)],
                    })
                    .expect("P0 targets the giant");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority passes");
            }
            _ => break,
        }
    }
    assert_eq!(runner.state().objects[&rage].zone, Zone::Graveyard);
    runner.state().objects[&giant].damage_marked
}

/// CR 702.33d + CR 608.2c + CR 615.12: unkicked, Urza's Rage deals 3 damage,
/// which a prevention effect stops; kicked, it deals 10 to the same target
/// instead, and that damage can't be prevented.
#[test]
fn urzas_rage_kicked_deals_ten_unpreventable_damage_instead() {
    assert_eq!(urzas_rage_damage(false, false), 3);
    assert_eq!(urzas_rage_damage(false, true), 0);
    assert_eq!(urzas_rage_damage(true, false), 10);
    assert_eq!(urzas_rage_damage(true, true), 10);
}

/// CR 207.2c + CR 608.2c + CR 615.12: with six cards in P0's graveyard
/// Lightning Surge deals 4 damage, which prevention stops; with seven it deals 6
/// to the same target instead, and that damage can't be prevented.
#[test]
fn lightning_surge_with_threshold_deals_six_unpreventable_damage_instead() {
    let surge = |graveyard, shielded| burn_damage(Burn::LightningSurge { graveyard }, shielded);
    assert_eq!(surge(6, false), 4);
    assert_eq!(surge(6, true), 0);
    assert_eq!(surge(7, false), 6);
    assert_eq!(surge(7, true), 6);
}

// ------------------------------------------------------------ Nettling Nuisance

const NETTLING_NUISANCE: &str = "Flying\nWhenever one or more Faeries you control deal combat damage to a player, that player creates a 4/2 red Pirate creature token with \"This token can't block.\" The token is goaded for the rest of the game. (It attacks each combat if able and attacks a player other than you if able.)";

/// Players who goad `id` through a registered effect, with that effect's
/// duration.
fn goads_on(
    runner: &GameRunner,
    id: ObjectId,
) -> Vec<(PlayerId, engine::types::ability::Duration)> {
    use engine::types::ability::TargetFilter;
    use engine::types::statics::StaticMode;
    runner
        .state()
        .transient_continuous_effects
        .iter()
        .filter(|tce| {
            matches!(tce.affected, TargetFilter::SpecificObject { id: target } if target == id)
                && tce.modifications.iter().any(|m| {
                    matches!(
                        m,
                        ContinuousModification::AddStaticMode {
                            mode: StaticMode::Goaded
                        }
                    )
                })
        })
        .map(|tce| (tce.controller, tce.duration.clone()))
        .collect()
}

/// P0 attacks P1 with Nettling Nuisance (a Faerie) or, as the control, with a
/// plain 3/1. Returns the runner after the combat damage step's triggers have
/// resolved, and the Pirate P1 got, if any.
fn nettling_hits_p1(faerie: bool) -> (GameRunner, Option<ObjectId>) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    let nettling = scenario
        .add_creature_from_oracle(P0, "Nettling Nuisance", 3, 1, NETTLING_NUISANCE)
        .with_subtypes(vec!["Faerie", "Rogue"])
        .id();
    let attacker = if faerie {
        nettling
    } else {
        scenario.add_creature(P0, "Ogre", 3, 1).id()
    };
    for player in [P0, P1, P2] {
        scenario.with_library_top(player, &["Card A", "Card B"]);
    }
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&attacker)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("the attack is accepted");
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            _ => break,
        }
    }
    runner.combat_damage();
    runner.advance_until_stack_empty();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "{:?}",
        runner.state().waiting_for
    );
    let pirate = runner
        .state()
        .objects
        .values()
        .find(|o| o.zone == Zone::Battlefield && o.name == "Pirate")
        .map(|o| o.id);
    (runner, pirate)
}

/// CR 701.15a + CR 701.15b + CR 111.3: the damaged player creates the 4/2
/// Pirate, which can't block and is goaded by Nettling's controller for the
/// rest of the game (not only until that player's next turn).
#[test]
fn nettling_nuisance_pirate_is_goaded_by_you_for_the_rest_of_the_game() {
    use engine::types::ability::Duration;
    let (runner, pirate) = nettling_hits_p1(true);
    let pirate = pirate.expect("P1 creates the Pirate");
    let obj = &runner.state().objects[&pirate];
    assert_eq!(obj.controller, P1);
    assert_eq!(
        (obj.power, obj.toughness),
        (Some(4), Some(2)),
        "a 4/2 Pirate"
    );
    assert_eq!(goads_on(&runner, pirate), vec![(P0, Duration::Permanent)]);
}

/// CR 701.15b + CR 508.1d: on P1's turn the goaded Pirate must attack, and a
/// player other than its goader P0 while P2 is there to attack.
#[test]
fn nettling_nuisance_pirate_must_attack_someone_other_than_you() {
    use engine::game::combat::AttackTarget;
    let (mut runner, pirate) = nettling_hits_p1(true);
    let pirate = pirate.expect("P1 creates the Pirate");
    give_turn(&mut runner, P1);
    runner.state_mut().phase = Phase::PreCombatMain;
    runner
        .state_mut()
        .objects
        .get_mut(&pirate)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { player: P1, .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    let before = runner.state().clone();
    let none = runner.declare_attackers(&[]);
    assert!(none.is_err(), "the goaded Pirate must attack");
    *runner.state_mut() = before.clone();
    let at_goader = runner.declare_attackers(&[(pirate, AttackTarget::Player(P0))]);
    assert!(
        at_goader.is_err(),
        "it must attack a player other than its goader"
    );
    *runner.state_mut() = before;
    let r = runner.declare_attackers(&[(pirate, AttackTarget::Player(P2))]);
    assert!(r.is_ok(), "{r:?} {:?}", runner.state().waiting_for);
}

/// Control: combat damage from a non-Faerie does not trigger Nettling.
#[test]
fn nettling_nuisance_ignores_damage_from_a_non_faerie() {
    let (_, pirate) = nettling_hits_p1(false);
    assert_eq!(pirate, None);
}

// ---------------------------------------------------------- Sword of the Paruns

const SWORD_OF_THE_PARUNS: &str = "As long as equipped creature is tapped, tapped creatures you control get +2/+0.\nAs long as equipped creature is untapped, untapped creatures you control get +0/+2.\n{3}: You may tap or untap equipped creature.\nEquip {3}";

/// The Sword attached to a 2/2 with shroud; P1 has an untapped 2/2 too.
/// Activates "{3}: You may tap or untap equipped creature." choosing `branch`
/// (0 tap, 1 untap) and returns whether the equipped creature and P1's
/// creature are tapped afterwards, with the equipped creature's power and
/// toughness.
fn paruns_activation(start_tapped: bool, branch: usize) -> (bool, bool, (i32, i32)) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(P0, colorless(3));
    let sword = scenario
        .add_artifact_from_oracle(P0, "Sword of the Paruns", SWORD_OF_THE_PARUNS)
        .with_subtypes(vec!["Equipment"])
        .id();
    let shrouded = scenario
        .add_creature(P0, "Shrouded", 2, 2)
        .with_keyword(Keyword::Shroud)
        .id();
    let other = scenario.add_creature(P1, "Other", 2, 2).id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&sword).unwrap().attached_to = Some(AttachTarget::Object(shrouded));
        let host = state.objects.get_mut(&shrouded).unwrap();
        host.attachments.push(sword);
        host.tapped = start_tapped;
        state.layers_dirty.mark_full();
    }
    let index = runner.state().objects[&sword]
        .abilities
        .iter()
        .position(|a| {
            a.description.as_deref() == Some("{3}: You may tap or untap equipped creature.")
        })
        .expect("the tap-or-untap ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: sword,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability needs no target, so shroud doesn't stop it");
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::ChooseOneOfBranch { .. } => {
                runner
                    .act(GameAction::ChooseBranch { index: branch })
                    .expect("branch");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.pass_both_players();
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    evaluate_layers(runner.state_mut());
    let state = runner.state();
    let host = &state.objects[&shrouded];
    (
        host.tapped,
        state.objects[&other].tapped,
        (host.power.unwrap_or(0), host.toughness.unwrap_or(0)),
    )
}

/// CR 115.1 + CR 115.10a + CR 702.18a: "tap or untap equipped creature" names
/// no target, so the equipped creature's shroud doesn't stop the ability, and
/// its controller chooses tap or untap as it resolves; P1's creature is
/// untouched. CR 611.3a: the Sword's statics follow the new tap state —
/// tapped, +2/+0; untapped, +0/+2.
#[test]
fn sword_of_the_paruns_taps_or_untaps_a_shrouded_equipped_creature() {
    assert_eq!(paruns_activation(false, 0), (true, false, (4, 2)), "tap");
    assert_eq!(paruns_activation(true, 1), (false, false, (2, 4)), "untap");
}

// Free the Fae (Picklock Prankster's Adventure, instant {1}{U}): "Mill four
// cards. Then put an instant, sorcery, or Faerie card from among the milled
// cards into your hand."
const FREE_THE_FAE: &str = "Mill four cards. Then put an instant, sorcery, or Faerie card from among the milled cards into your hand.";

/// P0 casts Free the Fae over a library whose top four cards are staged from
/// `top_four` (`true` = an instant, `false` = a land; "Fae" names a Faerie
/// creature), above one card that stays. Returns the runner just after the
/// mill, with the spell still resolving if it stopped at a prompt, and the
/// staged ids (top first).
fn free_the_fae(top_four: &[&str]) -> (GameRunner, Vec<ObjectId>) {
    cast_mill_then_pick("Free the Fae", FREE_THE_FAE, top_four)
}

/// P0 casts the instant `name` (`oracle`) over a library staged top-first from
/// `top` ("Fae" a Faerie creature, "Instant", "Bear" a 2/2, anything else a
/// land) above one card that stays.
fn cast_mill_then_pick(name: &str, oracle: &str, top: &[&str]) -> (GameRunner, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Stays In Library");
    let mut ids: Vec<ObjectId> = top
        .iter()
        .rev()
        .map(|card| match *card {
            "Fae" => scenario
                .add_creature_to_library_top(P0, "Fae", 1, 1)
                .with_subtypes(vec!["Faerie"])
                .id(),
            "Instant" => scenario.add_spell_to_library_top(P0, "Instant", true).id(),
            "Bear" => scenario.add_creature_to_library_top(P0, "Bear", 2, 2).id(),
            _ => scenario.add_land_to_library_top(P0, card).id(),
        })
        .collect();
    ids.reverse();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, oracle)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    (runner, ids)
}

fn zones(runner: &GameRunner, ids: &[ObjectId]) -> Vec<Zone> {
    ids.iter()
        .map(|id| runner.state().objects[id].zone)
        .collect()
}

/// CR 400.2 + CR 608.2c: the milled cards are in a public graveyard, so "put an
/// instant, sorcery, or Faerie card from among the milled cards into your hand"
/// takes one whenever one is there: the choice among two can't be declined.
#[test]
fn free_the_fae_must_put_a_qualifying_milled_card_into_hand() {
    let (mut runner, ids) = free_the_fae(&["Land A", "Instant", "Fae", "Land B"]);
    let (instant, fae) = (ids[1], ids[2]);
    let WaitingFor::EffectZoneChoice {
        cards, min_count, ..
    } = runner.state().waiting_for.clone()
    else {
        panic!("expected the pick, got {:?}", runner.state().waiting_for);
    };
    let mut cards = cards;
    cards.sort();
    let mut want = vec![instant, fae];
    want.sort();
    assert_eq!(cards, want, "only the instant and the Faerie qualify");
    assert_eq!(min_count, 1, "the pick is mandatory");
    assert!(
        runner
            .act(GameAction::SelectCards { cards: vec![] })
            .is_err(),
        "choosing nothing is not allowed"
    );
    runner
        .act(GameAction::SelectCards { cards: vec![fae] })
        .expect("the Faerie is a legal pick");
    assert_eq!(
        zones(&runner, &ids),
        vec![
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Hand,
            Zone::Graveyard
        ]
    );
}

/// A lone qualifying card goes to hand.
#[test]
fn free_the_fae_puts_the_only_qualifying_card_into_hand() {
    let (mut runner, ids) = free_the_fae(&["Land A", "Land B", "Instant", "Land C"]);
    if let WaitingFor::EffectZoneChoice {
        cards, min_count, ..
    } = runner.state().waiting_for.clone()
    {
        assert_eq!((cards, min_count), (vec![ids[2]], 1));
        runner
            .act(GameAction::SelectCards {
                cards: vec![ids[2]],
            })
            .expect("the instant is a legal pick");
    }
    assert_eq!(
        zones(&runner, &ids),
        vec![
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Hand,
            Zone::Graveyard
        ]
    );
}

/// Control: with no instant, sorcery, or Faerie among them (a non-Faerie
/// creature and lands), all four stay in the graveyard.
#[test]
fn free_the_fae_puts_nothing_into_hand_without_a_qualifying_card() {
    let (runner, ids) = free_the_fae(&["Land A", "Bear", "Land B", "Land C"]);
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::EffectZoneChoice { .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(zones(&runner, &ids), vec![Zone::Graveyard; 4]);
}

const PATIENT_NATURALIST: &str = "When this creature enters, mill three cards. Put a land card from among the milled cards into your hand. If you can't, create a Treasure token. (To mill three cards, put the top three cards of your library into your graveyard.)";

/// P0 casts Patient Naturalist over a library whose top three cards are
/// `top_three` (a name starting with "Land" stages a land, anything else a
/// 2/2). Answers the land pick with the first offered card. Returns the zones
/// of the staged cards (top first) and P0's Treasure count.
fn patient_naturalist(top_three: &[&str]) -> (Vec<Zone>, usize) {
    let mut scenario = GameScenario::new_n_player(3, 20);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Stays In Library");
    let mut ids: Vec<ObjectId> = top_three
        .iter()
        .rev()
        .map(|name| {
            if name.starts_with("Land") {
                scenario.add_land_to_library_top(P0, name).id()
            } else {
                scenario.add_creature_to_library_top(P0, name, 2, 2).id()
            }
        })
        .collect();
    ids.reverse();
    let naturalist = scenario
        .add_creature_to_hand_from_oracle(P0, "Patient Naturalist", 2, 3, PATIENT_NATURALIST)
        .id();
    let mut runner = scenario.build();
    runner.cast(naturalist).resolve();
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice {
                cards, min_count, ..
            } => {
                assert_eq!(min_count, 1, "the land pick is mandatory");
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("a milled land is a legal pick");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.pass_both_players();
            }
            _ => break,
        }
    }
    let treasures = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let object = &runner.state().objects[*id];
            object.controller == P0
                && object
                    .card_types
                    .subtypes
                    .iter()
                    .any(|subtype| subtype == "Treasure")
        })
        .count();
    (zones(&runner, &ids), treasures)
}

/// CR 400.2 + CR 608.2c: a milled land must go to hand, so "If you can't,
/// create a Treasure token" makes nothing.
#[test]
fn patient_naturalist_takes_a_milled_land_and_makes_no_treasure() {
    assert_eq!(
        patient_naturalist(&["Bear", "Land A", "Wolf"]),
        (vec![Zone::Graveyard, Zone::Hand, Zone::Graveyard], 0)
    );
}

/// Control (CR 608.2c "if you can't"): with no land among them, a Treasure.
#[test]
fn patient_naturalist_makes_a_treasure_without_a_milled_land() {
    assert_eq!(
        patient_naturalist(&["Bear", "Wolf", "Elk"]),
        (vec![Zone::Graveyard; 3], 1)
    );
}

// Bind to Life (Vastlands Scavenger's Adventure): "Mill three cards. Then put
// a creature card from among them onto the battlefield."
const BIND_TO_LIFE: &str =
    "Mill three cards. Then put a creature card from among them onto the battlefield.";

/// CR 400.2 + CR 608.2c: the milled creature must enter; the lands stay in
/// the graveyard.
#[test]
fn bind_to_life_puts_the_milled_creature_onto_the_battlefield() {
    let (mut runner, ids) =
        cast_mill_then_pick("Bind to Life", BIND_TO_LIFE, &["Land A", "Bear", "Land B"]);
    if let WaitingFor::EffectZoneChoice {
        cards, min_count, ..
    } = runner.state().waiting_for.clone()
    {
        assert_eq!((cards, min_count), (vec![ids[1]], 1));
        runner
            .act(GameAction::SelectCards {
                cards: vec![ids[1]],
            })
            .expect("the Bear is a legal pick");
    }
    assert_eq!(
        zones(&runner, &ids),
        vec![Zone::Graveyard, Zone::Battlefield, Zone::Graveyard]
    );
}
