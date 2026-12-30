//! Coverage block jog16 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Eladamri, Korvecdal {1}{G}{G} Legendary Creature — Elf Warrior, verbatim
/// Scryfall Oracle text.
const ELADAMRI: &str = "You may look at the top card of your library any time.\nYou may cast \
creature spells from the top of your library.\n{G}, {T}, Tap two untapped creatures you \
control: Reveal a card from your hand or the top card of your library. If you reveal a \
creature card this way, put it onto the battlefield. Activate only during your turn.";

struct Eladamri {
    runner: GameRunner,
    eladamri: ObjectId,
    helpers: [ObjectId; 2],
    /// Top card of P0's library: a creature.
    top_wolf: ObjectId,
    /// Second card of P0's library: a creature that is not on top.
    second_bear: ObjectId,
    /// P0's hand: a creature and a land.
    hand_elf: ObjectId,
    hand_forest: ObjectId,
}

fn eladamri() -> Eladamri {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Card"; 4]);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    let second_bear = sc
        .add_creature_to_library_top(P0, "Library Bear", 2, 2)
        .id();
    let top_wolf = sc
        .add_creature_to_library_top(P0, "Library Wolf", 3, 3)
        .id();
    let hand_elf = sc.add_creature_to_hand(P0, "Hand Elf", 1, 1).id();
    let hand_forest = sc.add_land_to_hand(P0, "Forest").id();
    let eladamri = sc
        .add_creature(P0, "Eladamri, Korvecdal", 3, 2)
        .from_oracle_text(ELADAMRI)
        .id();
    let helpers = [
        sc.add_creature(P0, "Helper One", 1, 1).id(),
        sc.add_creature(P0, "Helper Two", 1, 1).id(),
    ];
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![])],
    );
    Eladamri {
        runner: sc.build(),
        eladamri,
        helpers,
        top_wolf,
        second_bear,
        hand_elf,
        hand_forest,
    }
}

/// Activates Eladamri, pays the tap-two-creatures cost with the helpers, and
/// plays the ability out, picking `pick` at the reveal choice. Returns the cards
/// that choice offered.
fn activate_and_reveal(e: &mut Eladamri, pick: ObjectId) -> Vec<ObjectId> {
    act(
        &mut e.runner,
        GameAction::ActivateAbility {
            source_id: e.eladamri,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let mut offered = None;
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "Eladamri's controller picks the card");
                offered = Some(cards);
                act(&mut e.runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if e.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut e.runner, GameAction::PassPriority),
            other => {
                let name = other.variant_name();
                e.runner
                    .act(GameAction::SelectCards {
                        cards: e.helpers.to_vec(),
                    })
                    .unwrap_or_else(|err| panic!("tap the helpers at {name}: {err:?}"));
            }
        }
    }
    let offered = offered.expect("the ability asked which card to reveal");
    assert!(e.runner.state().stack.is_empty(), "the ability resolved");
    offered
}

/// CR 701.20a + CR 401.2 + CR 608.2d: the choice offers every card in hand and
/// the library's top card, never a card below it; the creature on top is
/// revealed and put onto the battlefield, and the cost tapped both helpers.
#[test]
fn eladamri_puts_the_revealed_top_creature_onto_the_battlefield() {
    let mut e = eladamri();
    let pick = e.top_wolf;
    let offered = activate_and_reveal(&mut e, pick);
    let mut sorted = offered.clone();
    sorted.sort();
    let mut expected = vec![e.top_wolf, e.hand_elf, e.hand_forest];
    expected.sort();
    assert_eq!(sorted, expected, "hand cards and the top card only");
    assert!(
        !offered.contains(&e.second_bear),
        "the second card is not offered"
    );
    let state = e.runner.state();
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Battlefield);
    assert_eq!(state.objects[&e.second_bear].zone, Zone::Library);
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Hand);
    assert!(e.helpers.iter().all(|id| state.objects[id].tapped));
    assert!(state.objects[&e.eladamri].tapped);
}

/// CR 701.20a: a creature card from hand is revealed and put onto the
/// battlefield; the library is untouched.
#[test]
fn eladamri_puts_a_revealed_hand_creature_onto_the_battlefield() {
    let mut e = eladamri();
    let pick = e.hand_elf;
    activate_and_reveal(&mut e, pick);
    let state = e.runner.state();
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Battlefield);
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Library);
    assert_eq!(state.library_of(P0).front(), Some(&e.top_wolf));
}

/// Control (CR 608.2c): revealing a land puts nothing onto the battlefield;
/// the land stays in hand and the top creature stays on top.
#[test]
fn eladamri_revealing_a_noncreature_moves_nothing() {
    let mut e = eladamri();
    let pick = e.hand_forest;
    activate_and_reveal(&mut e, pick);
    let state = e.runner.state();
    assert_eq!(state.objects[&e.hand_forest].zone, Zone::Hand);
    assert_eq!(state.objects[&e.top_wolf].zone, Zone::Library);
    assert_eq!(state.objects[&e.hand_elf].zone, Zone::Hand);
}

