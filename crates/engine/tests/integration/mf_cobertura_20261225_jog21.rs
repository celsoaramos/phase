//! Coverage block jog21 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{ManaChoice, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

// ---------------------------------------------------------------------------
// Tamiyo, Seasoned Scholar (back face of Tamiyo, Inquisitive Student),
// Legendary Planeswalker — Tamiyo, loyalty 2, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const TAMIYO_SEASONED_SCHOLAR: &str = "+2: Until your next turn, whenever a creature attacks \
you or a planeswalker you control, it gets -1/-0 until end of turn.\n\u{2212}3: Return target \
instant or sorcery card from your graveyard to your hand. If it's a green card, add one mana of \
any color.\n\u{2212}7: Draw cards equal to half the number of cards in your library, rounded up. \
You get an emblem with \"You have no maximum hand size.\"";

/// P0 activates Tamiyo's −3 on a graveyard instant of `color`. Returns the
/// card's zone afterwards and the mana in P0's pool.
fn tamiyo_minus_three(color: ManaColor) -> (Zone, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let tamiyo = sc
        .add_planeswalker_from_oracle(
            P0,
            "Tamiyo, Seasoned Scholar",
            "Tamiyo",
            5,
            TAMIYO_SEASONED_SCHOLAR,
        )
        .id();
    let card = sc
        .add_spell_to_graveyard(P0, "Graveyard Instant", true)
        .with_color(vec![color])
        .id();
    let mut runner = sc.build();
    let index = runner.state().objects[&tamiyo]
        .abilities
        .iter()
        .position(|a| {
            matches!(a.kind, AbilityKind::Activated)
                && a.description
                    .as_deref()
                    .is_some_and(|d| d.contains("Return target instant"))
        })
        .expect("Tamiyo has the -3 ability");
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: tamiyo,
            ability_index: index,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(card)],
                    },
                );
            }
            WaitingFor::ChooseManaColor { .. } => {
                act(
                    &mut runner,
                    GameAction::ChooseManaColor {
                        choice: ManaChoice::SingleColor(ManaType::Red),
                        count: 1,
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (
        runner.state().objects[&card].zone,
        runner.state().players[0].mana_pool.total(),
    )
}

#[test]
fn tamiyo_minus_three_returning_a_green_card_adds_one_mana() {
    // CR 105.2 + CR 608.2c: "it" is the returned card, and it is green.
    assert_eq!(tamiyo_minus_three(ManaColor::Green), (Zone::Hand, 1));
}

#[test]
fn tamiyo_minus_three_returning_a_blue_card_adds_nothing() {
    assert_eq!(tamiyo_minus_three(ManaColor::Blue), (Zone::Hand, 0));
}

// ---------------------------------------------------------------------------
// Become Brutes {1}{R} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BECOME_BRUTES: &str = "One or two target creatures each gain haste until end of turn. \
For each of those creatures, create a Monster Role token attached to it. (If you control another \
Role on it, put that one into the graveyard. Enchanted creature gets +1/+1 and has trample.)";

/// P0 casts Become Brutes on `targets` (indices into two 2/2 bears). Returns,
/// for each bear, (Roles attached to it, its power, has trample, has haste).
fn become_brutes(targets: &[usize]) -> Vec<(usize, i32, bool, bool)> {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Red);
    sc.add_basic_land(P0, ManaColor::Red);
    let bears = [
        sc.add_creature(P0, "Bear A", 2, 2).id(),
        sc.add_creature(P0, "Bear B", 2, 2).id(),
    ];
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Become Brutes", false, BECOME_BRUTES)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 1,
            shards: vec![engine::types::mana::ManaCostShard::Red],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: targets
                            .iter()
                            .map(|&i| TargetRef::Object(bears[i]))
                            .collect(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    bears
        .iter()
        .map(|&bear| {
            let roles = state
                .objects
                .values()
                .filter(|obj| {
                    obj.zone == Zone::Battlefield
                        && obj.attached_to
                            == Some(engine::game::game_object::AttachTarget::Object(bear))
                })
                .count();
            let obj = &state.objects[&bear];
            (
                roles,
                obj.power.unwrap_or_default(),
                obj.has_keyword(&Keyword::Trample),
                obj.has_keyword(&Keyword::Haste),
            )
        })
        .collect()
}

#[test]
fn become_brutes_attaches_a_monster_role_to_each_target() {
    // CR 608.2c + CR 303.4i: one Role per target, each attached to its target.
    assert_eq!(
        become_brutes(&[0, 1]),
        vec![(1, 3, true, true), (1, 3, true, true)]
    );
}

#[test]
fn become_brutes_with_one_target_leaves_the_other_creature_alone() {
    assert_eq!(
        become_brutes(&[0]),
        vec![(1, 3, true, true), (0, 2, false, false)]
    );
}

// ---------------------------------------------------------------------------
// Woodcaller Automaton {10} Artifact Creature — Construct 8/8, Prototype
// {2}{G}{G} — 3/3. The ETB line, verbatim Scryfall Oracle text. The test casts
// a 4/4 stand-in for {2}{G}{G}, so the animated land's 4/4 can only come from
// the Automaton's own power and toughness.
// ---------------------------------------------------------------------------

const WOODCALLER_ETB: &str = "When this creature enters, if you cast it, untap target land you \
control. It becomes a Treefolk creature with haste and base power and toughness equal to this \
creature's power and toughness. It's still a land.";

/// Returns, for the targeted Forest, (is a creature, is a land, power,
/// toughness, tapped, has haste) after Woodcaller Automaton enters — cast
/// when `cast` is true, else put straight onto the battlefield.
fn woodcaller(cast: bool) -> (bool, bool, Option<i32>, Option<i32>, bool, bool) {
    use engine::types::card_type::CoreType;
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let forests: Vec<_> = (0..4)
        .map(|_| sc.add_basic_land(P0, ManaColor::Green))
        .collect();
    let forest = forests[0];
    let automaton = if cast {
        sc.add_creature_to_hand_from_oracle(P0, "Woodcaller Automaton", 4, 4, WOODCALLER_ETB)
            .with_mana_cost(engine::types::mana::ManaCost::Cost {
                generic: 2,
                shards: vec![engine::types::mana::ManaCostShard::Green; 2],
            })
            .id()
    } else {
        sc.add_creature_from_oracle(P0, "Woodcaller Automaton", 4, 4, WOODCALLER_ETB)
            .id()
    };
    let mut runner = sc.build();
    if cast {
        let card_id = runner.state().objects[&automaton].card_id;
        act(
            &mut runner,
            GameAction::CastSpell {
                object_id: automaton,
                card_id,
                targets: vec![],
                payment_mode: Default::default(),
            },
        );
        for _ in 0..12 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                    act(
                        &mut runner,
                        GameAction::SelectTargets {
                            targets: vec![TargetRef::Object(forest)],
                        },
                    );
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    act(&mut runner, GameAction::PassPriority);
                }
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
        assert_eq!(runner.state().objects[&automaton].zone, Zone::Battlefield);
    }
    let obj = &runner.state().objects[&forest];
    (
        obj.card_types.core_types.contains(&CoreType::Creature),
        obj.card_types.core_types.contains(&CoreType::Land),
        obj.power,
        obj.toughness,
        obj.tapped,
        obj.has_keyword(&Keyword::Haste),
    )
}

#[test]
fn woodcaller_automaton_cast_animates_a_land_with_its_own_power_and_toughness() {
    // CR 208.4a + CR 613.4b: base P/T from the Automaton's power and toughness;
    // CR 205.1b: it's still a land.
    assert_eq!(
        woodcaller(true),
        (true, true, Some(4), Some(4), false, true)
    );
}

#[test]
fn woodcaller_automaton_not_cast_leaves_the_land_alone() {
    let (creature, land, _, _, tapped, haste) = woodcaller(false);
    assert_eq!((creature, land, tapped, haste), (false, true, false, false));
}

// ---------------------------------------------------------------------------
// Thrull Surgeon {1}{B} Creature — Thrull 1/1, verbatim Scryfall Oracle text:
// the looking player chooses.
// ---------------------------------------------------------------------------

const THRULL_SURGEON: &str = "{1}{B}, Sacrifice this creature: Look at target player's hand \
and choose a card from it. That player discards that card. Activate only as a sorcery.";

/// Drives a hand look by P0 at P1's hand ("Alpha", "Beta", "Gamma"), choosing
/// the cards named in `picks` whenever a card choice is asked. Returns who was
/// asked each card choice, P1's graveyard, and P1's top two library cards.
fn drive_hand_look(runner: &mut GameRunner, picks: &[&str]) -> (Vec<u8>, Vec<String>, Vec<String>) {
    let mut asked = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(engine::game::scenario::P1)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            other => {
                asked.push(other.acting_player().map_or(255, |p| p.0));
                let wanted: Vec<_> = runner
                    .state()
                    .objects
                    .values()
                    .filter(|o| picks.contains(&o.name.as_str()) && o.zone == Zone::Hand)
                    .map(|o| o.id)
                    .collect();
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|a| match a {
                        GameAction::SelectCards { cards } => {
                            !cards.is_empty() && cards.iter().all(|c| wanted.contains(c))
                        }
                        _ => false,
                    })
                    .unwrap_or_else(|| panic!("no pick of {picks:?} at {other:?}"));
                act(runner, action);
            }
        }
    }
    let state = runner.state();
    let mut graveyard: Vec<String> = state.players[1]
        .graveyard
        .iter()
        .map(|id| state.objects[id].name.clone())
        .collect();
    graveyard.sort();
    let mut top: Vec<String> = state.players[1]
        .library
        .iter()
        .take(2)
        .map(|id| state.objects[id].name.clone())
        .collect();
    top.sort();
    (asked, graveyard, top)
}

#[test]
fn thrull_surgeon_discards_the_card_its_controller_chose() {
    // CR 608.2d + CR 701.20e: P0 looks and chooses; P1 discards that card.
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Black);
    sc.add_basic_land(P0, ManaColor::Black);
    sc.with_cards_in_hand(engine::game::scenario::P1, &["Alpha", "Beta", "Gamma"]);
    let surgeon = sc
        .add_creature_from_oracle(P0, "Thrull Surgeon", 1, 1, THRULL_SURGEON)
        .id();
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: surgeon,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    let (asked, graveyard, _) = drive_hand_look(&mut runner, &["Gamma"]);
    assert_eq!(asked, vec![0], "only the Surgeon's controller chooses");
    assert_eq!(graveyard, vec!["Gamma".to_string()]);
    assert_eq!(runner.state().players[1].hand.len(), 2);
}

// ---------------------------------------------------------------------------
// Bag of Tricks {1}{G} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BAG_OF_TRICKS: &str = "{4}{G}, {T}: Roll a d8. Reveal cards from the top of your library \
until you reveal a creature card with mana value equal to the result. Put that card onto the \
battlefield and the rest on the bottom of your library in a random order.";

/// P0 activates Bag of Tricks over a library holding one creature of each mana
/// value 1..=8 (the higher ones nearer the top). Returns the die result and
/// the mana values of the creatures P0 controls afterwards.
fn bag_of_tricks(seed: u64) -> (u32, Vec<u32>) {
    let mut sc = GameScenario::new_n_player(2, seed);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let bag = sc
        .add_artifact_from_oracle(P0, "Bag of Tricks", BAG_OF_TRICKS)
        .id();
    for mv in 1..=8u32 {
        sc.add_creature_to_library_top(P0, &format!("Creature MV {mv}"), 1, 1)
            .with_mana_cost(engine::types::mana::ManaCost::Cost {
                generic: mv,
                shards: vec![],
            });
    }
    let mut runner = sc.build();
    let mut events = act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: bag,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let rolled: Vec<u32> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::DieRolled { result, .. } => result.map(u32::from),
            _ => None,
        })
        .collect();
    assert_eq!(rolled.len(), 1, "{events:?}");
    let state = runner.state();
    let mut creatures: Vec<u32> = state
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name.starts_with("Creature MV "))
        .map(|o| o.mana_cost.mana_value())
        .collect();
    creatures.sort();
    assert_eq!(
        state.players[0].library.len(),
        7,
        "the rest stay in the library"
    );
    (rolled[0], creatures)
}

