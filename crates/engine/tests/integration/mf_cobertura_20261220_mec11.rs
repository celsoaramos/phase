//! Cartas da fila de cobertura do motor (rodada mec11 de 20/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------- Matter Reshaper

const MATTER_RESHAPER: &str = "When this creature dies, reveal the top card of your library. You may put that card onto the battlefield if it's a permanent card with mana value 3 or less. Otherwise, put that card into your hand.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// What sits on top of P0's library when Matter Reshaper dies.
enum RevealedTop {
    Creature { mana_value: u32 },
    Instant,
}

/// P0 controls a 3/2 Matter Reshaper and a free Shock; `top` is P0's top
/// library card. Both players keep spare library cards.
fn reshaper_board(top: RevealedTop) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let revealed = match top {
        RevealedTop::Creature { mana_value } => sc
            .add_creature_to_library_top(P0, "Revealed Creature", 2, 2)
            .with_mana_cost(ManaCost::generic(mana_value))
            .id(),
        RevealedTop::Instant => sc
            .add_spell_to_library_top(P0, "Revealed Instant", true)
            .with_mana_cost(ManaCost::generic(1))
            .id(),
    };
    let reshaper = sc
        .add_creature(P0, "Matter Reshaper", 3, 2)
        .from_oracle_text(MATTER_RESHAPER)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    (sc.build(), reshaper, shock, revealed)
}

/// Shocks the Reshaper and resolves its dies trigger, answering the "you
/// may" with `accept`. Returns how many times the choice was offered.
fn kill_reshaper(
    runner: &mut GameRunner,
    reshaper: ObjectId,
    shock: ObjectId,
    accept: bool,
) -> usize {
    runner.cast(shock).target_object(reshaper).commit();
    let mut offered = 0;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0);
                offered += 1;
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("answer the may");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&reshaper].zone, Zone::Graveyard);
    offered
}

/// CR 608.2c + CR 110.4a: a revealed permanent card with mana value 3 may
/// be put onto the battlefield.
#[test]
fn matter_reshaper_puts_a_cheap_permanent_onto_the_battlefield() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 3 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 1);
    let card = &runner.state().objects[&revealed];
    assert_eq!(card.zone, Zone::Battlefield);
    assert_eq!(card.controller, P0);
}

/// Ruling: a card that isn't put onto the battlefield for any reason goes
/// to the hand, so declining the cheap permanent still draws it.
#[test]
fn matter_reshaper_declined_cheap_permanent_goes_to_hand() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 3 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, false), 1);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}

/// Control: a mana value 4 permanent fails the gate and goes to the hand
/// without being offered.
#[test]
fn matter_reshaper_sends_an_expensive_permanent_to_hand() {
    let (mut runner, reshaper, shock, revealed) =
        reshaper_board(RevealedTop::Creature { mana_value: 4 });
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 0);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}

/// Control: an instant is not a permanent card (CR 110.4a), so it goes to
/// the hand even at mana value 1.
#[test]
fn matter_reshaper_sends_a_nonpermanent_card_to_hand() {
    let (mut runner, reshaper, shock, revealed) = reshaper_board(RevealedTop::Instant);
    assert_eq!(kill_reshaper(&mut runner, reshaper, shock, true), 0);
    assert_eq!(runner.state().objects[&revealed].zone, Zone::Hand);
}

// ---------------------------------------------------------------- Blood Lust

const BLOOD_LUST: &str = "If target creature has toughness 5 or greater, it gets +4/-4 until end of turn. Otherwise, it gets +4/-X until end of turn, where X is its toughness minus 1.";

/// Casts Blood Lust on a P1 creature of the given P/T and returns its P/T
/// afterwards, or `None` if it died.
fn blood_lust_on(pt: (i32, i32)) -> Option<(i32, i32)> {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A"]);
    sc.with_library_top(P1, &["Filler B"]);
    let creature = sc.add_creature(P1, "Target Creature", pt.0, pt.1).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Blood Lust", true, BLOOD_LUST)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let out = runner.cast(spell).target_object(creature).resolve();
    (out.state().objects[&creature].zone == Zone::Battlefield)
        .then(|| out.power_toughness(creature))
}

