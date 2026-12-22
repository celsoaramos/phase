//! Cobertura, faixa A (jog7): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Hand-size gate on the target's controller and "the difference" count
// (CR 402.1 + CR 608.2c): Isildur's Fateful Strike
// ---------------------------------------------------------------------------

const ISILDUR: &str = "Destroy target creature. If its controller has more than four cards in hand, they exile cards from their hand equal to the difference.";

/// P0 casts Isildur's Fateful Strike at P1's creature; P1 holds `hand_size`
/// cards. Returns the runner, the creature, P1's hand, and how many cards P1
/// was asked to exile (`None` when no exile prompt appeared).
fn strike(hand_size: usize) -> (GameRunner, ObjectId, Vec<ObjectId>, Option<usize>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_vanilla(P1, 2, 2);
    let hand: Vec<ObjectId> = (0..hand_size)
        .map(|i| scenario.add_card_to_hand(P1, &format!("P1 card {i}")))
        .collect();
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Isildur's Fateful Strike", false, ISILDUR)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_object(creature).resolve();
    let mut asked = None;
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() || runner.act(GameAction::PassPriority).is_err()
                {
                    break;
                }
            }
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(player, P1, "the creature's controller picks the exiles");
                asked = Some(count);
                let chosen: Vec<ObjectId> = cards.into_iter().take(count).collect();
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .expect("the exile choice is accepted");
            }
            other => panic!("unexpected prompt while resolving Isildur: {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "the spell fully resolves");
    (runner, creature, hand, asked)
}

fn in_zone(runner: &GameRunner, ids: &[ObjectId], zone: Zone) -> usize {
    ids.iter()
        .filter(|id| runner.state().objects[id].zone == zone)
        .count()
}

#[test]
fn isildurs_fateful_strike_exiles_down_to_four_cards() {
    let (runner, creature, hand, asked) = strike(7);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, Some(3), "seven in hand: the difference over four");
    assert_eq!(in_zone(&runner, &hand, Zone::Exile), 3);
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}

#[test]
fn isildurs_fateful_strike_spares_a_hand_of_four() {
    let (runner, creature, hand, asked) = strike(4);
    assert_eq!(runner.state().objects[&creature].zone, Zone::Graveyard);
    assert_eq!(asked, None, "four cards is not more than four");
    assert_eq!(in_zone(&runner, &hand, Zone::Hand), 4);
}

// ---------------------------------------------------------------------------
// The card directly above in a graveyard (CR 404.1 + CR 404.2): Death Spark
// ---------------------------------------------------------------------------

const DEATH_SPARK: &str = "Death Spark deals 1 damage to any target.\nAt the beginning of your upkeep, if this card is in your graveyard with a creature card directly above it, you may pay {1}. If you do, return this card to your hand.";

/// P1 owns Death Spark in the graveyard with `above_is_creature` deciding
/// whether a creature card or an instant card was put on top of it; a
/// creature card lies beneath it either way. Runs P1's upkeep, accepting the
/// optional payment, and returns Death Spark's zone, whether the trigger
/// offered the payment, and whether P1's land was tapped to pay it.
fn death_spark_after_upkeep(above_is_creature: bool) -> (Zone, bool, bool) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let land = scenario.add_basic_land(P1, ManaColor::Black);
    scenario.add_creature_to_graveyard(P1, "Buried Bear", 2, 2);
    let spark = scenario
        .add_spell_to_graveyard(P1, "Death Spark", true)
        .from_oracle_text(DEATH_SPARK)
        .id();
    if above_is_creature {
        scenario.add_creature_to_graveyard(P1, "Fallen Ogre", 3, 3);
    } else {
        scenario.add_spell_to_graveyard(P1, "Spent Shock", true);
    }
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    let mut offered = false;
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.resolve_top();
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P1, "Death Spark's owner decides");
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the payment");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("the prompt has an answer");
                runner.act(action).expect("answer the prompt");
            }
        }
    }
    let state = runner.state();
    (
        state.objects[&spark].zone,
        offered,
        state.objects[&land].tapped,
    )
}

#[test]
fn death_spark_returns_under_a_creature_card() {
    assert_eq!(death_spark_after_upkeep(true), (Zone::Hand, true, true));
}

#[test]
fn death_spark_stays_under_a_noncreature_card() {
    assert_eq!(
        death_spark_after_upkeep(false),
        (Zone::Graveyard, false, false)
    );
}

// ---------------------------------------------------------------------------
// A random card from the damaged player's library (CR 603.2c + CR 120.3):
// Fear of Ridicule
// ---------------------------------------------------------------------------

const FEAR_OF_RIDICULE: &str = "Enchantment creatures you control have menace.\nWhenever one or more enchantment creatures you control deal combat damage to a player, exile a random creature card from that player's library. Create a token that's a copy of that card, except it's a 1/1 enchantment creature.";

struct RidiculeResult {
    /// Where P1's library creature ended up (`None` when P1 had none).
    p1_creature_zone: Option<Zone>,
    /// Where P0's own library creature ended up.
    p0_creature_zone: Zone,
    /// The tokens P0 controls afterwards: (name, power, toughness, is an
    /// enchantment creature).
    tokens: Vec<(String, Option<i32>, Option<i32>, bool)>,
}