#[test]
fn bag_of_tricks_puts_the_creature_with_the_rolled_mana_value_onto_the_battlefield() {
    // CR 706.2 + CR 701.20a: the reveal stops at the creature whose mana value
    // equals the result; try several seeds so more than one result is played.
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let (result, creatures) = bag_of_tricks(seed);
        assert_eq!(creatures, vec![result], "seed {seed}");
        seen.insert(result);
    }
    assert!(
        seen.len() > 1,
        "the seeds produced one result only: {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// March of Burgeoning Life {X}{G} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const MARCH_OF_BURGEONING_LIFE: &str = "As an additional cost to cast this spell, you may exile \
any number of green cards from your hand. This spell costs {2} less to cast for each card exiled \
this way.\nChoose target creature with mana value less than X. Search your library for a creature \
card with the same name as that creature, put it onto the battlefield tapped, then shuffle.";

/// P0 casts March of Burgeoning Life for `x`, trying to target P1's "Giant"
/// (mana value 3) and falling back to P1's "Bear" (mana value 1) when the
/// Giant is not a legal target. Returns the names of the tapped creatures P0
/// controls afterwards.
fn march_of_burgeoning_life(x: u32) -> Vec<String> {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let bear = sc
        .add_creature(engine::game::scenario::P1, "Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let giant = sc
        .add_creature(engine::game::scenario::P1, "Giant", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    sc.add_creature_to_library_top(P0, "Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Giant", 4, 4);
    let spell = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "March of Burgeoning Life",
            true,
            MARCH_OF_BURGEONING_LIFE,
        )
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::X, ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => {
                act(&mut runner, GameAction::ChooseX { value: x });
            }
            // No green card is exiled for the cost reduction.
            WaitingFor::OptionalCostChoice { .. } => {
                act(&mut runner, GameAction::DecideOptionalCost { index: 1 });
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let giant_taken = runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(giant)],
                    })
                    .is_ok();
                if !giant_taken
                    || matches!(
                        runner.state().waiting_for,
                        WaitingFor::TargetSelection { .. }
                            | WaitingFor::TriggerTargetSelection { .. }
                    )
                {
                    act(
                        &mut runner,
                        GameAction::SelectTargets {
                            targets: vec![TargetRef::Object(bear)],
                        },
                    );
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|a| match a {
                        GameAction::SelectCards { cards } => cards.len() == 1,
                        _ => false,
                    })
                    .unwrap_or_else(|| panic!("unexpected prompt: {other:?}"));
                act(&mut runner, action);
            }
        }
    }
    let mut names: Vec<String> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.tapped)
        .filter(|o| o.name == "Bear" || o.name == "Giant")
        .map(|o| o.name.clone())
        .collect();
    names.sort();
    names
}

#[test]
fn march_of_burgeoning_life_targets_only_below_x_and_fetches_the_namesake() {
    // CR 202.3 + CR 107.3: mana value less than X = 2 refuses the Giant (3),
    // so the Bear (1) is the target and its namesake enters tapped.
    assert_eq!(march_of_burgeoning_life(2), vec!["Bear".to_string()]);
    // Control: with X = 4 the Giant (3) is legal and its namesake is fetched.
    assert_eq!(march_of_burgeoning_life(4), vec!["Giant".to_string()]);
}

// ---------------------------------------------------------------------------
// Cogwork Spy {3} Artifact Creature — Bird Construct 2/1 and Lore Seeker {2}
// Artifact Creature — Construct 2/2, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const COGWORK_SPY: &str = "Reveal this card as you draft it. You may look at the next card \
drafted from this booster pack.\nFlying";

const LORE_SEEKER: &str = "Reveal this card as you draft it. After you draft this card, you may \
add a booster pack to the draft. (Your next pick is from that booster pack. Pass it to the next \
player and it's drafted this draft round.)";

/// CR 905.2: the draft-only reveal lines carry nothing into the game, so the
/// Spy is a 2/1 flier and the Seeker a vanilla 2/2. Returns, for the attacker
/// named, whether P1's 3/3 ground creature may block it, its ability count, and
/// P1's life after it attacks unblocked.
fn draft_only_attacker(spy: bool) -> (bool, usize, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(engine::game::scenario::P1, &["Theirs A", "Theirs B"]);
    let attacker = if spy {
        let mut b = sc.add_creature(P0, "Cogwork Spy", 2, 1);
        b.from_oracle_text_with_keywords(&["Flying"], COGWORK_SPY);
        b.id()
    } else {
        sc.add_creature_from_oracle(P0, "Lore Seeker", 2, 2, LORE_SEEKER)
            .id()
    };
    let wall = sc
        .add_creature(engine::game::scenario::P1, "Ground", 3, 3)
        .id();
    let mut runner = sc.build();
    let obj = &runner.state().objects[&attacker];
    let abilities =
        obj.abilities.len() + obj.trigger_definitions.len() + obj.static_definitions.len();
    let can_block = engine::game::combat::can_block_pair(runner.state(), wall, attacker);
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(
            attacker,
            engine::game::combat::AttackTarget::Player(engine::game::scenario::P1),
        )])
        .expect("declare attackers");
    for _ in 0..30 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                act(
                    &mut runner,
                    GameAction::DeclareBlockers {
                        assignments: Vec::new(),
                    },
                );
            }
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (can_block, abilities, runner.state().players[1].life)
}

#[test]
fn cogwork_spy_is_a_two_one_flier_in_the_game() {
    // CR 905.2 + CR 702.9b: no game ability from the draft line; flying keeps
    // the ground creature from blocking.
    assert_eq!(draft_only_attacker(true), (false, 0, 18));
}

#[test]
fn lore_seeker_is_a_vanilla_two_two_in_the_game() {
    // Control: without flying the ground creature may block it.
    assert_eq!(draft_only_attacker(false), (true, 0, 18));
}

// ---------------------------------------------------------------------------
// Venarian Glimmer {X}{U} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const VENARIAN_GLIMMER: &str = "Target player reveals their hand. You choose a nonland card with \
mana value X or less from it. That player discards that card.";

/// P0 casts Venarian Glimmer for `x` at P1, whose hand holds "Small" (mana
/// value 2), "Big" (mana value 4) and a land. P0 picks "Big" when it is
/// offered, else "Small". Returns the names offered and P1's graveyard.
fn venarian_glimmer(x: u32) -> (Vec<String>, Vec<String>) {
    use engine::types::mana::{ManaCost, ManaCostShard};
    let p1 = engine::game::scenario::P1;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    sc.add_spell_to_hand(p1, "Small", false)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Blue],
        });
    sc.add_spell_to_hand(p1, "Big", false)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Blue],
        });
    sc.add_land_to_hand(p1, "Island Card");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Venarian Glimmer", true, VENARIAN_GLIMMER)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::X, ManaCostShard::Blue],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let name = |runner: &GameRunner, id: &engine::types::identifiers::ObjectId| {
        runner.state().objects[id].name.clone()
    };
    let mut offered = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => {
                act(&mut runner, GameAction::ChooseX { value: x });
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(p1)],
                    },
                );
            }
            WaitingFor::RevealChoice {
                player,
                cards,
                filter,
                ..
            } => {
                assert_eq!(player, P0, "the caster chooses");
                let legal: Vec<_> = cards
                    .iter()
                    .copied()
                    .filter(|id| {
                        engine::ai_support::legal_actions(runner.state())
                            .contains(&GameAction::SelectCards { cards: vec![*id] })
                    })
                    .collect();
                let _ = filter;
                offered = legal.iter().map(|id| name(&runner, id)).collect();
                offered.sort();
                let pick = legal
                    .iter()
                    .copied()
                    .find(|id| name(&runner, id) == "Big")
                    .or_else(|| legal.first().copied())
                    .expect("a legal card");
                act(&mut runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let mut graveyard: Vec<String> = runner.state().players[1]
        .graveyard
        .iter()
        .map(|id| name(&runner, id))
        .collect();
    graveyard.sort();
    (offered, graveyard)
}

#[test]
fn venarian_glimmer_offers_only_nonland_cards_up_to_x() {
    // CR 202.3 + CR 107.3: X = 2 admits "Small" (2) only; the land and "Big"
    // (4) are not choosable.
    assert_eq!(
        venarian_glimmer(2),
        (vec!["Small".to_string()], vec!["Small".to_string()])
    );
}

#[test]
fn venarian_glimmer_with_a_larger_x_can_take_the_bigger_card() {
    // Control: X = 4 also admits "Big", which is taken.
    assert_eq!(
        venarian_glimmer(4),
        (
            vec!["Big".to_string(), "Small".to_string()],
            vec!["Big".to_string()]
        )
    );
}

// ---------------------------------------------------------------------------
// Rocket Launcher {4} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ROCKET_LAUNCHER: &str = "{2}: This artifact deals 1 damage to any target. Destroy this \
artifact at the beginning of the next end step. Activate only if you've controlled this artifact \
continuously since the beginning of your most recent turn.";

/// P0 tries to activate Rocket Launcher at P1. `fresh` makes it a permanent
/// that came under P0's control this turn. Returns whether the activation was
/// accepted, P1's life after it resolves, and the launcher's zone after the
/// end step.
fn rocket_launcher(fresh: bool) -> (bool, i32, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(engine::game::scenario::P1, &["Theirs A", "Theirs B"]);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let launcher = {
        let mut b = sc.add_artifact_from_oracle(P0, "Rocket Launcher", ROCKET_LAUNCHER);
        if fresh {
            b.with_summoning_sickness();
        }
        b.id()
    };
    let mut runner = sc.build();
    let accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: launcher,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .is_ok();
    if accepted {
        for _ in 0..12 {
            match runner.state().waiting_for.clone() {
                WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                    act(
                        &mut runner,
                        GameAction::SelectTargets {
                            targets: vec![TargetRef::Player(engine::game::scenario::P1)],
                        },
                    );
                }
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    act(&mut runner, GameAction::PassPriority);
                }
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
    }
    let life = runner.state().players[1].life;
    runner.advance_to_phase(Phase::Cleanup);
    (accepted, life, runner.state().objects[&launcher].zone)
}

#[test]
fn rocket_launcher_held_since_the_turn_began_shoots_and_is_destroyed_at_end_step() {
    // CR 302.6 + CR 602.5b: continuously controlled, so it may activate; the
    // delayed trigger destroys it at the next end step.
    assert_eq!(rocket_launcher(false), (true, 19, Zone::Graveyard));
}

#[test]
fn rocket_launcher_gained_this_turn_cannot_activate() {
    // Control: a permanent that came under P0's control this turn is refused.
    assert_eq!(rocket_launcher(true), (false, 20, Zone::Battlefield));
}

// ---------------------------------------------------------------------------
// Double-faced cards: Overgrown Pest {2}{G} 2/2 and Invasion of Pyrulea
// {G}{U} Battle — Siege, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const OVERGROWN_PEST: &str = "When this creature enters, look at the top five cards of your \
library. You may reveal a land or double-faced card from among them and put that card into your \
hand. Put the rest on the bottom of your library in a random order.";

const INVASION_OF_PYRULEA: &str = "When this Siege enters, scry 3, then reveal the top card of \
your library. If it's a land or double-faced card, draw a card.";

/// Gives a library card a stored other face of `layout`: Transform makes it a
/// double-faced card (CR 712.1); Adventure keeps it a single-faced card with an
/// alternative half (CR 715.2), the control.
fn give_other_face(
    runner: &mut GameRunner,
    id: engine::types::identifiers::ObjectId,
    layout: engine::types::card::LayoutKind,
) {
    use engine::types::card_type::{CardType, CoreType};
    let face = engine::game::game_object::BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Other Face".to_string(),
        power: None,
        toughness: None,
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types: vec![CoreType::Sorcery],
            subtypes: vec![],
        },
        mana_cost: engine::types::mana::ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: Some(layout),
        parse_warnings: vec![],
    };
    runner.state_mut().objects.get_mut(&id).unwrap().back_face = Some(face);
}