/// CR 608.2c: toughness 6 meets the gate, so the creature gets +4/-4.
#[test]
fn blood_lust_gives_a_tough_creature_plus_four_minus_four() {
    assert_eq!(blood_lust_on((2, 6)), Some((6, 2)));
}

/// CR 608.2c + CR 208.1: toughness 4 misses the gate; X is the target's
/// toughness minus 1, so it survives at toughness 1.
#[test]
fn blood_lust_leaves_a_smaller_creature_at_toughness_one() {
    assert_eq!(blood_lust_on((3, 4)), Some((7, 1)));
}

/// Control: a 1/1 has X = 0 and keeps its toughness.
#[test]
fn blood_lust_on_a_one_toughness_creature_only_adds_power() {
    assert_eq!(blood_lust_on((1, 1)), Some((5, 1)));
}

// ---------------------------------------------------------------- Dragon's Disciple

const DRAGONS_DISCIPLE: &str = "As this creature enters, you may reveal a Dragon card from your hand. If you do or if you control a Dragon, this creature enters with a +1/+1 counter on it.\nDragons you control have ward {1}.";

/// Where P0's Dragon is when Dragon's Disciple is cast.
#[derive(Clone, Copy)]
enum DragonAt {
    Hand,
    Battlefield,
    Nowhere,
}

