//! Coverage block jog18 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// Psychotic Episode {1}{B}{B} Sorcery, verbatim Scryfall Oracle text (the
/// madness reminder text is left out).
const PSYCHOTIC_EPISODE: &str = "Target player reveals their hand and the top card of their \
library. You choose a card revealed this way. That player puts the chosen card on the bottom \
of their library.\nMadness {1}{B}";

struct Episode {
    runner: GameRunner,
    episode: ObjectId,
    /// P1's hand.
    hand_bolt: ObjectId,
    hand_bear: ObjectId,
    /// P1's library, top first: the top card, then a card below it.
    library_top: ObjectId,
    library_second: ObjectId,
    /// P0's own hand and library top: never offered.
    own_hand: ObjectId,
    own_top: ObjectId,
}

fn episode() -> Episode {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let library_second = sc.add_card_to_library_top(P1, "Their Second");
    let library_top = sc.add_card_to_library_top(P1, "Their Top");
    let hand_bolt = sc.add_card_to_hand(P1, "Their Bolt");
    let hand_bear = sc.add_card_to_hand(P1, "Their Bear");
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    let own_top = sc.add_card_to_library_top(P0, "My Top");
    let own_hand = sc.add_card_to_hand(P0, "My Card");
    let episode = sc
        .add_spell_to_hand_from_oracle(P0, "Psychotic Episode", true, PSYCHOTIC_EPISODE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Episode {
        runner: sc.build(),
        episode,
        hand_bolt,
        hand_bear,
        library_top,
        library_second,
        own_hand,
        own_top,
    }
}

/// Casts Psychotic Episode targeting P1, picks `pick` at the choice, and plays
/// the spell out. Returns the cards the choice offered.
fn cast_episode(e: &mut Episode, pick: ObjectId) -> Vec<ObjectId> {
    let card_id = e.runner.state().objects[&e.episode].card_id;
    act(
        &mut e.runner,
        GameAction::CastSpell {
            object_id: e.episode,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = None;
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut e.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                count,
                up_to,
                ..
            } => {
                assert_eq!(player, P0, "the caster chooses the card");
                assert_eq!(count, 1, "one card is chosen");
                assert!(!up_to, "the choice is mandatory");
                offered = Some(cards);
                act(&mut e.runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if e.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut e.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    assert!(e.runner.state().stack.is_empty(), "the spell resolved");
    offered.expect("the spell asked which revealed card to choose")
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort();
    ids
}

fn library_bottom(runner: &GameRunner, player: usize) -> ObjectId {
    *runner.state().players[player]
        .library
        .last()
        .expect("the library is not empty")
}

/// CR 701.20a + CR 608.2d: the target player reveals their hand and their
/// library's top card; the caster chooses among exactly those cards, and the
/// chosen hand card goes to the bottom of that player's library.
#[test]
fn psychotic_episode_puts_a_chosen_hand_card_on_the_bottom() {
    let mut e = episode();
    let pick = e.hand_bear;
    let offered = cast_episode(&mut e, pick);
    assert_eq!(
        sorted(offered),
        sorted(vec![e.hand_bolt, e.hand_bear, e.library_top]),
        "the choice offers P1's hand and P1's library top only"
    );
    let runner = &e.runner;
    assert_eq!(runner.state().objects[&e.hand_bear].zone, Zone::Library);
    assert_eq!(library_bottom(runner, 1), e.hand_bear);
    assert_eq!(runner.state().objects[&e.hand_bolt].zone, Zone::Hand);
    assert_eq!(
        runner.state().players[1].library.front(),
        Some(&e.library_top),
        "the revealed top card stays on top"
    );
    // P0's own cards are untouched.
    assert_eq!(runner.state().objects[&e.own_hand].zone, Zone::Hand);
    assert_eq!(runner.state().players[0].library.front(), Some(&e.own_top));
}

/// CR 701.20a + CR 401.2: choosing the revealed top card moves it to the
/// bottom of the same library; the card below it becomes the new top.
#[test]
fn psychotic_episode_moves_the_chosen_top_card_to_the_bottom() {
    let mut e = episode();
    let pick = e.library_top;
    cast_episode(&mut e, pick);
    let runner = &e.runner;
    assert_eq!(library_bottom(runner, 1), e.library_top);
    assert_eq!(
        runner.state().players[1].library.front(),
        Some(&e.library_second)
    );
    assert_eq!(runner.state().objects[&e.hand_bolt].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&e.hand_bear].zone, Zone::Hand);
}

/// Control: a card below the top was never revealed, and the caster's own
/// cards were never revealed, so none can be chosen.
#[test]
fn psychotic_episode_refuses_unrevealed_cards() {
    let mut e = episode();
    let card_id = e.runner.state().objects[&e.episode].card_id;
    act(
        &mut e.runner,
        GameAction::CastSpell {
            object_id: e.episode,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..16 {
        match e.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut e.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseFromZoneChoice { .. } => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut e.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    for unrevealed in [e.library_second, e.own_hand, e.own_top] {
        let result = e.runner.act(GameAction::SelectCards {
            cards: vec![unrevealed],
        });
        assert!(
            result.is_err()
                || matches!(
                    e.runner.state().waiting_for,
                    WaitingFor::ChooseFromZoneChoice { .. }
                ),
            "an unrevealed card cannot be chosen"
        );
    }
    assert_eq!(
        e.runner.state().players[1].library.get(1),
        Some(&e.library_second),
        "the unrevealed card did not move"
    );
}

/// Eye of Doom {4} Artifact, verbatim Scryfall Oracle text.
const EYE_OF_DOOM: &str = "When this artifact enters, each player chooses a nonland permanent \
and puts a doom counter on it.\n{2}, {T}, Sacrifice this artifact: Destroy each permanent with \
a doom counter on it.";

struct Doom {
    runner: GameRunner,
    eye: ObjectId,
    my_wolf: ObjectId,
    their_bear: ObjectId,
    their_elf: ObjectId,
}

fn doom() -> Doom {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let my_wolf = sc.add_creature(P0, "My Wolf", 3, 3).id();
    let their_bear = sc.add_creature(P1, "Their Bear", 2, 2).id();
    let their_elf = sc.add_creature(P1, "Their Elf", 1, 1).id();
    sc.add_land(P0, "Forest");
    let eye = sc
        .add_artifact_to_hand_from_oracle(P0, "Eye of Doom", EYE_OF_DOOM)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Doom {
        runner: sc.build(),
        eye,
        my_wolf,
        their_bear,
        their_elf,
    }
}

fn doom_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Generic(
            "doom".to_string(),
        ))
        .copied()
        .unwrap_or(0)
}

/// Casts Eye of Doom and resolves its enter trigger, each player picking the
/// permanent `picks` names for them. Returns the players in the order they
/// were asked.
fn enter_eye(
    d: &mut Doom,
    picks: &[(engine::types::player::PlayerId, ObjectId)],
) -> Vec<engine::types::player::PlayerId> {
    let card_id = d.runner.state().objects[&d.eye].card_id;
    act(
        &mut d.runner,
        GameAction::CastSpell {
            object_id: d.eye,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = Vec::new();
    for _ in 0..24 {
        match d.runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                asked.push(player);
                let pick = picks
                    .iter()
                    .find(|(who, _)| *who == player)
                    .map(|(_, id)| *id)
                    .expect("a pick for this player");
                assert!(
                    eligible.contains(&TargetRef::Object(pick)),
                    "{player:?} may choose any nonland permanent"
                );
                act(
                    &mut d.runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    },
                );
            }
            WaitingFor::Priority { .. } if d.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut d.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    assert!(d.runner.state().stack.is_empty(), "the trigger resolved");
    asked
}

/// CR 122.1 + CR 608.2d: each player chooses a nonland permanent and puts a
/// doom counter on the permanent THEY chose; then the ability destroys exactly
/// the permanents with a doom counter.
#[test]
fn eye_of_doom_marks_each_players_choice_and_destroys_them() {
    let mut d = doom();
    let (wolf, bear, elf, eye) = (d.my_wolf, d.their_bear, d.their_elf, d.eye);
    let asked = enter_eye(&mut d, &[(P0, bear), (P1, wolf)]);
    assert_eq!(asked, vec![P0, P1], "each player chooses, in turn order");
    assert_eq!(doom_counters(&d.runner, bear), 1, "P0's choice is marked");
    assert_eq!(doom_counters(&d.runner, wolf), 1, "P1's choice is marked");
    assert_eq!(doom_counters(&d.runner, elf), 0);
    assert_eq!(
        doom_counters(&d.runner, eye),
        0,
        "the counter is not on Eye"
    );

    d.runner.state_mut().players[0]
        .mana_pool
        .add(engine::types::mana::ManaUnit::new(
            engine::types::mana::ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    d.runner.state_mut().players[0]
        .mana_pool
        .add(engine::types::mana::ManaUnit::new(
            engine::types::mana::ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    act(
        &mut d.runner,
        GameAction::ActivateAbility {
            source_id: eye,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match d.runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if d.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut d.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    let zone = |id: ObjectId| d.runner.state().objects[&id].zone;
    assert_eq!(zone(eye), Zone::Graveyard, "Eye was sacrificed");
    assert_eq!(zone(bear), Zone::Graveyard);
    assert_eq!(zone(wolf), Zone::Graveyard);
    assert_eq!(
        zone(elf),
        Zone::Battlefield,
        "an unmarked permanent survives"
    );
}

/// Control: when both players choose the same permanent, each puts a counter
/// on it — two doom counters, and nothing else is marked.
#[test]
fn eye_of_doom_two_players_choosing_one_permanent_put_two_counters() {
    let mut d = doom();
    let (wolf, bear, elf) = (d.my_wolf, d.their_bear, d.their_elf);
    enter_eye(&mut d, &[(P0, elf), (P1, elf)]);
    assert_eq!(doom_counters(&d.runner, elf), 2);
    assert_eq!(doom_counters(&d.runner, bear), 0);
    assert_eq!(doom_counters(&d.runner, wolf), 0);
}

/// Noxious Vapors {1}{B}{B} Sorcery, verbatim Scryfall Oracle text.
const NOXIOUS_VAPORS: &str = "Each player reveals their hand, chooses one card of each color \
from it, then discards all other nonland cards.";

struct Vapors {
    runner: GameRunner,
    vapors: ObjectId,
    /// P0's hand: two white cards, a white-blue card, and a land.
    my_white_a: ObjectId,
    my_white_b: ObjectId,
    my_azorius: ObjectId,
    my_land: ObjectId,
    /// P1's hand: a red, a green and a colorless card.
    their_red: ObjectId,
    their_green: ObjectId,
    their_colorless: ObjectId,
}

fn vapors() -> Vapors {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let colored = |sc: &mut GameScenario, player, name: &str, colors: Vec<ManaColor>| {
        sc.add_creature_to_hand(player, name, 1, 1)
            .with_color(colors)
            .id()
    };
    let my_white_a = colored(&mut sc, P0, "My White A", vec![ManaColor::White]);
    let my_white_b = colored(&mut sc, P0, "My White B", vec![ManaColor::White]);
    let my_azorius = colored(
        &mut sc,
        P0,
        "My Azorius",
        vec![ManaColor::White, ManaColor::Blue],
    );
    let my_land = sc.add_land_to_hand(P0, "My Plains").id();
    let their_red = colored(&mut sc, P1, "Their Red", vec![ManaColor::Red]);
    let their_green = colored(&mut sc, P1, "Their Green", vec![ManaColor::Green]);
    let their_colorless = colored(&mut sc, P1, "Their Colorless", vec![]);
    let vapors = sc
        .add_spell_to_hand_from_oracle(P0, "Noxious Vapors", true, NOXIOUS_VAPORS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Vapors {
        runner: sc.build(),
        vapors,
        my_white_a,
        my_white_b,
        my_azorius,
        my_land,
        their_red,
        their_green,
        their_colorless,
    }
}

/// Casts Noxious Vapors; each player keeps the cards `picks` names for them.
/// Returns, per prompt, the chooser and the cards offered.
fn cast_vapors(
    v: &mut Vapors,
    picks: &[(engine::types::player::PlayerId, Vec<ObjectId>)],
) -> Vec<(engine::types::player::PlayerId, Vec<ObjectId>)> {
    let card_id = v.runner.state().objects[&v.vapors].card_id;
    act(
        &mut v.runner,
        GameAction::CastSpell {
            object_id: v.vapors,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = Vec::new();
    for _ in 0..24 {
        match v.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                asked.push((player, cards));
                let pick = picks
                    .iter()
                    .find(|(who, _)| *who == player)
                    .map(|(_, ids)| ids.clone())
                    .expect("a pick for this player");
                act(&mut v.runner, GameAction::SelectCards { cards: pick });
            }
            WaitingFor::Priority { .. } if v.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut v.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(v.runner.state().stack.is_empty(), "the spell resolved");
    asked
}

/// CR 608.2d + CR 701.9a: each player keeps one card of each color they choose
/// (a white-blue card stands for one color) and discards every other nonland
/// card; lands and the kept cards stay in hand.
#[test]
fn noxious_vapors_each_player_keeps_one_card_per_color() {
    let mut v = vapors();
    let (wa, wb, az, land) = (v.my_white_a, v.my_white_b, v.my_azorius, v.my_land);
    let (red, green, colorless) = (v.their_red, v.their_green, v.their_colorless);
    // P0 keeps White A for white and the Azorius card for blue.
    let asked = cast_vapors(&mut v, &[(P0, vec![wa, az]), (P1, vec![red, green])]);
    let choosers: Vec<_> = asked.iter().map(|(who, _)| *who).collect();
    assert_eq!(
        choosers,
        vec![P0, P1],
        "each player chooses from their own hand"
    );
    let zone = |id: ObjectId| v.runner.state().objects[&id].zone;
    assert_eq!(zone(wa), Zone::Hand);
    assert_eq!(zone(az), Zone::Hand);
    assert_eq!(
        zone(wb),
        Zone::Graveyard,
        "a second white card is discarded"
    );
    assert_eq!(zone(land), Zone::Hand, "lands are never discarded");
    assert_eq!(zone(red), Zone::Hand);
    assert_eq!(zone(green), Zone::Hand);
    assert_eq!(
        zone(colorless),
        Zone::Graveyard,
        "a colorless card fits no color and is discarded"
    );
}

/// Control: two white cards cannot both be kept (each kept card stands for a
/// different color), and a player is offered only their own hand.
#[test]
fn noxious_vapors_refuses_two_cards_for_one_color() {
    let mut v = vapors();
    let (wa, wb, red) = (v.my_white_a, v.my_white_b, v.their_red);
    let card_id = v.runner.state().objects[&v.vapors].card_id;
    act(
        &mut v.runner,
        GameAction::CastSpell {
            object_id: v.vapors,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match v.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0);
                assert!(!cards.contains(&red), "P0 is offered only their own hand");
                break;
            }
            WaitingFor::Priority { .. } => act(&mut v.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let refused = v.runner.act(GameAction::SelectCards {
        cards: vec![wa, wb],
    });
    assert!(refused.is_err(), "two white cards fill only one color");
    assert!(matches!(
        v.runner.state().waiting_for,
        WaitingFor::ChooseFromZoneChoice { player: P0, .. }
    ));
}

/// Burning of Xinye {4}{R}{R} Sorcery, verbatim Scryfall Oracle text.
const BURNING_OF_XINYE: &str = "You destroy four lands you control, then target opponent \
destroys four lands they control. Then Burning of Xinye deals 4 damage to each creature.";

struct Xinye {
    runner: GameRunner,
    burning: ObjectId,
    my_lands: Vec<ObjectId>,
    their_lands: Vec<ObjectId>,
    /// A 3/4 and a 3/5 on each side.
    my_small: ObjectId,
    my_big: ObjectId,
    their_small: ObjectId,
    their_big: ObjectId,
}

fn xinye() -> Xinye {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let my_lands = (0..5)
        .map(|n| sc.add_land(P0, &format!("My Land {n}")).id())
        .collect();
    let their_lands = (0..5)
        .map(|n| sc.add_land(P1, &format!("Their Land {n}")).id())
        .collect();
    let my_small = sc.add_creature(P0, "My Small", 3, 4).id();
    let my_big = sc.add_creature(P0, "My Big", 3, 5).id();
    let their_small = sc.add_creature(P1, "Their Small", 3, 4).id();
    let their_big = sc.add_creature(P1, "Their Big", 3, 5).id();
    let burning = sc
        .add_spell_to_hand_from_oracle(P0, "Burning of Xinye", true, BURNING_OF_XINYE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Xinye {
        runner: sc.build(),
        burning,
        my_lands,
        their_lands,
        my_small,
        my_big,
        their_small,
        their_big,
    }
}

/// Casts Burning of Xinye at P1 and resolves it; each player destroys the lands
/// `picks` names for them. Returns, per prompt, the chooser, the cards offered
/// and the required count.
fn cast_xinye(
    x: &mut Xinye,
    picks: &[(engine::types::player::PlayerId, Vec<ObjectId>)],
) -> Vec<(engine::types::player::PlayerId, Vec<TargetRef>, usize)> {
    let card_id = x.runner.state().objects[&x.burning].card_id;
    act(
        &mut x.runner,
        GameAction::CastSpell {
            object_id: x.burning,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = Vec::new();
    for _ in 0..24 {
        match x.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => act(
                &mut x.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseObjectsSelection {
                player,
                eligible,
                min,
                ..
            } => {
                asked.push((player, eligible, min as usize));
                let pick = picks
                    .iter()
                    .find(|(who, _)| *who == player)
                    .map(|(_, ids)| ids.clone())
                    .expect("a pick for this player");
                act(
                    &mut x.runner,
                    GameAction::SelectTargets {
                        targets: pick.into_iter().map(TargetRef::Object).collect(),
                    },
                );
            }
            WaitingFor::Priority { .. } if x.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut x.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(x.runner.state().stack.is_empty(), "the spell resolved");
    asked
}

/// CR 701.8a + CR 608.2d: you choose and destroy four of your lands, then the
/// target opponent chooses and destroys four of theirs; then 4 damage to each
/// creature (CR 120.3) kills the 3/4s and spares the 3/5s.
#[test]
fn burning_of_xinye_each_side_destroys_four_chosen_lands() {
    let mut x = xinye();
    let mine: Vec<_> = x.my_lands[..4].to_vec();
    let theirs: Vec<_> = x.their_lands[1..].to_vec();
    let asked = cast_xinye(&mut x, &[(P0, mine.clone()), (P1, theirs.clone())]);
    let choosers: Vec<_> = asked.iter().map(|(who, _, _)| *who).collect();
    assert_eq!(
        choosers,
        vec![P0, P1],
        "you choose first, then the opponent"
    );
    for (who, offered, count) in &asked {
        assert_eq!(*count, 4, "exactly four lands");
        let own = if *who == P0 {
            &x.my_lands
        } else {
            &x.their_lands
        };
        assert_eq!(offered.len(), 5, "{who:?} is offered their own five lands");
        assert!(offered
            .iter()
            .all(|target| matches!(target, TargetRef::Object(id) if own.contains(id))));
    }
    let zone = |id: ObjectId| x.runner.state().objects[&id].zone;
    for id in mine.iter().chain(theirs.iter()) {
        assert_eq!(zone(*id), Zone::Graveyard, "a chosen land is destroyed");
    }
    assert_eq!(zone(x.my_lands[4]), Zone::Battlefield);
    assert_eq!(zone(x.their_lands[0]), Zone::Battlefield);
    assert_eq!(zone(x.my_small), Zone::Graveyard);
    assert_eq!(zone(x.their_small), Zone::Graveyard);
    assert_eq!(zone(x.my_big), Zone::Battlefield);
    assert_eq!(zone(x.their_big), Zone::Battlefield);
}

/// Control: three lands are not four, and the choice is refused.
#[test]
fn burning_of_xinye_refuses_fewer_than_four_lands() {
    let mut x = xinye();
    let card_id = x.runner.state().objects[&x.burning].card_id;
    act(
        &mut x.runner,
        GameAction::CastSpell {
            object_id: x.burning,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match x.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut x.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
            ),
            WaitingFor::ChooseObjectsSelection { player, .. } => {
                assert_eq!(player, P0);
                break;
            }
            WaitingFor::Priority { .. } => act(&mut x.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let three = x.my_lands[..3]
        .iter()
        .copied()
        .map(TargetRef::Object)
        .collect();
    let refused = x.runner.act(GameAction::SelectTargets { targets: three });
    assert!(refused.is_err(), "three lands are not four");
    assert!(x
        .my_lands
        .iter()
        .all(|id| x.runner.state().objects[id].zone == Zone::Battlefield));
}

/// Dr. Leonard "Bones" McCoy {1}{G}{W}, Legendary Creature — Human Doctor 2/2,
/// verbatim Scryfall Oracle text.
const BONES_MCCOY: &str = "Flash\nWhen Dr. McCoy enters, choose one —\n• Return target \
non-Doctor permanent card from your graveyard to your hand.\n• Choose up to one other target \
creature. When it dies this turn, return that card to the battlefield under its owner's control \
with a +1/+1 counter on it at the beginning of the next end step.";

const MURDER: &str = "Destroy target creature.";

struct Bones {
    runner: GameRunner,
    mccoy: ObjectId,
    /// P0's creature, chosen by the second mode.
    bear: ObjectId,
    /// P1's creature: a second legal choice, never chosen.
    ogre: ObjectId,
    murder: ObjectId,
}

fn bones() -> Bones {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B", "My Filler C"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B", "Their Filler C"]);
    let bear = sc.add_creature(P0, "My Bear", 2, 2).id();
    let ogre = sc.add_creature(P1, "Their Ogre", 3, 3).id();
    let mccoy = sc
        .add_creature_to_hand_from_oracle(P0, "Dr. Leonard \"Bones\" McCoy", 2, 2, BONES_MCCOY)
        .with_subtypes(vec!["Human", "Doctor"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Bones {
        runner: sc.build(),
        mccoy,
        bear,
        ogre,
        murder,
    }
}

/// Casts McCoy, picks the second mode, and chooses `chosen` for it. Returns
/// the objects the mode offered.
fn cast_bones(b: &mut Bones, chosen: ObjectId) -> Vec<ObjectId> {
    let card_id = b.runner.state().objects[&b.mccoy].card_id;
    act(
        &mut b.runner,
        GameAction::CastSpell {
            object_id: b.mccoy,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = Vec::new();
    for _ in 0..24 {
        match b.runner.state().waiting_for.clone() {
            WaitingFor::AbilityModeChoice { .. } => {
                act(&mut b.runner, GameAction::SelectModes { indices: vec![1] })
            }
            WaitingFor::TriggerTargetSelection { target_slots, .. }
            | WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots
                    .iter()
                    .flat_map(|slot| slot.legal_targets.iter())
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                act(
                    &mut b.runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(chosen)),
                    },
                );
            }
            WaitingFor::Priority { .. } if b.runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut b.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("McCoy never resolved: {:?}", b.runner.state().waiting_for);
}

fn murder(b: &mut Bones, victim: ObjectId) {
    let card_id = b.runner.state().objects[&b.murder].card_id;
    act(
        &mut b.runner,
        GameAction::CastSpell {
            object_id: b.murder,
            card_id,
            targets: vec![victim],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..24 {
        match b.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut b.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(victim)),
                },
            ),
            WaitingFor::Priority { .. } if b.runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut b.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Murder never resolved: {:?}", b.runner.state().waiting_for);
}

fn p1p1(b: &Bones, id: ObjectId) -> u32 {
    b.runner.state().objects[&id]
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn bones_mccoy_returns_the_chosen_creature_at_the_next_end_step() {
    let mut b = bones();
    let (bear, ogre) = (b.bear, b.ogre);
    let offered = cast_bones(&mut b, bear);
    assert!(offered.contains(&bear) && offered.contains(&ogre));
    assert!(!offered.contains(&b.mccoy), "\"other\" target creature");
    murder(&mut b, bear);
    assert_eq!(
        b.runner.state().objects[&b.bear].zone,
        Zone::Graveyard,
        "the return waits for the next end step"
    );
    b.runner.advance_to_phase(Phase::End);
    b.runner.advance_until_stack_empty();
    let bear = b.runner.state().objects[&b.bear].clone();
    assert_eq!(
        bear.zone,
        Zone::Battlefield,
        "the chosen creature came back"
    );
    assert_eq!(bear.controller, P0, "under its owner's control");
    assert_eq!(p1p1(&b, b.bear), 1, "with a +1/+1 counter on it");
}

#[test]
fn bones_mccoy_leaves_an_unchosen_creature_in_the_graveyard() {
    let mut b = bones();
    let (bear, ogre) = (b.bear, b.ogre);
    cast_bones(&mut b, bear);
    murder(&mut b, ogre);
    b.runner.advance_to_phase(Phase::End);
    b.runner.advance_until_stack_empty();
    assert_eq!(b.runner.state().objects[&b.ogre].zone, Zone::Graveyard);
    assert_eq!(b.runner.state().objects[&b.bear].zone, Zone::Battlefield);
    assert_eq!(p1p1(&b, b.bear), 0, "the chosen creature never died");
}

// ---------------------------------------------------------------------------
// Endless Whispers {2}{B}{B} Enchantment, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ENDLESS_WHISPERS: &str = "Each creature has \"When this creature dies, choose target \
opponent. That player puts this card from its owner's graveyard onto the battlefield under \
their control at the beginning of the next end step.\"";

struct Whispers {
    runner: GameRunner,
    /// Owned and controlled by P0.
    bear: ObjectId,
    /// Owned and controlled by P1.
    ogre: ObjectId,
    murder: ObjectId,
}

fn whispers() -> Whispers {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B", "My Filler C"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B", "Their Filler C"]);
    sc.add_enchantment_from_oracle(P0, "Endless Whispers", ENDLESS_WHISPERS);
    let bear = sc.add_creature(P0, "My Bear", 2, 2).id();
    let ogre = sc.add_creature(P1, "Their Ogre", 3, 3).id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    Whispers {
        runner: sc.build(),
        bear,
        ogre,
        murder,
    }
}

/// Murders `victim`, lets its granted dies trigger resolve, then plays to the
/// next end step.
fn whisper_kill(w: &mut Whispers, victim: ObjectId) {
    let card_id = w.runner.state().objects[&w.murder].card_id;
    act(
        &mut w.runner,
        GameAction::CastSpell {
            object_id: w.murder,
            card_id,
            targets: vec![victim],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..24 {
        match w.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut w.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(victim)),
                },
            ),
            WaitingFor::Priority { .. } if w.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut w.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(
        w.runner.state().objects[&victim].zone,
        Zone::Graveyard,
        "the card waits for the next end step"
    );
    w.runner.advance_to_phase(Phase::End);
    if matches!(
        w.runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        act(
            &mut w.runner,
            GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
        );
        w.runner.advance_to_phase(Phase::End);
    }
    w.runner.advance_until_stack_empty();
}

#[test]
fn endless_whispers_gives_my_dead_creature_to_my_opponent() {
    let mut w = whispers();
    let bear = w.bear;
    whisper_kill(&mut w, bear);
    let bear = &w.runner.state().objects[&bear];
    assert_eq!(bear.zone, Zone::Battlefield);
    assert_eq!(bear.owner, P0);
    assert_eq!(bear.controller, P1, "under the chosen opponent's control");
}

#[test]
fn endless_whispers_gives_their_dead_creature_to_me() {
    let mut w = whispers();
    let ogre = w.ogre;
    whisper_kill(&mut w, ogre);
    let ogre = &w.runner.state().objects[&ogre];
    assert_eq!(ogre.zone, Zone::Battlefield);
    assert_eq!(ogre.owner, P1);
    assert_eq!(
        ogre.controller, P0,
        "its controller's opponent puts it back"
    );
    assert_eq!(
        w.runner.state().objects[&w.bear].controller,
        P0,
        "a creature that never died stays put"
    );
}

// ---------------------------------------------------------------------------
// The Shrines (Aven, Cabal, Nantuko), verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const AVEN_SHRINE: &str = "Whenever a player casts a spell, that player gains X life, where X \
is the number of cards in all graveyards with the same name as that spell.";
const CABAL_SHRINE: &str = "Whenever a player casts a spell, that player discards X cards, where \
X is the number of cards in all graveyards with the same name as that spell.";
const NANTUKO_SHRINE: &str = "Whenever a player casts a spell, that player creates X 1/1 green \
Squirrel creature tokens, where X is the number of cards in all graveyards with the same name \
as that spell.";

struct Shrine {
    runner: GameRunner,
    /// Two cards share this spell's name, one in each graveyard.
    echo: ObjectId,
    /// No card in any graveyard shares this spell's name.
    lonely: ObjectId,
}

fn shrine(name: &str, oracle: &str) -> Shrine {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["My Filler A", "My Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    sc.add_enchantment_from_oracle(P0, name, oracle);
    let free = || ManaCost::Cost {
        shards: vec![],
        generic: 0,
    };
    let echo = sc
        .add_spell_to_hand(P0, "Echo", false)
        .with_mana_cost(free())
        .id();
    let lonely = sc
        .add_spell_to_hand(P0, "Lonely", false)
        .with_mana_cost(free())
        .id();
    for card in ["Keep A", "Keep B", "Keep C"] {
        sc.add_card_to_hand(P0, card);
    }
    sc.add_spell_to_graveyard(P0, "Echo", false);
    sc.add_spell_to_graveyard(P1, "Echo", false);
    sc.add_spell_to_graveyard(P1, "Unrelated", false);
    Shrine {
        runner: sc.build(),
        echo,
        lonely,
    }
}

/// Casts `spell` and resolves the Shrine trigger and the spell, discarding the
/// first offered cards. Returns how many cards each discard prompt asked for.
fn cast_at_shrine(s: &mut Shrine, spell: ObjectId) -> Vec<usize> {
    let card_id = s.runner.state().objects[&spell].card_id;
    act(
        &mut s.runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut discards = Vec::new();
    for _ in 0..24 {
        match s.runner.state().waiting_for.clone() {
            WaitingFor::DiscardChoice { cards, count, .. } => {
                discards.push(count);
                act(
                    &mut s.runner,
                    GameAction::SelectCards {
                        cards: cards.into_iter().take(count).collect(),
                    },
                );
            }
            WaitingFor::Priority { .. } if s.runner.state().stack.is_empty() => return discards,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut s.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "the spell never resolved: {:?}",
        s.runner.state().waiting_for
    );
}

fn life(s: &Shrine) -> i32 {
    s.runner.state().players[0].life
}

fn squirrels(s: &Shrine) -> usize {
    s.runner
        .state()
        .battlefield
        .iter()
        .filter(|id| s.runner.state().objects[*id].name == "Squirrel")
        .count()
}

fn hand_size(s: &Shrine) -> usize {
    s.runner.state().players[0].hand.len()
}

#[test]
fn aven_shrine_counts_same_named_cards_in_every_graveyard() {
    let mut s = shrine("Aven Shrine", AVEN_SHRINE);
    let before = life(&s);
    let echo = s.echo;
    cast_at_shrine(&mut s, echo);
    assert_eq!(life(&s), before + 2, "one Echo in each graveyard");
    let lonely = s.lonely;
    cast_at_shrine(&mut s, lonely);
    assert_eq!(life(&s), before + 2, "no card shares Lonely's name");
}

#[test]
fn cabal_shrine_discards_one_card_per_same_named_card() {
    let mut s = shrine("Cabal Shrine", CABAL_SHRINE);
    let lonely = s.lonely;
    assert!(cast_at_shrine(&mut s, lonely).iter().all(|&n| n == 0));
    let before = hand_size(&s);
    let echo = s.echo;
    cast_at_shrine(&mut s, echo);
    // Echo left the hand to be cast; then two discards.
    assert_eq!(hand_size(&s), before - 3);
}

#[test]
fn nantuko_shrine_makes_one_squirrel_per_same_named_card() {
    let mut s = shrine("Nantuko Shrine", NANTUKO_SHRINE);
    let lonely = s.lonely;
    cast_at_shrine(&mut s, lonely);
    assert_eq!(squirrels(&s), 0, "no card shares Lonely's name");
    let echo = s.echo;
    cast_at_shrine(&mut s, echo);
    // Lonely is now in a graveyard too, but its name is not Echo's.
    assert_eq!(squirrels(&s), 2);
}

// ---------------------------------------------------------------------------
// Eye of Yawgmoth {3} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const EYE_OF_YAWGMOTH: &str = "{3}, {T}, Sacrifice a creature: Reveal a number of cards from \
the top of your library equal to the sacrificed creature's power. Put one into your hand and \
exile the rest.";

struct Yawgmoth {
    runner: GameRunner,
    eye: ObjectId,
    /// Power 3: the sacrificed creature.
    ogre: ObjectId,
    /// Power 1: a second legal sacrifice, kept.
    elf: ObjectId,
    /// P0's library, top first.
    library: Vec<ObjectId>,
}

fn yawgmoth() -> Yawgmoth {
    yawgmoth_with(EYE_OF_YAWGMOTH)
}

fn yawgmoth_with(text: &str) -> Yawgmoth {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    let library: Vec<ObjectId> = ["Fifth", "Fourth", "Third", "Second", "First"]
        .into_iter()
        .map(|name| sc.add_card_to_library_top(P0, name))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    for _ in 0..3 {
        sc.add_basic_land(P0, engine::types::mana::ManaColor::Black);
    }
    let eye = sc
        .add_artifact_from_oracle(P0, "Eye of Yawgmoth", text)
        .id();
    let ogre = sc.add_creature(P0, "Ogre", 3, 3).id();
    let elf = sc.add_creature(P0, "Elf", 1, 1).id();
    Yawgmoth {
        runner: sc.build(),
        eye,
        ogre,
        elf,
        library,
    }
}

/// Activates the Eye sacrificing `victim`, and keeps the revealed card at
/// `keep_index`. Returns the cards the keep choice offered.
fn activate_eye(y: &mut Yawgmoth, victim: ObjectId, keep_index: usize) -> Vec<ObjectId> {
    act(
        &mut y.runner,
        GameAction::ActivateAbility {
            source_id: y.eye,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let mut offered = Vec::new();
    for _ in 0..24 {
        match y.runner.state().waiting_for.clone() {
            WaitingFor::PayCost { choices, .. } => {
                assert!(choices.contains(&victim));
                act(
                    &mut y.runner,
                    GameAction::SelectCards {
                        cards: vec![victim],
                    },
                );
            }
            WaitingFor::DigChoice {
                cards, keep_count, ..
            } => {
                // CR 701.20a + CR 608.2c: one revealed card is kept.
                assert_eq!(keep_count, 1);
                offered = cards.clone();
                act(
                    &mut y.runner,
                    GameAction::SelectCards {
                        cards: vec![cards[keep_index]],
                    },
                );
            }
            WaitingFor::Priority { .. } if y.runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut y.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the Eye never resolved: {:?}", y.runner.state().waiting_for);
}

fn zone(y: &Yawgmoth, id: ObjectId) -> Zone {
    y.runner.state().objects[&id].zone
}

#[test]
fn eye_of_yawgmoth_reveals_as_many_cards_as_the_sacrificed_power() {
    let mut y = yawgmoth();
    let (ogre, elf) = (y.ogre, y.elf);
    let offered = activate_eye(&mut y, ogre, 1);
    // CR 701.20a: the sacrificed creature's power (3) sets the reveal size.
    let top_three: Vec<ObjectId> = y.library[..3].to_vec();
    let mut sorted_offered = offered.clone();
    sorted_offered.sort();
    let mut sorted_top = top_three.clone();
    sorted_top.sort();
    assert_eq!(sorted_offered, sorted_top);
    let kept = offered[1];
    assert_eq!(zone(&y, kept), Zone::Hand);
    for id in top_three.iter().filter(|id| **id != kept) {
        assert_eq!(zone(&y, *id), Zone::Exile);
    }
    assert_eq!(zone(&y, y.library[3]), Zone::Library);
    assert_eq!(zone(&y, y.library[4]), Zone::Library);
    assert_eq!(zone(&y, ogre), Zone::Graveyard);
    assert_eq!(zone(&y, elf), Zone::Battlefield);
}

#[test]
fn eye_of_yawgmoth_sacrificing_a_one_power_creature_reveals_one_card() {
    let mut y = yawgmoth();
    let (ogre, elf) = (y.ogre, y.elf);
    let offered = activate_eye(&mut y, elf, 0);
    // A single revealed card is the only legal keep, so no choice is offered;
    // it goes to hand and nothing is exiled.
    assert!(offered.is_empty() || offered == vec![y.library[0]]);
    assert_eq!(zone(&y, y.library[0]), Zone::Hand);
    for id in &y.library[1..] {
        assert_eq!(zone(&y, *id), Zone::Library);
    }
    assert_eq!(zone(&y, elf), Zone::Graveyard);
    assert_eq!(zone(&y, ogre), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Unerring Sling {3} Artifact, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const UNERRING_SLING: &str = "{3}, {T}, Tap an untapped creature you control: This artifact \
deals damage equal to the tapped creature's power to target attacking or blocking creature \
with flying.";

/// Attacks with a 2/5 flier, then activates the Sling tapping `pick` (the Ogre
/// or the Elf). Returns the damage marked on the attacking flier.
fn sling_damage(pick_ogre: bool) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Their Filler A", "Their Filler B"]);
    for _ in 0..3 {
        sc.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    }
    let sling = sc
        .add_artifact_from_oracle(P0, "Unerring Sling", UNERRING_SLING)
        .id();
    let roc = sc.add_creature(P0, "Roc", 2, 5).flying().id();
    let ogre = sc.add_creature(P0, "Ogre", 3, 3).id();
    let elf = sc.add_creature(P0, "Elf", 1, 1).id();
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(roc, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declare attackers");
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: sling,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    let pick = if pick_ogre { ogre } else { elf };
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost { choices, .. } => {
                // CR 701.26a: the attacking Roc is already tapped and can't pay.
                assert!(choices.contains(&ogre) && choices.contains(&elf));
                assert!(!choices.contains(&roc));
                act(&mut runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                assert!(runner.state().objects[&pick].tapped);
                return runner.state().objects[&roc].damage_marked;
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the Sling never resolved: {:?}", runner.state().waiting_for);
}

#[test]
fn unerring_sling_deals_the_tapped_creatures_power() {
    // CR 118.1 + CR 701.26a: the creature tapped to pay the cost sets the
    // damage: the 3-power Ogre deals 3, the 1-power Elf deals 1.
    assert_eq!(sling_damage(true), 3);
    assert_eq!(sling_damage(false), 1);
}

// ---------------------------------------------------------------------------
// Reverse Polarity {W}{W} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const REVERSE_POLARITY: &str = "You gain X life, where X is twice the damage dealt to you so far \
this turn by artifacts.";

/// P0 is dealt 3 damage by an artifact creature and 2 by a plain creature,
/// then casts Reverse Polarity. Returns P0's life before and after.
fn polarity_life() -> (i32, i32) {
    use engine::types::card_type::CoreType;
    use engine::types::game_state::DamageRecord;
    // The records carry the source snapshot the engine takes when damage is
    // dealt; the " by artifacts" filter reads the source's types from it.
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let golem = sc
        .add_creature(P1, "Golem", 3, 3)
        .as_artifact_creature()
        .id();
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let polarity = sc
        .add_spell_to_hand_from_oracle(P0, "Reverse Polarity", true, REVERSE_POLARITY)
        .id();
    let mut runner = sc.build();
    let state = runner.state_mut();
    state.players[0].life -= 5;
    state.damage_dealt_this_turn.extend([
        DamageRecord {
            source_id: golem,
            source_controller: P1,
            target: TargetRef::Player(P0),
            target_controller: P0,
            amount: 3,
            is_combat: true,
            source_core_types: vec![CoreType::Artifact, CoreType::Creature],
            ..Default::default()
        },
        DamageRecord {
            source_id: bear,
            source_controller: P1,
            target: TargetRef::Player(P0),
            target_controller: P0,
            amount: 2,
            is_combat: true,
            source_core_types: vec![CoreType::Creature],
            ..Default::default()
        },
    ]);
    let before = runner.state().players[0].life;
    let card_id = runner.state().objects[&polarity].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: polarity,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                return (before, runner.state().players[0].life);
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Reverse Polarity never resolved");
}

#[test]
fn reverse_polarity_gains_twice_the_artifact_damage() {
    let (before, after) = polarity_life();
    // CR 120.1: only the Golem's 3 damage came from an artifact; the Bear's 2
    // does not count. X = 2 * 3.
    assert_eq!(after - before, 6);
}

// ---------------------------------------------------------------------------
// Word of Blasting {1}{R} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const WORD_OF_BLASTING: &str = "Destroy target Wall. It can't be regenerated. Word of Blasting \
deals damage equal to that Wall's mana value to the Wall's controller.";

/// Casts Word of Blasting at P1's Wall of the given mana value. Returns
/// (P0 life lost, P1 life lost, the Wall's zone).
fn blast_wall(wall_mana_value: u32) -> (i32, i32, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let wall = sc
        .add_creature(P1, "Wall of Stone", 0, 8)
        .with_subtypes(vec!["Wall"])
        .with_mana_cost(ManaCost::generic(wall_mana_value))
        .id();
    // A second Wall (P0's) keeps the target choice open.
    sc.add_creature(P0, "Wall of Wood", 0, 3)
        .with_subtypes(vec!["Wall"])
        .with_mana_cost(ManaCost::generic(1));
    let word = sc
        .add_spell_to_hand_from_oracle(P0, "Word of Blasting", true, WORD_OF_BLASTING)
        .id();
    let mut runner = sc.build();
    let (life0, life1) = (
        runner.state().players[0].life,
        runner.state().players[1].life,
    );
    let card_id = runner.state().objects[&word].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: word,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(wall)],
                },
            ),
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                let state = runner.state();
                return (
                    life0 - state.players[0].life,
                    life1 - state.players[1].life,
                    state.objects[&wall].zone,
                );
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Word of Blasting never resolved");
}

#[test]
fn word_of_blasting_deals_the_walls_mana_value_to_its_controller() {
    // CR 608.2h: the destroyed Wall's mana value is read from its last
    // known information; the damage goes to its controller, not the caster.
    assert_eq!(blast_wall(3), (0, 3, Zone::Graveyard));
    assert_eq!(blast_wall(5), (0, 5, Zone::Graveyard));
}

// ---------------------------------------------------------------------------
// Searing Rays {2}{R} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SEARING_RAYS: &str = "Choose a color. Searing Rays deals damage to each player equal to \
the number of creatures of that color that player controls.";

/// P0 controls two red creatures; P1 one red and two green. Casts Searing
/// Rays choosing `color` and returns (P0 life lost, P1 life lost).
fn searing_rays(color: &str) -> (i32, i32) {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for name in ["Red A", "Red B"] {
        sc.add_creature(P0, name, 1, 1)
            .with_color(vec![ManaColor::Red]);
    }
    sc.add_creature(P1, "Red C", 1, 1)
        .with_color(vec![ManaColor::Red]);
    for name in ["Green A", "Green B"] {
        sc.add_creature(P1, name, 1, 1)
            .with_color(vec![ManaColor::Green]);
    }
    let rays = sc
        .add_spell_to_hand_from_oracle(P0, "Searing Rays", false, SEARING_RAYS)
        .id();
    let mut runner = sc.build();
    let (life0, life1) = (
        runner.state().players[0].life,
        runner.state().players[1].life,
    );
    let card_id = runner.state().objects[&rays].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: rays,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut chose = false;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { .. } => {
                chose = true;
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: color.to_string(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                assert!(chose, "the color prompt must be reached");
                let state = runner.state();
                return (life0 - state.players[0].life, life1 - state.players[1].life);
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Searing Rays never resolved");
}

#[test]
fn searing_rays_counts_each_players_creatures_of_the_chosen_color() {
    // CR 105.4 + CR 109.4: each player is dealt damage equal to the creatures
    // of the chosen color that player controls.
    assert_eq!(searing_rays("Red"), (2, 1));
    assert_eq!(searing_rays("Green"), (0, 2));
}