/// Casts Overgrown Pest over a library whose top five are a transforming
/// double-faced creature, an Adventure creature, a plain creature, a land and
/// another plain creature. Returns the names the dig lets P0 take.
fn overgrown_pest_selectable() -> Vec<String> {
    use engine::types::card::LayoutKind;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let pest = sc
        .add_creature_to_hand_from_oracle(P0, "Overgrown Pest", 2, 2, OVERGROWN_PEST)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 2,
            shards: vec![engine::types::mana::ManaCostShard::Green],
        })
        .id();
    sc.add_creature_to_library_top(P0, "Filler Bear", 2, 2);
    sc.add_land_to_library_top(P0, "Forest Card");
    sc.add_creature_to_library_top(P0, "Plain Bear", 2, 2);
    let adventurer = sc.add_creature_to_library_top(P0, "Adventurer", 2, 2).id();
    let dfc = sc.add_creature_to_library_top(P0, "Two-Faced", 2, 2).id();
    let mut runner = sc.build();
    give_other_face(&mut runner, dfc, LayoutKind::Transform);
    give_other_face(&mut runner, adventurer, LayoutKind::Adventure);
    let card_id = runner.state().objects[&pest].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: pest,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                let mut names: Vec<String> = selectable_cards
                    .iter()
                    .map(|id| runner.state().objects[id].name.clone())
                    .collect();
                names.sort();
                return names;
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the dig never asked for a choice");
}

#[test]
fn overgrown_pest_offers_lands_and_double_faced_cards_only() {
    // CR 712.1: the transforming card is double-faced; the Adventure card
    // (CR 715.2) and the plain creatures are not.
    assert_eq!(
        overgrown_pest_selectable(),
        vec!["Forest Card".to_string(), "Two-Faced".to_string()]
    );
}

/// Invasion of Pyrulea's enter trigger over a library whose top card is a
/// creature with a stored other face of `layout` (or none). Scry keeps every
/// card on top. Returns P0's hand size after the trigger resolves.
fn invasion_of_pyrulea_hand(layout: Option<engine::types::card::LayoutKind>) -> usize {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_to_library_top(P0, "Bottom Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Second Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Third Bear", 2, 2);
    let top = sc.add_creature_to_library_top(P0, "Top Card", 2, 2).id();
    let siege = sc
        .add_enchantment_to_hand_from_oracle(P0, "Invasion of Pyrulea", INVASION_OF_PYRULEA)
        .id();
    let mut runner = sc.build();
    if let Some(layout) = layout {
        give_other_face(&mut runner, top, layout);
    }
    // Cast the Siege so its enter trigger fires.
    let card_id = runner.state().objects[&siege].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: siege,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ScryChoice { cards, .. } => {
                act(&mut runner, GameAction::SelectCards { cards });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().players[0].hand.len()
}

#[test]
fn invasion_of_pyrulea_draws_off_a_double_faced_top_card() {
    // CR 712.1: a transforming double-faced card on top draws a card.
    assert_eq!(
        invasion_of_pyrulea_hand(Some(engine::types::card::LayoutKind::Transform)),
        1
    );
}

#[test]
fn invasion_of_pyrulea_does_not_draw_off_a_single_faced_creature() {
    // Controls: a plain creature, and an Adventure card (one face, CR 715.2).
    assert_eq!(invasion_of_pyrulea_hand(None), 0);
    assert_eq!(
        invasion_of_pyrulea_hand(Some(engine::types::card::LayoutKind::Adventure)),
        0
    );
}

// ---------------------------------------------------------------------------
// Lluwen, Imperfect Naturalist {B/G}{B/G} 1/3, verbatim Scryfall Oracle text
// of its enter ability.
// ---------------------------------------------------------------------------

const LLUWEN_ETB: &str = "When Lluwen enters, mill four cards, then you may put a creature or \
land card from among the milled cards on top of your library.";

/// Casts Lluwen over a library whose top four are a sorcery, a creature, a
/// land and another sorcery, then answers the choice with `pick` (a card name,
/// or none to decline). Returns the names the choice offered and P0's top
/// library card afterwards.
fn lluwen(pick: Option<&str>) -> (Vec<String>, Option<String>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_to_library_top(P0, "Deep Bear", 2, 2);
    sc.add_spell_to_library_top(P0, "Sorcery Two", false);
    sc.add_land_to_library_top(P0, "Milled Land");
    sc.add_creature_to_library_top(P0, "Milled Creature", 3, 3);
    sc.add_spell_to_library_top(P0, "Sorcery One", false);
    let lluwen = sc
        .add_creature_to_hand_from_oracle(P0, "Lluwen", 1, 3, LLUWEN_ETB)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&lluwen].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: lluwen,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut offered = Vec::new();
    for _ in 0..16 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => {
                let choices: Vec<engine::types::identifiers::ObjectId> =
                    engine::ai_support::legal_actions(runner.state())
                        .into_iter()
                        .filter_map(|action| match action {
                            GameAction::SelectCards { cards } if cards.len() == 1 => Some(cards[0]),
                            _ => None,
                        })
                        .collect();
                assert!(!choices.is_empty(), "unexpected prompt: {other:?}");
                offered = choices
                    .iter()
                    .map(|id| runner.state().objects[id].name.clone())
                    .collect();
                offered.sort();
                let cards = match pick {
                    Some(name) => choices
                        .into_iter()
                        .filter(|id| runner.state().objects[id].name == name)
                        .collect(),
                    None => vec![],
                };
                act(&mut runner, GameAction::SelectCards { cards });
            }
        }
    }
    let top = runner.state().players[0]
        .library
        .front()
        .map(|id| runner.state().objects[id].name.clone());
    (offered, top)
}

#[test]
fn lluwen_may_put_a_milled_creature_or_land_back_on_top() {
    // CR 701.17a + CR 608.2d: only the milled creature and land are offered.
    let (offered, top) = lluwen(Some("Milled Land"));
    assert_eq!(
        offered,
        vec!["Milled Creature".to_string(), "Milled Land".to_string()]
    );
    assert_eq!(top.as_deref(), Some("Milled Land"));
}

#[test]
fn lluwen_may_decline_and_leave_the_library_as_milled() {
    // Control: declining leaves the fifth card on top.
    let (_, top) = lluwen(None);
    assert_eq!(top.as_deref(), Some("Deep Bear"));
}

// ---------------------------------------------------------------------------
// You Meet in a Tavern, Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const YOU_MEET_IN_A_TAVERN: &str = "Choose one \u{2014}\n\u{2022} Form a Party \u{2014} Look at \
the top five cards of your library. You may reveal any number of creature cards from among them \
and put them into your hand. Put the rest on the bottom of your library in a random order.\n\
\u{2022} Start a Brawl \u{2014} Creatures you control get +2/+2 until end of turn.";

/// P0 casts You Meet in a Tavern choosing Form a Party over a library whose top
/// five are three creatures, a land and an instant (a sixth creature below).
/// `keep` picks which offered creatures to take. Returns the offered names,
/// P0's hand names, and the names of the top card and of the bottom five.
fn tavern_form_a_party(
    keep: impl Fn(&[String]) -> Vec<String>,
) -> (Vec<String>, Vec<String>, String, Vec<String>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_to_library_top(P0, "Deep Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Bear Five", 2, 2);
    sc.add_spell_to_library_top(P0, "Quick Bolt", true);
    sc.add_creature_to_library_top(P0, "Bear Three", 2, 2);
    sc.add_land_to_library_top(P0, "Forest Card");
    sc.add_creature_to_library_top(P0, "Bear One", 2, 2);
    let tavern = sc
        .add_spell_to_hand_from_oracle(P0, "You Meet in a Tavern", false, YOU_MEET_IN_A_TAVERN)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&tavern].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: tavern,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let name = |runner: &GameRunner, id: &engine::types::identifiers::ObjectId| {
        runner.state().objects[id].name.clone()
    };
    let mut offered = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ModeChoice { .. } => {
                act(&mut runner, GameAction::SelectModes { indices: vec![0] });
            }
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                offered = selectable_cards
                    .iter()
                    .map(|id| name(&runner, id))
                    .collect();
                offered.sort();
                let wanted = keep(&offered);
                let cards = selectable_cards
                    .iter()
                    .filter(|id| wanted.contains(&name(&runner, id)))
                    .copied()
                    .collect();
                act(&mut runner, GameAction::SelectCards { cards });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let player = &runner.state().players[0];
    let mut hand: Vec<String> = player.hand.iter().map(|id| name(&runner, id)).collect();
    hand.sort();
    let top = name(&runner, player.library.front().expect("a library"));
    let mut bottom: Vec<String> = player
        .library
        .iter()
        .skip(1)
        .map(|id| name(&runner, id))
        .collect();
    bottom.sort();
    (offered, hand, top, bottom)
}

#[test]
fn you_meet_in_a_tavern_reveals_any_number_of_creatures_into_hand() {
    // CR 109.5: "You may reveal …" is the caster's choice, not the card's; only
    // the creature cards among the five are offered, and any number are taken.
    let (offered, hand, top, bottom) = tavern_form_a_party(|offered| offered.to_vec());
    assert_eq!(offered, ["Bear Five", "Bear One", "Bear Three"]);
    assert_eq!(hand, ["Bear Five", "Bear One", "Bear Three"]);
    assert_eq!(top, "Deep Bear");
    assert_eq!(bottom, ["Forest Card", "Quick Bolt"]);
}

#[test]
fn you_meet_in_a_tavern_may_take_no_creature() {
    // CR 608.2d: taking none leaves all five on the bottom, the sixth on top.
    let (_, hand, top, bottom) = tavern_form_a_party(|_| Vec::new());
    assert!(hand.is_empty(), "{hand:?}");
    assert_eq!(top, "Deep Bear");
    assert_eq!(
        bottom,
        [
            "Bear Five",
            "Bear One",
            "Bear Three",
            "Forest Card",
            "Quick Bolt"
        ]
    );
}

// ---------------------------------------------------------------------------
// Coralhelm Chronicler, Creature — Merfolk Wizard 2/2, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const CORALHELM_CHRONICLER: &str = "Whenever you cast a kicked spell, draw a card, then discard \
a card.\nWhen this creature enters, look at the top five cards of your library. You may reveal a \
card with a kicker ability from among them and put it into your hand. Put the rest on the bottom \
of your library in a random order.";