/// Casts a free Dragon's Disciple for P0, answering its "you may reveal" with
/// `reveal`, and returns the Disciple's +1/+1 counters once it has entered.
fn disciple_counters(dragon: DragonAt, reveal: bool) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A"]);
    sc.with_library_top(P1, &["Filler B"]);
    match dragon {
        DragonAt::Hand => {
            sc.add_creature_to_hand(P0, "Shivan Dragon", 5, 5)
                .with_subtypes(vec!["Dragon"]);
        }
        DragonAt::Battlefield => {
            sc.add_creature(P0, "Shivan Dragon", 5, 5)
                .with_subtypes(vec!["Dragon"]);
        }
        DragonAt::Nowhere => {
            sc.add_creature_to_hand(P0, "Grizzly Bears", 2, 2)
                .with_subtypes(vec!["Bear"]);
        }
    }
    let disciple = sc
        .add_creature_to_hand_from_oracle(P0, "Dragon's Disciple", 1, 3, DRAGONS_DISCIPLE)
        .with_subtypes(vec!["Human", "Monk"])
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner.cast(disciple).commit();
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0);
                runner
                    .act(GameAction::DecideOptionalEffect { accept: reveal })
                    .expect("answer the may");
            }
            WaitingFor::RevealChoice { player, cards, .. } => {
                assert_eq!(player, P0);
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("reveal the Dragon");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let obj = &runner.state().objects[&disciple];
    assert_eq!(obj.zone, Zone::Battlefield);
    obj.counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 614.1c + CR 608.2c: revealing a Dragon card from hand adds the counter.
#[test]
fn dragons_disciple_enters_with_a_counter_after_revealing_a_dragon() {
    assert_eq!(disciple_counters(DragonAt::Hand, true), 1);
}

/// CR 608.2c: the "or if you control a Dragon" branch adds the counter
/// without a reveal.
#[test]
fn dragons_disciple_enters_with_a_counter_while_you_control_a_dragon() {
    assert_eq!(disciple_counters(DragonAt::Battlefield, false), 1);
}

/// Control: no reveal and no Dragon on the battlefield, no counter.
#[test]
fn dragons_disciple_without_a_dragon_enters_without_a_counter() {
    assert_eq!(disciple_counters(DragonAt::Hand, false), 0);
    assert_eq!(disciple_counters(DragonAt::Nowhere, true), 0);
}

// ---------------------------------------------------------------- Hog-Monkey Rampage

const HOG_MONKEY_RAMPAGE: &str = "Choose target creature you control and target creature an opponent controls. Put a +1/+1 counter on the creature you control if it has power 4 or greater. Then those creatures fight each other. (Each deals damage equal to its power to the other.)";

/// Casts Hog-Monkey Rampage with P0's `mine` creature and P1's `theirs`
/// creature; returns (mine's +1/+1 counters, mine's damage, theirs' zone).
fn rampage(mine: (i32, i32), theirs: (i32, i32)) -> (u32, u32, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A"]);
    sc.with_library_top(P1, &["Filler B"]);
    let my_creature = sc.add_creature(P0, "My Creature", mine.0, mine.1).id();
    let their_creature = sc
        .add_creature(P1, "Their Creature", theirs.0, theirs.1)
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Hog-Monkey Rampage", true, HOG_MONKEY_RAMPAGE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let out = runner
        .cast(spell)
        .target_objects(&[my_creature, their_creature])
        .resolve();
    let mine = &out.state().objects[&my_creature];
    (
        mine.counters
            .get(&engine::types::counter::CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        mine.damage_marked,
        out.state().objects[&their_creature].zone,
    )
}

/// CR 608.2c + CR 701.14a: power 4 gets the counter first, so the 5/5 kills
/// the 5-toughness creature in the fight.
#[test]
fn hog_monkey_rampage_counters_a_power_four_creature_before_the_fight() {
    assert_eq!(rampage((4, 4), (3, 5)), (1, 3, Zone::Graveyard));
}

/// Control: power 3 gets no counter, so the 5-toughness creature survives.
#[test]
fn hog_monkey_rampage_skips_the_counter_below_power_four() {
    assert_eq!(rampage((3, 4), (3, 5)), (0, 3, Zone::Battlefield));
}

const CONVERT_TO_SLIME: &str = "Destroy up to one target artifact, up to one target creature, and up to one target enchantment.\nDelirium — Then if there are four or more card types among cards in your graveyard, create an X/X green Ooze creature token, where X is the total mana value of permanents destroyed this way.";

/// Casts Convert to Slime at the opponent's artifact (mana value 2), creature
/// (mana value 3) and enchantment (mana value 1), choosing only the targets
/// `pick` keeps. Returns the Ooze's power/toughness, if one was made.
fn convert_to_slime(delirium: bool, pick: [bool; 3]) -> Option<(i32, i32)> {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A"]);
    sc.with_library_top(P1, &["Filler B"]);
    sc.add_creature_to_graveyard(P0, "Old Creature", 1, 1);
    sc.add_land_to_graveyard(P0, "Old Land");
    sc.add_artifact_to_graveyard(P0, "Old Artifact");
    if delirium {
        sc.add_spell_to_graveyard(P0, "Old Instant", true);
    }
    let artifact = sc
        .add_artifact_from_oracle(P1, "Their Artifact", "")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let creature = sc
        .add_creature(P1, "Their Creature", 2, 2)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let enchantment = sc
        .add_enchantment_from_oracle(P1, "Their Enchantment", "")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Convert to Slime", false, CONVERT_TO_SLIME)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let targets: Vec<ObjectId> = [artifact, creature, enchantment]
        .into_iter()
        .zip(pick)
        .filter_map(|(id, keep)| keep.then_some(id))
        .collect();
    runner.cast(spell).target_objects(&targets).resolve();
    for id in [artifact, creature, enchantment] {
        assert_eq!(
            runner.state().objects[&id].zone == Zone::Graveyard,
            targets.contains(&id),
            "only the chosen permanents are destroyed"
        );
    }
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .find(|obj| obj.name == "Ooze")
        .map(|obj| (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)))
}

/// Delirium: the Ooze is as big as the total mana value destroyed (2 + 3 + 1).
#[test]
fn convert_to_slime_makes_an_ooze_sized_by_the_destroyed_mana_value() {
    assert_eq!(convert_to_slime(true, [true, true, true]), Some((6, 6)));
}

/// Only the creature is chosen: the Ooze counts just its mana value.
#[test]
fn convert_to_slime_counts_only_the_permanents_it_destroyed() {
    assert_eq!(convert_to_slime(true, [false, true, false]), Some((3, 3)));
}

/// Control: three card types in the graveyard — no Ooze.
#[test]
fn convert_to_slime_makes_no_ooze_without_delirium() {
    assert_eq!(convert_to_slime(false, [true, true, true]), None);
}