/// Control (CR 401.2): the creature below the top card is not a legal pick.
#[test]
fn eladamri_refuses_a_card_below_the_top() {
    let mut e = eladamri();
    act(
        &mut e.runner,
        GameAction::ActivateAbility {
            source_id: e.eladamri,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { .. } => break,
            WaitingFor::Priority { .. } => act(&mut e.runner, GameAction::PassPriority),
            _ => act(
                &mut e.runner,
                GameAction::SelectCards {
                    cards: e.helpers.to_vec(),
                },
            ),
        }
    }
    assert!(
        matches!(
            e.runner.state().waiting_for,
            WaitingFor::ChooseFromZoneChoice { .. }
        ),
        "the reveal choice is pending"
    );
    let refused = e
        .runner
        .act(GameAction::SelectCards {
            cards: vec![e.second_bear],
        })
        .is_err();
    assert!(refused, "the second card of the library cannot be revealed");
    assert_eq!(e.runner.state().objects[&e.second_bear].zone, Zone::Library);
    let _ = P1;
}

/// Guided Passage {G}{U}{R} Sorcery, verbatim Scryfall Oracle text.
const GUIDED_PASSAGE: &str = "Reveal the cards in your library. An opponent chooses from among \
them a creature card, a land card, and a noncreature, nonland card. You put the chosen cards \
into your hand. Then shuffle.";

struct Passage {
    runner: GameRunner,
    passage: ObjectId,
    /// P0's library, top first: two creatures, a land, an instant, and an
    /// artifact deep down.
    wolf: ObjectId,
    bear: ObjectId,
    land: ObjectId,
    bolt: ObjectId,
    relic: ObjectId,
}

fn passage() -> Passage {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Card"; 4]);
    let relic = sc.add_card_to_library_top(P0, "Deep Relic");
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    let bolt = sc.add_spell_to_library_top(P0, "Library Bolt", true).id();
    let land = sc.add_land_to_library_top(P0, "Library Forest").id();
    let bear = sc
        .add_creature_to_library_top(P0, "Library Bear", 2, 2)
        .id();
    let wolf = sc
        .add_creature_to_library_top(P0, "Library Wolf", 3, 3)
        .id();
    let passage = sc
        .add_spell_to_hand_from_oracle(P0, "Guided Passage", false, GUIDED_PASSAGE)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    // The deep card is an artifact: a noncreature, nonland card too.
    if let Some(obj) = runner.state_mut().objects.get_mut(&relic) {
        obj.card_types
            .core_types
            .push(engine::types::card_type::CoreType::Artifact);
        obj.base_card_types = obj.card_types.clone();
    }
    Passage {
        runner,
        passage,
        wolf,
        bear,
        land,
        bolt,
        relic,
    }
}

/// Casts Guided Passage and passes until the opponent's choice is offered.
fn cast_passage(board: &mut Passage) -> (Vec<ObjectId>, usize) {
    let card_id = board.runner.state().objects[&board.passage].card_id;
    act(
        &mut board.runner,
        GameAction::CastSpell {
            object_id: board.passage,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                count,
                up_to,
                ..
            } => {
                assert_eq!(player, P1, "an opponent chooses");
                assert!(!up_to, "the choice is mandatory");
                return (cards, count);
            }
            WaitingFor::Priority { .. } => act(&mut board.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("no choice: {:?}", board.runner.state().waiting_for);
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 701.20a + CR 608.2d: the whole library is revealed and the opponent
/// picks one card for each description; those go to P0's hand and the rest of
/// the library stays a library.
#[test]
fn guided_passage_puts_one_card_per_description_into_hand() {
    let mut board = passage();
    let library_size = board.runner.state().players[0].library.len();
    let (offered, count) = cast_passage(&mut board);
    assert_eq!(offered.len(), library_size, "every card of the library");
    assert_eq!(count, 3);
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.bear, board.land, board.relic],
        },
    );
    board.runner.advance_until_stack_empty();
    for chosen in [board.bear, board.land, board.relic] {
        assert_eq!(zone_of(&board.runner, chosen), Zone::Hand);
    }
    for kept in [board.wolf, board.bolt] {
        assert_eq!(zone_of(&board.runner, kept), Zone::Library);
    }
    assert_eq!(
        board.runner.state().players[0].library.len(),
        library_size - 3
    );
}