/// Coralhelm Chronicler's enter trigger over a top five holding one creature
/// with kicker (when `kicker_present`), plain creatures and a land. Returns the
/// names the dig offers.
fn coralhelm_offered(kicker_present: bool) -> Vec<String> {
    use engine::types::keywords::Keyword;
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_to_library_top(P0, "Deep Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Plain Bear", 2, 2);
    sc.add_land_to_library_top(P0, "Forest Card");
    let mut kicker_card = sc.add_creature_to_library_top(P0, "Kicker Bear", 2, 2);
    if kicker_present {
        kicker_card.with_keyword(Keyword::Kicker(ManaCost::generic(1)));
    }
    sc.add_creature_to_library_top(P0, "Flying Bear", 2, 2)
        .with_keyword(Keyword::Flying);
    sc.add_creature_to_library_top(P0, "Top Bear", 2, 2);
    let chronicler = sc
        .add_creature_to_hand_from_oracle(P0, "Coralhelm Chronicler", 2, 2, CORALHELM_CHRONICLER)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&chronicler].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: chronicler,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                let mut names: Vec<String> = selectable_cards
                    .iter()
                    .map(|id| runner.state().objects[id].name.clone())
                    .collect();
                names.sort();
                return names;
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    Vec::new()
}

#[test]
fn coralhelm_chronicler_offers_only_a_card_with_kicker() {
    // CR 702.33a: only the card with a kicker ability may be revealed.
    assert_eq!(coralhelm_offered(true), ["Kicker Bear"]);
}

#[test]
fn coralhelm_chronicler_offers_nothing_without_a_kicker_card() {
    // Control: flying and plain creatures are not cards with a kicker ability.
    assert!(coralhelm_offered(false).is_empty());
}

// ---------------------------------------------------------------------------
// Case File Auditor, Creature — Human Detective 1/4, verbatim Scryfall Oracle
// text.
// ---------------------------------------------------------------------------

const CASE_FILE_AUDITOR: &str = "When this creature enters and whenever you solve a Case, look \
at the top six cards of your library. You may reveal an enchantment card from among them and put \
it into your hand. Put the rest on the bottom of your library in a random order.\nYou may spend \
mana as though it were mana of any color to cast Case spells.";

/// Case File Auditor on P0's battlefield beside a Case of P0's whose "To solve"
/// condition ("You have no cards in hand") holds when `hand_empty`. P0 goes to
/// the end step. Returns the names the Auditor's dig offers (None: no dig).
fn case_file_auditor_dig(hand_empty: bool) -> Option<Vec<String>> {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PostCombatMain);
    for i in 0..5 {
        sc.add_creature_to_library_top(P0, &format!("Bear {i}"), 2, 2);
    }
    sc.add_creature_to_library_top(P0, "Enchanted Find", 1, 1)
        .as_enchantment();
    sc.add_creature_from_oracle(P0, "Case File Auditor", 1, 4, CASE_FILE_AUDITOR);
    sc.add_creature(P0, "Test Case", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Case"])
        .from_oracle_text(
            "To solve \u{2014} You have no cards in hand.\nSolved \u{2014} {T}: Add {R}.",
        );
    if !hand_empty {
        sc.add_card_to_hand(P0, "Filler Card");
    }
    let mut runner = sc.build();
    runner.advance_to_end_step();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                let mut names: Vec<String> = selectable_cards
                    .iter()
                    .map(|id| runner.state().objects[id].name.clone())
                    .collect();
                names.sort();
                return Some(names);
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    None
}

#[test]
fn case_file_auditor_digs_when_you_solve_a_case() {
    // CR 719.3a + CR 719.3b: the Case solves at P0's end step, and "whenever you
    // solve a Case" offers the enchantment among the top six.
    assert_eq!(
        case_file_auditor_dig(true),
        Some(vec!["Enchanted Find".to_string()])
    );
}

#[test]
fn case_file_auditor_does_not_dig_when_no_case_is_solved() {
    // Control: the Case's condition fails, it stays unsolved, nothing triggers.
    assert_eq!(case_file_auditor_dig(false), None);
}

// ---------------------------------------------------------------------------
// Will of the council votes with per-opponent branches: Bite of the Black Rose
// and Tyrant's Choice, Sorceries, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BITE_OF_THE_BLACK_ROSE: &str = "Will of the council \u{2014} Starting with you, each \
player votes for sickness or psychosis. If sickness gets more votes, creatures your opponents \
control get -2/-2 until end of turn. If psychosis gets more votes or the vote is tied, each \
opponent discards two cards.";

const TYRANTS_CHOICE: &str = "Will of the council \u{2014} Starting with you, each player votes \
for death or torture. If death gets more votes, each opponent sacrifices a creature of their \
choice. If torture gets more votes or the vote is tied, each opponent loses 4 life.";

/// Cast `spell`, answer every vote in turn order with `ballots`, then settle
/// any remaining prompt with the first legal action until the stack is empty.
fn cast_and_settle_vote(
    runner: &mut GameRunner,
    spell: engine::types::identifiers::ObjectId,
    ballots: &[&str],
) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut ballots = ballots.iter();
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => {
                let choice = ballots.next().expect("a ballot for every voter");
                act(
                    runner,
                    GameAction::ChooseOption {
                        choice: choice.to_string(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer");
                act(runner, action);
            }
        }
    }
    assert!(ballots.next().is_none(), "every ballot was cast");
}

#[test]
fn bite_of_the_black_rose_sickness_shrinks_only_opponents_creatures() {
    // CR 701.38a: sickness wins 2-1; creatures the opponents control get -2/-2.
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    let mine = sc.add_creature(P0, "My Ox", 3, 3).id();
    let p1_bear = sc.add_creature(PlayerId(1), "Bear One", 2, 2).id();
    let p2_ox = sc.add_creature(PlayerId(2), "Ox Two", 3, 3).id();
    let mut runner = sc.build();
    cast_and_settle_vote(&mut runner, spell, &["sickness", "sickness", "psychosis"]);
    let state = runner.state();
    assert_eq!(state.objects[&p1_bear].zone, Zone::Graveyard);
    assert_eq!(state.objects[&p2_ox].power, Some(1));
    assert_eq!(state.objects[&mine].power, Some(3));
}

#[test]
fn bite_of_the_black_rose_tied_vote_makes_each_opponent_discard_two() {
    // CR 701.38a: a tie resolves psychosis; only the opponent discards.
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    let mine = sc.add_creature(P0, "My Ox", 3, 3).id();
    for name in ["Card A", "Card B", "Card C"] {
        sc.add_card_to_hand(PlayerId(1), name);
    }
    sc.add_card_to_hand(P0, "My Card");
    let mut runner = sc.build();
    cast_and_settle_vote(&mut runner, spell, &["sickness", "psychosis"]);
    let state = runner.state();
    assert_eq!(state.players[1].hand.len(), 1);
    assert_eq!(state.players[0].hand.len(), 1);
    assert_eq!(state.objects[&mine].power, Some(3));
}

#[test]
fn tyrants_choice_tied_vote_makes_each_opponent_lose_four() {
    // CR 701.38a: a tie resolves torture; the opponent loses 4, nobody
    // sacrifices.
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Tyrant's Choice", false, TYRANTS_CHOICE)
        .id();
    let bear = sc.add_creature(PlayerId(1), "Bear One", 2, 2).id();
    let mut runner = sc.build();
    cast_and_settle_vote(&mut runner, spell, &["torture", "death"]);
    let state = runner.state();
    assert_eq!(state.players[1].life, 16);
    assert_eq!(state.players[0].life, 20);
    assert_eq!(state.objects[&bear].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Quarry Colossus, Creature — Giant 5/6, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const QUARRY_COLOSSUS: &str = "When this creature enters, put target creature into its owner's \
library just beneath the top X cards of that library, where X is the number of Plains you \
control.";

/// P0 (controlling `plains` Plains) casts Quarry Colossus targeting P1's bear
/// over a five-card library. Returns the bear's index in P1's library.
fn quarry_colossus_depth(plains: usize) -> usize {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..plains {
        sc.add_basic_land(P0, ManaColor::White);
    }
    sc.add_basic_land(P0, ManaColor::Green);
    for i in 0..5 {
        sc.add_creature_to_library_top(PlayerId(1), &format!("Library Card {i}"), 1, 1);
    }
    let bear = sc.add_creature(PlayerId(1), "Target Bear", 2, 2).id();
    let colossus = sc
        .add_creature_to_hand_from_oracle(P0, "Quarry Colossus", 5, 6, QUARRY_COLOSSUS)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&colossus].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: colossus,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(bear)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().players[1]
        .library
        .iter()
        .position(|id| *id == bear)
        .expect("the bear is in its owner's library")
}

#[test]
fn quarry_colossus_tucks_beneath_as_many_cards_as_your_plains() {
    // CR 401.7 + CR 608.2h: two Plains leave exactly two cards above it.
    assert_eq!(quarry_colossus_depth(2), 2);
}

#[test]
fn quarry_colossus_with_no_plains_puts_it_on_top() {
    // Control: X is 0 (the Forest is not a Plains), so it goes on top.
    assert_eq!(quarry_colossus_depth(0), 0);
}

// ---------------------------------------------------------------------------
// Coward // Killer — the Killer half, Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const KILLER: &str = "Killer deals 3 damage to target creature and each other creature that \
shares a creature type with it.";

#[test]
fn killer_hits_the_target_and_each_creature_sharing_a_creature_type() {
    // CR 205.3m + CR 608.2c: the Goblin Warrior target, the other Goblin and
    // the Warrior (any controller) are dealt 3; the Elf shares no type.
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let killer = sc
        .add_spell_to_hand_from_oracle(P0, "Killer", false, KILLER)
        .id();
    let target = sc
        .add_creature(PlayerId(1), "Goblin Warrior", 4, 4)
        .with_subtypes(vec!["Goblin", "Warrior"])
        .id();
    let goblin = sc
        .add_creature(P0, "My Goblin", 4, 4)
        .with_subtypes(vec!["Goblin"])
        .id();
    let warrior = sc
        .add_creature(PlayerId(1), "Their Warrior", 4, 4)
        .with_subtypes(vec!["Human", "Warrior"])
        .id();
    let elf = sc
        .add_creature(PlayerId(1), "Their Elf", 4, 4)
        .with_subtypes(vec!["Elf"])
        .id();
    let mut runner = sc.build();
    // CR 205.3m: the creature-type vocabulary a card database would supply.
    runner.state_mut().all_creature_types = ["Goblin", "Warrior", "Human", "Elf"]
        .map(String::from)
        .to_vec();
    let card_id = runner.state().objects[&killer].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: killer,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(target)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let damage = |id| runner.state().objects[&id].damage_marked;
    assert_eq!(damage(target), 3);
    assert_eq!(damage(goblin), 3);
    assert_eq!(damage(warrior), 3);
    assert_eq!(damage(elf), 0, "shares no creature type");
}

// ---------------------------------------------------------------------------
// Psychic Transfer, Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const PSYCHIC_TRANSFER: &str = "If the difference between your life total and target player's \
life total is 5 or less, exchange life totals with that player.";

/// P0 (20 life) casts Psychic Transfer at P1 (`their_life`). Returns both
/// life totals after it resolves.
fn psychic_transfer_lives(their_life: i32) -> (i32, i32) {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_life(PlayerId(1), their_life);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Psychic Transfer", false, PSYCHIC_TRANSFER)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(PlayerId(1))],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (
        runner.state().players[0].life,
        runner.state().players[1].life,
    )
}

#[test]
fn psychic_transfer_exchanges_when_the_difference_is_five_or_less() {
    // CR 701.12a + CR 608.2c: |20 - 15| = 5, so the totals are exchanged.
    assert_eq!(psychic_transfer_lives(15), (15, 20));
}

#[test]
fn psychic_transfer_does_nothing_when_the_difference_is_larger() {
    // Control: |20 - 14| = 6, so nothing happens.
    assert_eq!(psychic_transfer_lives(14), (20, 14));
}

// ---------------------------------------------------------------------------
// Amzu, Swarm's Hunger, Legendary Creature — Insect 3/3, verbatim Scryfall
// Oracle text (its flying/menace keyword line is supplied by the card data).
// ---------------------------------------------------------------------------