/// P0 attacks P1 with Fear of Ridicule (an enchantment creature). P1's library
/// holds a creature card when `p1_has_creature`, and a land either way; P0's
/// own library holds a creature card too.
fn fear_of_ridicule(p1_has_creature: bool) -> RidiculeResult {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::CoreType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let fear = scenario
        .add_creature_from_oracle(P0, "Fear of Ridicule", 2, 3, FEAR_OF_RIDICULE)
        .id();
    scenario.add_land_to_library_top(P1, "P1 Land");
    let p1_creature = p1_has_creature.then(|| {
        scenario
            .add_creature_to_library_top(P1, "Library Ogre", 4, 4)
            .id()
    });
    scenario.add_land_to_library_top(P1, "P1 Top Land");
    let p0_creature = scenario
        .add_creature_to_library_top(P0, "Own Bear", 2, 2)
        .id();
    scenario.add_land_to_library_top(P0, "P0 Top Land");
    let mut runner = scenario.build();
    // Fear of Ridicule is an enchantment creature.
    let obj = runner.state_mut().objects.get_mut(&fear).unwrap();
    obj.card_types.core_types.push(CoreType::Enchantment);
    obj.base_card_types = obj.card_types.clone();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(fear, AttackTarget::Player(P1))])
        .unwrap();
    let outcome = runner.combat_damage();
    let state = outcome.state();
    let tokens = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|obj| obj.is_token && obj.controller == P0)
        .map(|obj| {
            let types = &obj.card_types.core_types;
            (
                obj.name.clone(),
                obj.power,
                obj.toughness,
                types.contains(&CoreType::Enchantment) && types.contains(&CoreType::Creature),
            )
        })
        .collect();
    RidiculeResult {
        p1_creature_zone: p1_creature.map(|id| state.objects[&id].zone),
        p0_creature_zone: state.objects[&p0_creature].zone,
        tokens,
    }
}

#[test]
fn fear_of_ridicule_copies_a_creature_from_the_damaged_players_library() {
    let result = fear_of_ridicule(true);
    assert_eq!(result.p1_creature_zone, Some(Zone::Exile));
    assert_eq!(
        result.tokens,
        vec![("Library Ogre".to_string(), Some(1), Some(1), true)]
    );
    // The attacker's own library is not searched.
    assert_eq!(result.p0_creature_zone, Zone::Library);
}

#[test]
fn fear_of_ridicule_finds_nothing_without_a_creature_card() {
    let result = fear_of_ridicule(false);
    assert_eq!(result.p1_creature_zone, None);
    assert!(result.tokens.is_empty(), "{:?}", result.tokens);
    assert_eq!(result.p0_creature_zone, Zone::Library);
}

const ZOMBIE_CANNIBAL: &str = "Whenever this creature deals combat damage to a player, you may exile target card from that player's graveyard.";

/// The same "that player's graveyard" binding on a targeted damage trigger:
/// only the damaged player's graveyard cards are legal targets. Returns the
/// legal targets offered, P0's own graveyard card, and the zones of (P1's
/// card, P0's card) afterwards.
fn zombie_cannibal() -> (Vec<ObjectId>, ObjectId, Zone, Zone) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let cannibal = scenario
        .add_creature_from_oracle(P0, "Zombie Cannibal", 2, 1, ZOMBIE_CANNIBAL)
        .id();
    let theirs = scenario
        .add_creature_to_graveyard(P1, "Their Corpse", 2, 2)
        .id();
    let mine = scenario
        .add_creature_to_graveyard(P0, "My Corpse", 2, 2)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(cannibal, AttackTarget::Player(P1))])
        .unwrap();
    let mut offered = Vec::new();
    for _ in 0..40 {
        let state = runner.state();
        if state.phase == Phase::EndCombat || state.phase == Phase::PostCombatMain {
            break;
        }
        match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => runner.act(GameAction::PassPriority).unwrap(),
            WaitingFor::OptionalEffectChoice { .. } => runner
                .act(GameAction::DecideOptionalEffect { accept: true })
                .unwrap(),
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                for action in engine::ai_support::legal_actions(runner.state()) {
                    if let GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(id)),
                    } = action
                    {
                        offered.push(id);
                    }
                }
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(theirs)),
                    })
                    .unwrap()
            }
            other => panic!("unexpected prompt {other:?}"),
        };
    }
    let state = runner.state();
    (
        offered,
        mine,
        state.objects[&theirs].zone,
        state.objects[&mine].zone,
    )
}

#[test]
fn damage_trigger_targets_only_the_damaged_players_graveyard() {
    let (offered, own_card, theirs, mine) = zombie_cannibal();
    // P1's card is the only legal target, so the trigger takes it without a
    // prompt; P0's graveyard card is never offered.
    assert!(!offered.contains(&own_card), "{offered:?}");
    assert_eq!(theirs, Zone::Exile);
    assert_eq!(mine, Zone::Graveyard);
}