/// Control: two creatures, or a creature standing in for the
/// noncreature-nonland card, are refused; the choice stays pending.
#[test]
fn guided_passage_refuses_a_set_that_misses_a_description() {
    let mut board = passage();
    cast_passage(&mut board);
    for bad in [
        vec![board.wolf, board.bear, board.land],
        vec![board.wolf, board.land, board.land],
        vec![board.wolf, board.bolt],
    ] {
        let result = board
            .runner
            .act(GameAction::SelectCards { cards: bad.clone() });
        assert!(result.is_err(), "{bad:?} must be refused");
        assert!(matches!(
            board.runner.state().waiting_for,
            WaitingFor::ChooseFromZoneChoice { .. }
        ));
    }
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.wolf, board.land, board.bolt],
        },
    );
    board.runner.advance_until_stack_empty();
    for chosen in [board.wolf, board.land, board.bolt] {
        assert_eq!(zone_of(&board.runner, chosen), Zone::Hand);
    }
    assert_eq!(zone_of(&board.runner, board.bear), Zone::Library);
}

/// The third seat of a three-player game.
const P2: engine::types::player::PlayerId = engine::types::player::PlayerId(2);

/// Curse of Surveillance {4}{U} Enchantment — Aura Curse, verbatim Scryfall
/// Oracle text.
const CURSE_OF_SURVEILLANCE: &str = "Enchant player\nAt the beginning of enchanted player's \
upkeep, any number of target players other than that player each draw cards equal to the \
number of Curses attached to that player.";

/// Three players; P0 controls Curse of Surveillance and a second, bare Curse,
/// both enchanting P1, whose upkeep comes next. One more bare Curse on P2
/// shows the count reads only the enchanted player's Curses.
fn surveillance() -> GameRunner {
    use engine::game::effects::attach::attach_to_player;
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::Untap);
    for player in [P0, P1, P2] {
        sc.with_library_top(player, &["Library Card"; 10]);
    }
    let curse = sc
        .add_creature_from_oracle(P0, "Curse of Surveillance", 0, 0, CURSE_OF_SURVEILLANCE)
        .as_enchantment()
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let bare = sc
        .add_creature(P0, "Bare Curse", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let elsewhere = sc
        .add_creature(P0, "Other Curse", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura", "Curse"])
        .id();
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    attach_to_player(runner.state_mut(), curse, P1);
    attach_to_player(runner.state_mut(), bare, P1);
    attach_to_player(runner.state_mut(), elsewhere, P2);
    engine::game::layers::evaluate_layers(runner.state_mut());
    engine::game::trigger_index::reindex_object_triggers(runner.state_mut(), curse);
    runner
}

fn hand_size(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

/// Drives into P1's upkeep and returns the legal targets of the curse trigger.
fn surveillance_targets(runner: &mut GameRunner) -> Vec<engine::types::ability::TargetRef> {
    runner.advance_to_upkeep();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                return target_slots[0].legal_targets.clone();
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("no target selection: {:?}", runner.state().waiting_for);
}

/// CR 115.1d + CR 303.4b: at the enchanted player's upkeep, the players other
/// than that player may be targeted, and each target draws one card per Curse
/// attached to the enchanted player (two here).
#[test]
fn curse_of_surveillance_targets_draw_per_curse_on_the_enchanted_player() {
    use engine::types::ability::TargetRef;
    let mut runner = surveillance();
    let legal = surveillance_targets(&mut runner);
    assert!(legal.contains(&TargetRef::Player(P0)));
    assert!(legal.contains(&TargetRef::Player(P2)));
    assert!(
        !legal.contains(&TargetRef::Player(P1)),
        "the enchanted player is not a legal target: {legal:?}"
    );
    let before = [P0, P1, P2].map(|p| hand_size(&runner, p));
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Player(P0), TargetRef::Player(P2)],
        },
    );
    runner.advance_until_stack_empty();
    assert_eq!(hand_size(&runner, P0), before[0] + 2);
    assert_eq!(hand_size(&runner, P2), before[2] + 2);
    assert_eq!(
        hand_size(&runner, P1),
        before[1],
        "the enchanted player draws nothing"
    );
}

/// Control: the enchanted player can't be chosen as a target, and choosing no
/// target at all draws nothing.
#[test]
fn curse_of_surveillance_refuses_the_enchanted_player() {
    use engine::types::ability::TargetRef;
    let mut runner = surveillance();
    surveillance_targets(&mut runner);
    let refused = runner.act(GameAction::SelectTargets {
        targets: vec![TargetRef::Player(P1)],
    });
    assert!(
        refused.is_err(),
        "targeting the enchanted player must be refused"
    );
    let before = [P0, P1, P2].map(|p| hand_size(&runner, p));
    act(&mut runner, GameAction::SelectTargets { targets: vec![] });
    runner.advance_until_stack_empty();
    assert_eq!([P0, P1, P2].map(|p| hand_size(&runner, p)), before);
}