const AMZU: &str = "Other Insects you control have menace.\nWhenever one or more cards leave \
your graveyard, you may create a 1/1 black and green Insect creature token, then put a number \
of +1/+1 counters on it equal to the greatest mana value among those cards. Do this only once \
each turn.";

/// P0 controls Amzu with a mana value 3 and a mana value 5 card in the
/// graveyard, then casts `exiler`. Returns the +1/+1 counters on each Insect
/// token P0 controls afterwards.
fn amzu_insect_counters(exiler: &str) -> Vec<u32> {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Amzu, Swarm's Hunger", 3, 3, AMZU)
        .with_subtypes(vec!["Insect"]);
    sc.add_creature_to_graveyard(P0, "Three Drop", 2, 2)
        .with_mana_cost(engine::types::mana::ManaCost::generic(3));
    sc.add_creature_to_graveyard(P0, "Five Drop", 4, 4)
        .with_mana_cost(ManaCost::generic(5));
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Grave Sweep", false, exiler)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|obj| obj.is_token && obj.controller == P0)
        .map(|obj| {
            obj.counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        })
        .collect()
}

#[test]
fn amzu_insect_gets_counters_equal_to_the_greatest_mana_value_that_left() {
    // CR 603.2c + CR 608.2c: both cards leave together; the greatest mana
    // value among them (5) is the number of counters on the new Insect.
    assert_eq!(
        amzu_insect_counters("Exile all cards from your graveyard."),
        vec![5]
    );
}

#[test]
fn amzu_does_nothing_when_no_card_leaves_the_graveyard() {
    // Control: no card leaves the graveyard, so no Insect is created.
    assert_eq!(amzu_insect_counters("You gain 1 life."), Vec::<u32>::new());
}

// ---------------------------------------------------------------------------
// Dawn Evangel, Creature — Human Cleric 2/2, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const DAWN_EVANGEL: &str = "Whenever a creature dies, if an Aura you controlled was attached \
to it, return target creature card with mana value 2 or less from your graveyard to your hand.";

/// P0 controls Dawn Evangel and a bear, enchanted by an Aura that `aura`
/// controls (unenchanted when `None`); a two-drop creature card waits in P0's
/// graveyard. P0 casts a spell destroying the bear. Returns whether the
/// two-drop came back to hand.
fn dawn_evangel_returns(aura: Option<engine::types::player::PlayerId>) -> bool {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Dawn Evangel", 2, 2, DAWN_EVANGEL);
    let bear = sc.add_creature(P0, "Enchanted Bear", 2, 2).id();
    let aura_id = sc
        .add_enchantment_from_oracle(aura.unwrap_or(P0), "Plain Aura", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let two_drop = sc
        .add_creature_to_graveyard(P0, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let kill = sc
        .add_spell_to_hand_from_oracle(P0, "Kill Bear", false, "Destroy target creature.")
        .id();
    let mut runner = sc.build();
    if aura.is_some() {
        engine::game::effects::attach::attach_to(runner.state_mut(), aura_id, bear);
    }
    let card_id = runner.state().objects[&kill].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: kill,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(bear)],
                    },
                );
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(two_drop)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&bear].zone, Zone::Graveyard);
    runner.state().objects[&two_drop].zone == Zone::Hand
}

#[test]
fn dawn_evangel_returns_a_card_when_your_aura_was_on_the_dying_creature() {
    // CR 603.4 + CR 603.10a: the dying bear carried P0's Aura.
    assert!(dawn_evangel_returns(Some(P0)));
}

#[test]
fn dawn_evangel_does_not_trigger_for_an_unenchanted_creature() {
    // Control: no Aura was attached, so the ability does not trigger.
    assert!(!dawn_evangel_returns(None));
}

#[test]
fn dawn_evangel_does_not_trigger_for_an_opponents_aura() {
    // Control: the Aura on the dying creature was not one P0 controlled.
    assert!(!dawn_evangel_returns(Some(P1)));
}

// ---------------------------------------------------------------------------
// Flesh (Flesh // Blood): "Exile target creature card from a graveyard. Put X
// +1/+1 counters on target creature, where X is the power of the card you
// exiled." CR 608.2h: X is the exiled card's power as it last existed.
// ---------------------------------------------------------------------------

const FLESH: &str = "Exile target creature card from a graveyard. Put X +1/+1 counters on \
target creature, where X is the power of the card you exiled.";

/// P0 casts Flesh exiling a `power`/`power` creature card from P1's graveyard
/// onto a 2/2 of P0's. Returns the exiled card's zone and the 2/2's counters.
fn flesh(power: i32) -> (Zone, u32) {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaUnit;

    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let corpse = sc
        .add_creature_to_graveyard(P1, "Corpse", power, power)
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Flesh", false, FLESH)
        .id();
    sc.with_mana_pool(
        P0,
        (0..5)
            .map(|_| ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    runner.cast(spell).target_objects(&[corpse, bear]).resolve();
    let state = runner.state();
    let counters = state.objects[&bear]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (state.objects[&corpse].zone, counters)
}

#[test]
fn flesh_puts_counters_equal_to_the_exiled_cards_power() {
    assert_eq!(flesh(4), (Zone::Exile, 4));
}

#[test]
fn flesh_with_a_one_power_card_puts_one_counter() {
    assert_eq!(flesh(1), (Zone::Exile, 1));
}

// ---------------------------------------------------------------------------
// Extirpate: "Choose target card in a graveyard other than a basic land card.
// Search its owner's graveyard, hand, and library for all cards with the same
// name as that card and exile them. Then that player shuffles."
// CR 205.4a: "basic" is a supertype, so a nonbasic land card stays a legal
// target and only basic land cards are excluded.
// ---------------------------------------------------------------------------

const EXTIRPATE: &str = "Choose target card in a graveyard other than a basic land card. Search \
its owner's graveyard, hand, and library for all cards with the same name as that card and exile \
them. Then that player shuffles.";

/// P0 casts Extirpate at a land card named `name` in P1's graveyard (basic or
/// not), with a second copy in P1's hand. Returns `None` when the target is
/// refused, else the zones of the target and the copy.
fn extirpate_land(name: &str, basic: bool) -> Option<(Zone, Zone)> {
    use engine::types::card_type::Supertype;
    use engine::types::mana::ManaUnit;

    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let target = sc.add_land_to_graveyard(P1, name).id();
    let copy = sc.add_land_to_hand(P1, name).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Extirpate", true, EXTIRPATE)
        .id();
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![])],
    );
    let mut runner = sc.build();
    for id in [target, copy] {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        if basic {
            obj.card_types.supertypes.push(Supertype::Basic);
            obj.base_card_types = obj.card_types.clone();
        }
    }
    runner
        .cast(spell)
        .target_objects(&[target])
        .try_resolve()
        .ok()?;
    let state = runner.state();
    Some((state.objects[&target].zone, state.objects[&copy].zone))
}

#[test]
fn extirpate_exiles_every_copy_of_a_nonbasic_land_card() {
    assert_eq!(
        extirpate_land("Strip Mine", false),
        Some((Zone::Exile, Zone::Exile))
    );
}

#[test]
fn extirpate_cannot_target_a_basic_land_card() {
    assert_eq!(extirpate_land("Swamp", true), None);
}

// ---------------------------------------------------------------------------
// Dwarven Shrine, verbatim Scryfall Oracle text. CR 107.3: X is twice the
// number of cards in all graveyards with the triggering spell's name.
// ---------------------------------------------------------------------------

const DWARVEN_SHRINE: &str = "Whenever a player casts a spell, this enchantment deals X damage \
to that player, where X is twice the number of cards in all graveyards with the same name as \
that spell.";

/// P1 controls Dwarven Shrine. P0 casts a free spell named `name`; "Echo"
/// cards wait in both graveyards (one each), plus an unrelated card. Returns
/// P0's life after the trigger and the spell resolve.
fn dwarven_shrine_life(name: &str) -> i32 {
    use engine::types::mana::ManaCost;

    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P1, "Dwarven Shrine", DWARVEN_SHRINE);
    let spell = sc
        .add_spell_to_hand(P0, name, false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    sc.add_spell_to_graveyard(P0, "Echo", false);
    sc.add_spell_to_graveyard(P1, "Echo", false);
    sc.add_spell_to_graveyard(P1, "Unrelated", false);
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().players[0].life
}

#[test]
fn dwarven_shrine_deals_twice_the_same_named_cards_in_all_graveyards() {
    // Two "Echo" cards across both graveyards: 2 × 2 = 4 damage.
    assert_eq!(dwarven_shrine_life("Echo"), 16);
}

#[test]
fn dwarven_shrine_deals_nothing_for_a_spell_with_no_namesake() {
    assert_eq!(dwarven_shrine_life("Lonely"), 20);
}

// ---------------------------------------------------------------------------
// Song of Inspiration, verbatim Scryfall Oracle text (die-roll table).
// ---------------------------------------------------------------------------

const SONG_OF_INSPIRATION: &str = "Choose up to two target permanent cards in your graveyard. \
Roll a d20 and add the total mana value of those cards.\n1—14 | Return those cards to your hand.\n\
15+ | Return those cards to your hand. You gain life equal to their total mana value.";

/// P0 casts Song of Inspiration targeting graveyard permanent cards with the
/// given mana values (a third, untargeted one stays behind). Returns the
/// targets' zones, the untargeted card's zone, P0's life and the d20 rolls.
fn song_of_inspiration(mvs: &[u32], seed: u64) -> (Vec<Zone>, Zone, i32, Vec<u32>) {
    use engine::types::mana::{ManaCost, ManaUnit};

    let mut sc = GameScenario::new_n_player(2, seed);
    sc.at_phase(Phase::PreCombatMain);
    let targets: Vec<ObjectId> = mvs
        .iter()
        .enumerate()
        .map(|(i, &mv)| {
            sc.add_artifact_to_graveyard(P0, &format!("Relic {i}"))
                .with_mana_cost(ManaCost::generic(mv))
                .id()
        })
        .collect();
    let bystander = sc
        .add_artifact_to_graveyard(P0, "Bystander")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Song of Inspiration", true, SONG_OF_INSPIRATION)
        .id();
    sc.with_mana_pool(
        P0,
        (0..5)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    let mut events = act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                events.extend(act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: targets.iter().map(|&id| TargetRef::Object(id)).collect(),
                    },
                ));
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let rolled = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::DieRolled { result, .. } => result.map(u32::from),
            _ => None,
        })
        .collect();
    let state = runner.state();
    (
        targets.iter().map(|id| state.objects[id].zone).collect(),
        state.objects[&bystander].zone,
        state.players[0].life,
        rolled,
    )
}

#[test]
fn song_of_inspiration_at_fifteen_or_more_returns_both_and_gains_their_total() {
    // Mana values 7 + 8 put any d20 at 16 or more: both return, gain 15.
    let (targets, bystander, life, rolled) = song_of_inspiration(&[7, 8], 3);
    assert_eq!(targets, vec![Zone::Hand, Zone::Hand]);
    assert_eq!(bystander, Zone::Graveyard);
    assert_eq!(life, 35, "rolled {rolled:?}");
}

#[test]
fn song_of_inspiration_below_fifteen_returns_without_life() {
    // A lone zero-value card: this seed rolls 7, so only "Return those cards".
    let (targets, bystander, life, rolled) = song_of_inspiration(&[0], 1);
    assert_eq!(rolled, vec![7]);
    assert_eq!(targets, vec![Zone::Hand]);
    assert_eq!(bystander, Zone::Graveyard);
    assert_eq!(life, 20);
}

// ---------------------------------------------------------------------------
// Blazing Effigy, Creature — Elemental 3/3, verbatim Scryfall Oracle text.
// CR 120.1 + CR 201.2a: X adds the damage this Effigy was dealt this turn by
// other sources named Blazing Effigy.
// ---------------------------------------------------------------------------

const BLAZING_EFFIGY: &str = "When this creature dies, it deals X damage to target creature, \
where X is 3 plus the amount of damage dealt to this creature this turn by other sources named \
Blazing Effigy.";

/// P0 controls two Blazing Effigies; P1 controls a 20/20. P0 casts `killer`
/// at the first Effigy: "Destroy target creature." kills Effigy B, whose
/// death trigger hits Effigy A for 3; "Shock" deals 3 to Effigy A directly.
/// Effigy A's own death trigger then targets the 20/20. Returns its damage.
fn blazing_effigy_chain(killer: &str, killer_text: &str) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let effigy_a = sc
        .add_creature_from_oracle(P0, "Blazing Effigy", 3, 3, BLAZING_EFFIGY)
        .id();
    let effigy_b = sc
        .add_creature_from_oracle(P0, "Blazing Effigy", 3, 3, BLAZING_EFFIGY)
        .id();
    let big = sc.add_creature(P1, "Big", 20, 20).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, killer, true, killer_text)
        .id();
    let first_target = if killer == "Shock" {
        effigy_a
    } else {
        effigy_b
    };
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(first_target)],
                    },
                );
            }
            WaitingFor::TriggerTargetSelection { .. } => {
                // Effigy B's trigger hits Effigy A; Effigy A's hits the 20/20.
                let a_alive = runner.state().objects[&effigy_a].zone == Zone::Battlefield;
                let pick = if a_alive { effigy_a } else { big };
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&effigy_a].zone, Zone::Graveyard);
    runner.state().objects[&big].damage_marked
}

#[test]
fn blazing_effigy_adds_damage_from_another_effigy() {
    assert_eq!(blazing_effigy_chain("Kill", "Destroy target creature."), 6);
}

#[test]
fn blazing_effigy_ignores_damage_from_a_differently_named_source() {
    assert_eq!(
        blazing_effigy_chain("Shock", "Shock deals 3 damage to target creature."),
        3
    );
}

// ---------------------------------------------------------------------------
// Fateful Handoff, Sorcery {3}{U}, verbatim Scryfall Oracle text.
// CR 110.2 + CR 608.2c: "An opponent gains control of that permanent" hands
// the target to the opponent chosen as the spell resolves.
// ---------------------------------------------------------------------------

const FATEFUL_HANDOFF: &str = "Draw cards equal to the mana value of target artifact or \
creature you control. An opponent gains control of that permanent.";

/// Three players. P0 casts Fateful Handoff on its mana value 3 creature and
/// picks `recipient` when asked for an opponent. Returns (new controller,
/// cards P0 drew).
fn fateful_handoff(recipient: PlayerId) -> (PlayerId, usize) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let ogre = sc
        .add_creature(P0, "Ogre", 3, 3)
        .with_mana_cost(engine::types::mana::ManaCost::generic(3))
        .id();
    for name in ["A", "B", "C", "D", "E"] {
        sc.add_card_to_library_top(P0, name);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Fateful Handoff", false, FATEFUL_HANDOFF)
        .id();
    let mut runner = sc.build();
    let hand_before = runner.state().players[0].hand.len();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut asked = false;
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(ogre)],
                    },
                );
            }
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                assert_eq!(player, P0, "the caster chooses the opponent");
                let choice = recipient.0.to_string();
                assert!(options.contains(&choice), "{options:?}");
                asked = true;
                runner
                    .act(GameAction::ChooseOption { choice })
                    .expect("choose the opponent");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(asked, "an opponent was chosen");
    // The spell left the hand; the draws came in.
    let drawn = runner.state().players[0].hand.len() + 1 - hand_before;
    (runner.state().objects[&ogre].controller, drawn)
}

#[test]
fn fateful_handoff_gives_the_permanent_to_the_chosen_opponent() {
    assert_eq!(fateful_handoff(PlayerId(2)), (PlayerId(2), 3));
}

#[test]
fn fateful_handoff_follows_the_choice_not_seat_order() {
    assert_eq!(fateful_handoff(P1), (P1, 3));
}

// ---------------------------------------------------------------------------
// Sacellum Godspeaker, Creature — Elf Druid 2/2, and Rosheen, Roaring Prophet,
// verbatim Scryfall Oracle text. CR 701.20a + CR 107.1c: the reveal's card
// noun carries a qualifier before the hand phrase.
// ---------------------------------------------------------------------------

const SACELLUM_GODSPEAKER: &str = "{T}: Reveal any number of creature cards with power 5 or \
greater from your hand. Add {G} for each card revealed this way.";
const ROSHEEN: &str = "When Rosheen enters, mill six cards. You may put a card with {X} in its \
mana cost from among them into your hand.\n{T}: Reveal any number of cards with {X} in their \
mana cost in your hand. Add {C}{C} for each card revealed this way. Spend this mana only on \
costs that contain {X}.";

/// Activates `source`'s mana ability; at the any-number reveal checks the
/// eligible cards against `eligible`, then reveals `reveal`. Returns the
/// mana of `color` in P0's pool afterwards.
fn reveal_for_mana(
    mut runner: GameRunner,
    source: ObjectId,
    ability_index: usize,
    eligible: &[ObjectId],
    reveal: &[ObjectId],
    color: ManaType,
) -> usize {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("the mana ability is legal");
    match runner.state().waiting_for.clone() {
        WaitingFor::RevealChoice { cards, .. } => {
            let mut offered = cards.clone();
            offered.sort();
            let mut expected = eligible.to_vec();
            expected.sort();
            assert_eq!(offered, expected, "only qualifying cards are offered");
        }
        other => panic!("expected the reveal choice, got {other:?}"),
    }
    runner
        .act(GameAction::SelectCards {
            cards: reveal.to_vec(),
        })
        .expect("the reveal is legal");
    runner.state().players[0].mana_pool.count_color(color)
}

fn sacellum_board() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let godspeaker = sc
        .add_creature_from_oracle(P0, "Sacellum Godspeaker", 2, 2, SACELLUM_GODSPEAKER)
        .id();
    let five = sc.add_creature_to_hand(P0, "Big Five", 5, 5).id();
    let seven = sc.add_creature_to_hand(P0, "Big Seven", 7, 7).id();
    let four = sc.add_creature_to_hand(P0, "Four", 4, 4).id();
    (sc.build(), godspeaker, five, seven, four)
}

#[test]
fn sacellum_godspeaker_adds_green_for_each_big_creature_revealed() {
    let (runner, godspeaker, five, seven, _four) = sacellum_board();
    assert_eq!(
        reveal_for_mana(
            runner,
            godspeaker,
            0,
            &[five, seven],
            &[five, seven],
            ManaType::Green
        ),
        2
    );
}

#[test]
fn sacellum_godspeaker_counts_only_the_cards_revealed() {
    let (runner, godspeaker, five, seven, _four) = sacellum_board();
    assert_eq!(
        reveal_for_mana(
            runner,
            godspeaker,
            0,
            &[five, seven],
            &[seven],
            ManaType::Green
        ),
        1
    );
}

#[test]
fn rosheen_adds_two_colorless_for_each_x_card_revealed() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let rosheen = sc
        .add_creature_from_oracle(P0, "Rosheen, Roaring Prophet", 4, 4, ROSHEEN)
        .id();
    let fireball = sc
        .add_spell_to_hand(P0, "Fireball", false)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 0,
            shards: vec![
                engine::types::mana::ManaCostShard::X,
                engine::types::mana::ManaCostShard::Red,
            ],
        })
        .id();
    let _shock = sc
        .add_spell_to_hand(P0, "Shock", true)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 0,
            shards: vec![engine::types::mana::ManaCostShard::Red],
        })
        .id();
    let runner = sc.build();
    let index = runner.state().objects[&rosheen]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("Rosheen's mana ability");
    assert_eq!(
        reveal_for_mana(
            runner,
            rosheen,
            index,
            &[fireball],
            &[fireball],
            ManaType::Colorless
        ),
        2
    );
}

// ---------------------------------------------------------------------------
// Planar Genesis, Instant {G}{U}, verbatim Scryfall Oracle text. CR 608.2c:
// the second keep runs only when the optional first keep took nothing.
// ---------------------------------------------------------------------------

const PLANAR_GENESIS: &str = "Look at the top four cards of your library. You may put a land \
card from among them onto the battlefield tapped. If you don't, put a card from among them into \
your hand. Put the rest on the bottom of your library in a random order.";

struct GenesisBoard {
    runner: GameRunner,
    land: ObjectId,
    spells: Vec<ObjectId>,
}

fn genesis_board() -> GenesisBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let genesis = sc
        .add_spell_to_hand_from_oracle(P0, "Planar Genesis", true, PLANAR_GENESIS)
        .id();
    let spells: Vec<ObjectId> = (0..3)
        .map(|i| sc.add_card_to_library_top(P0, &format!("Spell {i}")))
        .collect();
    let land = sc.add_land_to_library_top(P0, "Forest").id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&genesis].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: genesis,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("Planar Genesis is castable");
    for _ in 0..4 {
        if matches!(runner.state().waiting_for, WaitingFor::DigChoice { .. }) {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passing priority resolves the spell");
    }
    GenesisBoard {
        runner,
        land,
        spells,
    }
}

fn dig_prompt(runner: &GameRunner) -> (Vec<ObjectId>, usize, bool) {
    match &runner.state().waiting_for {
        WaitingFor::DigChoice {
            selectable_cards,
            keep_count,
            up_to,
            ..
        } => (selectable_cards.clone(), *keep_count, *up_to),
        other => panic!("expected a dig choice, got {other:?}"),
    }
}

fn library_bottom(runner: &GameRunner, n: usize) -> Vec<ObjectId> {
    let library = runner.state().library_of(P0);
    library.iter().rev().take(n).copied().collect()
}

#[test]
fn planar_genesis_puts_the_land_and_offers_no_second_card() {
    let GenesisBoard {
        mut runner,
        land,
        spells,
    } = genesis_board();
    let (selectable, keep, up_to) = dig_prompt(&runner);
    assert_eq!(selectable, vec![land], "only the land is offered first");
    assert_eq!((keep, up_to), (1, true));
    runner
        .act(GameAction::SelectCards { cards: vec![land] })
        .expect("putting the land is legal");
    let state = runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Battlefield);
    assert!(state.objects[&land].tapped, "the land enters tapped");
    assert!(
        spells
            .iter()
            .all(|id| state.objects[id].zone == Zone::Library),
        "no card goes to hand when the land was put: {:?}",
        state.waiting_for
    );
    let mut bottom = library_bottom(&runner, 3);
    bottom.sort();
    let mut expected = spells.clone();
    expected.sort();
    assert_eq!(bottom, expected, "the other three go to the bottom");
}

#[test]
fn planar_genesis_without_the_land_puts_a_card_into_hand() {
    let GenesisBoard {
        mut runner,
        land,
        spells,
    } = genesis_board();
    runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("declining the land is legal");
    let (selectable, keep, up_to) = dig_prompt(&runner);
    assert_eq!((keep, up_to), (1, false), "the hand card is mandatory");
    assert!(selectable.contains(&land) && spells.iter().all(|s| selectable.contains(s)));
    assert!(
        runner
            .act(GameAction::SelectCards { cards: vec![] })
            .is_err(),
        "the player must put a card into hand"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![spells[1]],
        })
        .expect("putting a card into hand is legal");
    let state = runner.state();
    assert_eq!(state.objects[&spells[1]].zone, Zone::Hand);
    assert_eq!(state.objects[&land].zone, Zone::Library);
    assert_eq!(library_bottom(&runner, 3).len(), 3);
}

// ---------------------------------------------------------------------------
// Rowdy Crew, Creature — Human Pirate 3/3, verbatim Scryfall Oracle text.
// CR 701.9a + CR 608.2c: the gate reads the two cards the random discard moved.
// ---------------------------------------------------------------------------

const ROWDY_CREW: &str = "Trample\nWhen this creature enters, draw three cards, then discard \
two cards at random. If two cards that share a card type are discarded this way, put two +1/+1 \
counters on this creature.";

/// Casts Rowdy Crew over a library whose top three cards are `library`
/// (spell cards built by `stage`), resolves the spell and its trigger, and
/// returns the +1/+1 counters on it and the number of cards discarded.
fn rowdy_crew_counters(stage: impl FnOnce(&mut GameScenario)) -> (u32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let crew = sc
        .add_creature_to_hand_from_oracle(P0, "Rowdy Crew", 3, 3, ROWDY_CREW)
        .id();
    stage(&mut sc);
    let mut runner = sc.build();
    let card_id = runner.state().objects[&crew].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: crew,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("Rowdy Crew is castable");
    for _ in 0..12 {
        let state = runner.state();
        if state.stack.is_empty() && state.objects[&crew].zone == Zone::Battlefield {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    let state = runner.state();
    assert_eq!(state.objects[&crew].zone, Zone::Battlefield);
    assert!(state.stack.is_empty(), "the trigger resolved");
    let counters = state.objects[&crew]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (counters, state.players[0].graveyard.len())
}

#[test]
fn rowdy_crew_discarding_two_creatures_gets_two_counters() {
    let (counters, discarded) = rowdy_crew_counters(|sc| {
        for i in 0..3 {
            sc.add_creature_to_library_top(P0, &format!("Bear {i}"), 2, 2);
        }
    });
    assert_eq!(discarded, 2, "two cards are discarded at random");
    assert_eq!(counters, 2, "two creature cards share a card type");
}

#[test]
fn rowdy_crew_discarding_cards_of_different_types_gets_none() {
    let (counters, discarded) = rowdy_crew_counters(|sc| {
        sc.add_creature_to_library_top(P0, "Bear", 2, 2);
        sc.add_spell_to_library_top(P0, "Shock", true);
        sc.add_land_to_library_top(P0, "Mountain");
    });
    assert_eq!(discarded, 2, "two cards are discarded at random");
    assert_eq!(
        counters, 0,
        "no two of a creature, an instant and a land share a type"
    );
}

// ---------------------------------------------------------------------------
// Metzali, Tower of Triumph (back face of Path of Mettle), Legendary Land,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const METZALI: &str = "{T}: Add one mana of any color.\n{1}{R}, {T}: Metzali deals 2 damage \
to each opponent.\n{2}{W}, {T}: Choose a creature at random that attacked this turn. Destroy \
that creature.";

/// Resolve the stack, failing on any prompt: Metzali's pick is the game's.
fn settle_without_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("stack never settled");
}

fn activate_described(runner: &mut GameRunner, source: ObjectId, needle: &str) {
    let ability_index = runner.state().objects[&source]
        .abilities
        .iter()
        .position(|a| a.description.as_deref().is_some_and(|d| d.contains(needle)))
        .unwrap_or_else(|| panic!("no ability containing {needle:?}"));
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    settle_without_prompts(runner);
}

/// Three players. P0 controls Metzali, three Plains, and two creatures; P1
/// one creature. With `attack`, P0 attacks with the first creature and
/// activates Metzali's last ability during the declare-attackers step;
/// otherwise in the main phase. Returns the zones of (attacker, stayer,
/// defender).
fn metzali(attack: bool) -> (Zone, Zone, Zone) {
    let mut sc = GameScenario::new_n_player(3, 5);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Theirs A", "Theirs B"]);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let metzali = sc
        .add_land_from_oracle(P0, "Metzali, Tower of Triumph", METZALI)
        .id();
    let attacker = sc.add_creature(P0, "Charging Bear", 2, 2).id();
    let stayer = sc.add_creature(P0, "Resting Bear", 2, 2).id();
    let defender = sc.add_creature(P1, "Their Bear", 2, 2).id();
    let mut runner = sc.build();
    if attack {
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P1))])
            .expect("DeclareAttackers should succeed");
    }
    activate_described(&mut runner, metzali, "at random");
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (zone(attacker), zone(stayer), zone(defender))
}

#[test]
fn metzali_destroys_the_creature_that_attacked_this_turn() {
    // CR 608.2d + CR 701.8a: the only creature that attacked is the random
    // pick and is destroyed; the others did not attack.
    assert_eq!(
        metzali(true),
        (Zone::Graveyard, Zone::Battlefield, Zone::Battlefield)
    );
}

#[test]
fn metzali_destroys_nothing_when_no_creature_attacked() {
    assert_eq!(
        metzali(false),
        (Zone::Battlefield, Zone::Battlefield, Zone::Battlefield)
    );
}

#[test]
fn metzali_deals_two_damage_to_each_opponent_only() {
    // CR 120.3: both opponents lose 2; Metzali's controller is not an
    // opponent and loses nothing.
    let mut sc = GameScenario::new_n_player(3, 5);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let metzali = sc
        .add_land_from_oracle(P0, "Metzali, Tower of Triumph", METZALI)
        .id();
    let mut runner = sc.build();
    activate_described(&mut runner, metzali, "each opponent");
    let s = runner.state();
    assert_eq!(
        (s.players[0].life, s.players[1].life, s.players[2].life),
        (20, 18, 18)
    );
}

// ---------------------------------------------------------------------------
// Skyship Weatherlight {4} Legendary Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SKYSHIP_WEATHERLIGHT: &str = "When Skyship Weatherlight enters, search your library for \
any number of artifact and/or creature cards, exile them, then shuffle.\n{4}, {T}: Choose a card \
at random that was exiled with Skyship Weatherlight. Put that card into its owner's hand.";

/// P0 casts Skyship Weatherlight, exiling the named library cards with its
/// trigger, while another card sits in exile already; then activates its
/// last ability. Returns the names of P0's hand and of the exile zone.
fn skyship(pick: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..8 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    sc.with_library_top(P1, &["Theirs A", "Theirs B"]);
    sc.add_creature_to_library_top(P0, "Library Bear", 2, 2);
    sc.add_creature_to_library_top(P0, "Library Elk", 3, 3);
    sc.add_land_to_library_top(P0, "Library Island");
    sc.add_creature_to_exile(P0, "Stranger in Exile", 1, 1);
    let skyship = sc
        .add_artifact_to_hand_from_oracle(P0, "Skyship Weatherlight", SKYSHIP_WEATHERLIGHT)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 4,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&skyship].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: skyship,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::SearchChoice { cards, .. } => {
                let picked: Vec<ObjectId> = cards
                    .iter()
                    .copied()
                    .filter(|id| pick.contains(&runner.state().objects[id].name.as_str()))
                    .collect();
                assert_eq!(picked.len(), pick.len(), "every pick is offered");
                act(&mut runner, GameAction::SelectCards { cards: picked });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&skyship].zone, Zone::Battlefield);
    activate_described(&mut runner, skyship, "at random");
    let names_in = |zone: Zone| {
        let mut names: Vec<String> = runner
            .state()
            .objects
            .values()
            .filter(|o| o.zone == zone && o.owner == P0)
            .map(|o| o.name.clone())
            .collect();
        names.sort();
        names
    };
    (names_in(Zone::Hand), names_in(Zone::Exile))
}

#[test]
fn skyship_weatherlight_returns_a_card_it_exiled() {
    // CR 607.2a + CR 608.2d: the only card exiled with Skyship is the random
    // pick; the card exiled some other way is not a candidate.
    assert_eq!(
        skyship(&["Library Elk"]),
        (
            vec!["Library Elk".to_string()],
            vec!["Stranger in Exile".to_string()]
        )
    );
}

#[test]
fn skyship_weatherlight_with_nothing_exiled_returns_nothing() {
    assert_eq!(
        skyship(&[]),
        (Vec::<String>::new(), vec!["Stranger in Exile".to_string()])
    );
}

// ---------------------------------------------------------------------------
// Brago's Representative {2} Artifact Creature — Human Advisor 1/4, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BRAGOS_REPRESENTATIVE: &str = "While voting, you get an additional vote. (The votes can be \
for different choices or for the same choice.)";

/// P0 casts Bite of the Black Rose against one opponent, optionally with
/// Brago's Representative. Returns the opponent's bear's zone and hand size.
fn bite_with_representative(representative: bool, ballots: &[&str]) -> (Zone, usize) {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bite of the Black Rose", false, BITE_OF_THE_BLACK_ROSE)
        .id();
    if representative {
        sc.add_creature(P0, "Brago's Representative", 1, 4)
            .from_oracle_text(BRAGOS_REPRESENTATIVE);
    }
    let bear = sc.add_creature(PlayerId(1), "Their Bear", 2, 2).id();
    for name in ["Card A", "Card B", "Card C"] {
        sc.add_card_to_hand(PlayerId(1), name);
    }
    let mut runner = sc.build();
    cast_and_settle_vote(&mut runner, spell, ballots);
    let state = runner.state();
    (state.objects[&bear].zone, state.players[1].hand.len())
}

#[test]
fn bragos_representative_gives_its_controller_a_second_vote() {
    // CR 701.38d: P0 casts two votes at once; sickness wins 2-1 and the
    // opponent's bear dies, with no discard.
    assert_eq!(
        bite_with_representative(true, &["sickness", "sickness", "psychosis"]),
        (Zone::Graveyard, 3)
    );
}

#[test]
fn without_bragos_representative_the_same_split_ties() {
    // One vote each: the tie resolves psychosis; the bear lives and the
    // opponent discards two.
    assert_eq!(
        bite_with_representative(false, &["sickness", "psychosis"]),
        (Zone::Battlefield, 1)
    );
}

// ---------------------------------------------------------------------------
// Magister of Worth {4}{W}{B} Creature — Angel 4/4, verbatim Scryfall Oracle
// text (Flying is printed as a keyword line).
// ---------------------------------------------------------------------------

const MAGISTER_OF_WORTH: &str = "Flying\nWill of the council \u{2014} When this creature enters, \
starting with you, each player votes for grace or condemnation. If grace gets more votes, each \
player returns each creature card from their graveyard to the battlefield. If condemnation gets \
more votes or the vote is tied, destroy all creatures other than this creature.";

/// Three players. P0 casts Magister of Worth; each player has a creature on
/// the battlefield and one in the graveyard. Returns the zones of (Magister,
/// each player's creature, each player's dead creature) and the controllers
/// of the two opponents' dead creatures.
fn magister_of_worth(ballots: &[&str]) -> ([Zone; 7], [PlayerId; 2]) {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let magister = sc
        .add_creature_to_hand_from_oracle(P0, "Magister of Worth", 4, 4, MAGISTER_OF_WORTH)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 6,
            shards: vec![],
        })
        .id();
    let mine = sc.add_creature(P0, "My Ox", 3, 3).id();
    let theirs = sc.add_creature(P1, "Their Ox", 3, 3).id();
    let third = sc.add_creature(p2, "Third Ox", 3, 3).id();
    let my_dead = sc.add_creature_to_graveyard(P0, "My Dead Bear", 2, 2).id();
    let their_dead = sc
        .add_creature_to_graveyard(P1, "Their Dead Bear", 2, 2)
        .id();
    let third_dead = sc
        .add_creature_to_graveyard(p2, "Third Dead Bear", 2, 2)
        .id();
    let mut runner = sc.build();
    cast_and_settle_vote(&mut runner, magister, ballots);
    let state = runner.state();
    let zone = |id: ObjectId| state.objects[&id].zone;
    (
        [
            zone(magister),
            zone(mine),
            zone(theirs),
            zone(third),
            zone(my_dead),
            zone(their_dead),
            zone(third_dead),
        ],
        [
            state.objects[&their_dead].controller,
            state.objects[&third_dead].controller,
        ],
    )
}

#[test]
fn magister_of_worth_grace_returns_every_players_dead_creatures() {
    // CR 701.38a: grace wins 2-1; each player returns their own creature
    // cards, under their own control, and nothing is destroyed.
    assert_eq!(
        magister_of_worth(&["grace", "condemnation", "grace"]),
        ([Zone::Battlefield; 7], [P1, PlayerId(2)])
    );
}

#[test]
fn magister_of_worth_condemnation_destroys_every_other_creature() {
    // Condemnation wins 2-1: every creature but Magister dies and the
    // graveyards stay put.
    let (zones, _) = magister_of_worth(&["grace", "condemnation", "condemnation"]);
    let mut expected = [Zone::Graveyard; 7];
    expected[0] = Zone::Battlefield;
    assert_eq!(zones, expected);
}

// ---------------------------------------------------------------------------
// Bound (left half of Bound // Determined) {3}{B}{G} Instant, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BOUND: &str = "Sacrifice a creature. Return up to X cards from your graveyard to your \
hand, where X is the number of colors that creature was. Exile this card.";

/// P0 casts Bound with one creature of `colors` and four cards in the
/// graveyard, then tries to return `picks` of them. Returns whether that pick
/// was accepted, the cards in hand afterwards, and the creature's zone.
fn bound(colors: Vec<ManaColor>, picks: usize) -> (bool, usize, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Bound", true, BOUND)
        .id();
    let creature = sc
        .add_creature(P0, "Painted Bear", 2, 2)
        .with_color(colors)
        .id();
    let graveyard: Vec<ObjectId> = ["Old A", "Old B", "Old C", "Old D"]
        .iter()
        .map(|name| sc.add_spell_to_graveyard(P0, name, true).id())
        .collect();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut accepted = true;
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            WaitingFor::EffectZoneChoice { .. } => {
                let cards = graveyard[..picks].to_vec();
                if runner.act(GameAction::SelectCards { cards }).is_err() {
                    accepted = false;
                    break;
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    (
        accepted,
        state.players[0].hand.len(),
        state.objects[&creature].zone,
    )
}

#[test]
fn bound_returns_as_many_cards_as_the_sacrificed_creature_had_colors() {
    // CR 608.2h: the sacrificed creature's colors are read as it last
    // existed; two colors allow two cards back, not three.
    let two = vec![ManaColor::White, ManaColor::Blue];
    assert_eq!(bound(two.clone(), 2), (true, 2, Zone::Graveyard));
    assert!(!bound(two, 3).0, "a third card is over X");
}

#[test]
fn bound_with_a_mono_colored_or_colorless_creature_returns_fewer() {
    assert_eq!(bound(vec![ManaColor::Green], 1), (true, 1, Zone::Graveyard));
    assert!(!bound(vec![ManaColor::Green], 2).0);
    assert_eq!(bound(vec![], 0), (true, 0, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Harsh Justice {2}{W} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const HARSH_JUSTICE: &str = "Cast this spell only during the declare attackers step and only if \
you've been attacked this step.\nThis turn, whenever an attacking creature deals combat damage \
to you, it deals that much damage to its controller.";

/// P1 attacks P0 with a 3/3; with `cast`, P0 casts Harsh Justice in the
/// declare-attackers step. Returns both life totals after combat.
fn harsh_justice(cast: bool) -> (i32, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Theirs A", "Theirs B"]);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Harsh Justice", true, HARSH_JUSTICE)
        .id();
    let attacker = sc.add_creature(P1, "Raging Ox", 3, 3).id();
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P0))])
        .expect("declare attackers");
    let mut cast_done = !cast;
    for _ in 0..40 {
        if matches!(
            runner.state().phase,
            Phase::EndCombat | Phase::PostCombatMain
        ) {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { player }
                if !cast_done
                    && player == P0
                    && runner.state().phase == Phase::DeclareAttackers =>
            {
                let card_id = runner.state().objects[&spell].card_id;
                act(
                    &mut runner,
                    GameAction::CastSpell {
                        object_id: spell,
                        card_id,
                        targets: vec![],
                        payment_mode: Default::default(),
                    },
                );
                cast_done = true;
            }
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(cast_done, "Harsh Justice was cast");
    let state = runner.state();
    (state.players[0].life, state.players[1].life)
}

#[test]
fn harsh_justice_reflects_combat_damage_to_the_attackers_controller() {
    // CR 603.7b + CR 120.3: the delayed trigger fires on the attacker's combat
    // damage to P0; the attacker deals that much to its controller.
    assert_eq!(harsh_justice(true), (17, 17));
}

#[test]
fn without_harsh_justice_only_the_defender_takes_damage() {
    assert_eq!(harsh_justice(false), (17, 20));
}

#[test]
fn harsh_justice_cannot_be_cast_outside_the_declare_attackers_step() {
    // CR 601.3: the printed timing restriction refuses a main-phase cast.
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Harsh Justice", true, HARSH_JUSTICE)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    assert!(runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .is_err());
}

// ---------------------------------------------------------------------------
// Weaver of Lies {5}{U}{U} Creature — Beast 4/4, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const WEAVER_OF_LIES: &str = "Morph {4}{U} (You may cast this card face down as a 2/2 creature \
for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, \
turn any number of target creatures with morph abilities other than this creature face down.";

/// P0 casts Weaver of Lies face down and turns it face up. P1 controls a
/// face-up morph creature and a vanilla creature. Picks every legal target the
/// trigger offers; returns the legal set and whether each creature ends face down.
fn weaver_of_lies() -> (Vec<TargetRef>, ObjectId, ObjectId, ObjectId, GameRunner) {
    use engine::types::mana::ManaUnit;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let weaver = sc
        .add_creature_to_hand_from_oracle(P0, "Weaver of Lies", 4, 4, WEAVER_OF_LIES)
        .id();
    let morph = sc
        .add_creature_from_oracle(P1, "Hidden Ape", 3, 3, "Morph {2}{G}")
        .id();
    let vanilla = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let mut runner = sc.build();
    for _ in 0..10 {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            ManaType::Blue,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    let card_id = runner.state().objects[&weaver].card_id;
    act(
        &mut runner,
        GameAction::PlayFaceDown {
            object_id: weaver,
            card_id,
        },
    );
    for _ in 0..10 {
        if runner.state().stack.is_empty() {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    assert!(runner.state().objects[&weaver].face_down);
    act(
        &mut runner,
        GameAction::TurnFaceUp {
            object_id: weaver,
            x: 0,
        },
    );
    let mut legal = Vec::new();
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection {
                target_slots,
                selection,
                ..
            } => {
                let slot = &target_slots[selection.current_slot];
                let pick = slot
                    .legal_targets
                    .iter()
                    .find(|t| !legal.contains(*t))
                    .cloned();
                legal.extend(slot.legal_targets.iter().cloned());
                act(&mut runner, GameAction::ChooseTarget { target: pick });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    legal.sort_by_key(|t| format!("{t:?}"));
    legal.dedup();
    (legal, weaver, morph, vanilla, runner)
}

#[test]
fn weaver_of_lies_turns_a_morph_creature_face_down() {
    // CR 708.2a: the targeted morph creature becomes a face-down 2/2.
    let (_, weaver, morph, _, runner) = weaver_of_lies();
    let state = runner.state();
    assert!(
        state.objects[&morph].face_down,
        "the morph creature is face down"
    );
    assert!(
        !state.objects[&weaver].face_down,
        "the Weaver stays face up"
    );
}

#[test]
fn weaver_of_lies_cannot_target_a_creature_without_morph_or_itself() {
    // CR 115.1: only creatures with morph abilities other than the Weaver are
    // legal targets.
    let (legal, weaver, morph, vanilla, runner) = weaver_of_lies();
    assert_eq!(legal, vec![TargetRef::Object(morph)]);
    assert!(!legal.contains(&TargetRef::Object(vanilla)));
    assert!(!legal.contains(&TargetRef::Object(weaver)));
    assert!(!runner.state().objects[&vanilla].face_down);
}

// ---------------------------------------------------------------------------
// Kefka, Dancing Mad {3}{U}{B}{R} Legendary Creature — Human Wizard 6/6,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const KEFKA: &str = "During your turn, Kefka has indestructible.\nAt the beginning of your end \
step, exile a card at random from each opponent's graveyard. You may cast any number of spells \
from among cards exiled this way without paying their mana costs. Then each player who owns a \
spell you cast this way loses life equal to its mana value.";

/// Three players; P1's graveyard holds a {3} sorcery (plus `spare` extra
/// cards), P2's a {2} sorcery. Kefka's end-step trigger offers the exiled
/// cards; P0 casts those indexed by `cast`. Returns the three life totals and
/// how many cards each opponent has left in their graveyard.
fn kefka_three(cast: &[usize], spare: usize) -> ((i32, i32, i32), (usize, usize)) {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 20);
    sc.at_phase(Phase::PostCombatMain);
    sc.with_library_top(
        P0,
        &["Filler A", "Filler B", "Filler C", "Filler D", "Filler E"],
    );
    sc.add_creature_from_oracle(P0, "Kefka, Dancing Mad", 6, 6, KEFKA);
    let a = {
        let mut b = sc.add_spell_to_graveyard(P1, "Pricey Draw", false);
        b.with_mana_cost(ManaCost::generic(3))
            .from_oracle_text("You draw two cards.");
        b.id()
    };
    let b2 = {
        let mut b = sc.add_spell_to_graveyard(PlayerId(2), "Cheap Draw", false);
        b.with_mana_cost(ManaCost::generic(2))
            .from_oracle_text("You draw a card.");
        b.id()
    };
    for n in 0..spare {
        sc.add_land_to_graveyard(P1, &format!("Spare Land {n}"));
    }
    let ids = [a, b2];
    let mut picks = cast.iter().map(|i| ids[*i]).collect::<Vec<_>>().into_iter();
    let mut runner = sc.build();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::CastOffer { .. } => {
                act(
                    &mut runner,
                    GameAction::FreeCastWindowChoice {
                        selection: picks.next(),
                    },
                );
            }
            WaitingFor::Priority { .. }
                if runner.state().phase == Phase::End && runner.state().stack.is_empty() =>
            {
                break
            }
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let s = runner.state();
    (
        (s.players[0].life, s.players[1].life, s.players[2].life),
        (s.players[1].graveyard.len(), s.players[2].graveyard.len()),
    )
}

#[test]
fn kefka_each_owner_loses_life_equal_to_their_cast_spells_mana_value() {
    // CR 202.3 + CR 119.3: P1 loses 3 for the {3} spell, P2 loses 2 for the {2}.
    assert_eq!(kefka_three(&[0, 1], 0).0, (20, 17, 18));
}

#[test]
fn kefka_owner_of_an_uncast_card_loses_nothing() {
    assert_eq!(kefka_three(&[1], 0).0, (20, 20, 18));
    assert_eq!(kefka_three(&[], 0).0, (20, 20, 20));
}

#[test]
fn kefka_exiles_one_card_from_each_opponents_graveyard() {
    // P1 has three cards in the graveyard; exactly one leaves it. Whichever was
    // picked, the declined window leaves every life total alone.
    let (life, (left_p1, left_p2)) = kefka_three(&[], 2);
    assert_eq!(life, (20, 20, 20));
    assert_eq!((left_p1, left_p2), (2, 0));
}
