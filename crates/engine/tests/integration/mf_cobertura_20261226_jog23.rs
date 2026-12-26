//! Coverage block jog23 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

/// Cast `spell` and resolve the stack, answering every target prompt with
/// `targets`.
fn cast_and_settle(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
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
    settle(runner, targets);
}

fn settle(runner: &mut GameRunner, targets: &[TargetRef]) {
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: targets.to_vec(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("stack never settled");
}

// ---------------------------------------------------------------------------
// Assimilation Assessor {4}{B} Artifact Creature — Borg 5/5, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ASSIMILATION_ASSESSOR: &str = "When this creature enters, exile target opponent's \
graveyard.\nWhenever this creature attacks, assimilate a creature card exiled with it. (Put it \
onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and \
loses all other creature types.)";

/// Three players, each with a creature card and a sorcery in the graveyard.
/// P0 casts Assimilation Assessor targeting P1. Returns the runner, the
/// Assessor, and the graveyard cards of (P0, P1, P2).
fn assessor_enters() -> (GameRunner, ObjectId, [[ObjectId; 2]; 3]) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let assessor = sc
        .add_creature_to_hand_from_oracle(P0, "Assimilation Assessor", 5, 5, ASSIMILATION_ASSESSOR)
        .with_mana_cost(ManaCost::Cost {
            generic: 5,
            shards: vec![],
        })
        .id();
    let mut cards = [[ObjectId(0); 2]; 3];
    for (i, player) in [P0, P1, P2].into_iter().enumerate() {
        cards[i] = [
            sc.add_creature_to_graveyard(player, &format!("Dead Bear {i}"), 2, 2)
                .id(),
            sc.add_spell_to_graveyard(player, &format!("Spent Sorcery {i}"), false)
                .id(),
        ];
    }
    let mut runner = sc.build();
    cast_and_settle(&mut runner, assessor, &[TargetRef::Player(P1)]);
    (runner, assessor, cards)
}

#[test]
fn assimilation_assessor_exiles_only_the_target_opponents_graveyard() {
    // CR 115.1 + CR 400.12: one opponent is targeted and only that player's
    // graveyard is exiled; the other opponent's and the controller's stay.
    let (runner, _, cards) = assessor_enters();
    let zones = cards.map(|pair| pair.map(|id| runner.state().objects[&id].zone));
    assert_eq!(
        zones,
        [
            [Zone::Graveyard, Zone::Graveyard],
            [Zone::Exile, Zone::Exile],
            [Zone::Graveyard, Zone::Graveyard],
        ]
    );
}

/// After the enter trigger, the Assessor attacks P1 (`attack`) or stays home.
/// Returns P1's dead bear's (zone, controller, +1/+1 counters, core types,
/// subtypes) and the zone of P1's exiled sorcery.
fn assessor_attacks(
    attack: bool,
) -> (
    (
        Zone,
        PlayerId,
        u32,
        Vec<engine::types::card_type::CoreType>,
        Vec<String>,
    ),
    Zone,
) {
    use engine::types::counter::CounterType;
    let (mut runner, assessor, cards) = assessor_enters();
    {
        // The Assessor has been under P0's control since its last turn.
        let obj = runner.state_mut().objects.get_mut(&assessor).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    if attack {
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(assessor, engine::game::combat::AttackTarget::Player(P1))])
            .expect("DeclareAttackers should succeed");
        for _ in 0..24 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    act(&mut runner, GameAction::PassPriority);
                }
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
    }
    let state = runner.state();
    let bear = &state.objects[&cards[1][0]];
    (
        (
            bear.zone,
            bear.controller,
            bear.counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0),
            bear.card_types.core_types.clone(),
            bear.card_types.subtypes.clone(),
        ),
        state.objects[&cards[1][1]].zone,
    )
}

#[test]
fn assimilation_assessor_assimilates_the_exiled_creature_card_when_it_attacks() {
    use engine::types::card_type::CoreType;
    // CR 508.1m + CR 122.1: the only creature card exiled with it enters under
    // P0's control with a +1/+1 counter as a Borg artifact creature; the
    // exiled sorcery is not a creature card and stays.
    let ((zone, controller, counters, mut types, subtypes), sorcery) = assessor_attacks(true);
    types.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(
        (zone, controller, counters, types, subtypes, sorcery),
        (
            Zone::Battlefield,
            P0,
            1,
            vec![CoreType::Artifact, CoreType::Creature],
            vec!["Borg".to_string()],
            Zone::Exile
        )
    );
}

#[test]
fn assimilation_assessor_assimilates_nothing_without_attacking() {
    let ((zone, controller, counters, _, _), sorcery) = assessor_attacks(false);
    assert_eq!(
        (zone, controller, counters, sorcery),
        (Zone::Exile, P1, 0, Zone::Exile)
    );
}

// Disciple of Perdition's second mode reads the same phrase and then names
// the targeted opponent ("That player loses 1 life"); verbatim Scryfall text.
const DISCIPLE_OF_PERDITION: &str = "When this creature dies, choose one. If you have exactly 13 \
life, you may choose both instead.\n\u{2022} You draw a card and you lose 1 life.\n\u{2022} \
Exile target opponent's graveyard. That player loses 1 life.";

/// Three players, each opponent with a graveyard card. Disciple dies and its
/// second mode targets P2. Returns the zones of (P1's card, P2's card) and the
/// life totals.
fn disciple_targets_p2() -> ([Zone; 2], [i32; 3]) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let disciple = sc
        .add_creature_from_oracle(P0, "Disciple of Perdition", 1, 1, DISCIPLE_OF_PERDITION)
        .id();
    let p1_card = sc.add_creature_to_graveyard(P1, "P1 Bear", 2, 2).id();
    let p2_card = sc.add_creature_to_graveyard(P2, "P2 Bear", 2, 2).id();
    let mut runner = sc.build();
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), disciple, Zone::Graveyard, &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::AbilityModeChoice { .. } => {
                act(&mut runner, GameAction::SelectModes { indices: vec![1] });
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P2)),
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
    let s = runner.state();
    (
        [s.objects[&p1_card].zone, s.objects[&p2_card].zone],
        [s.players[0].life, s.players[1].life, s.players[2].life],
    )
}

#[test]
fn disciple_of_perdition_exiles_and_drains_only_the_targeted_opponent() {
    // CR 115.1 + CR 608.2c: P2's graveyard is exiled and "that player" is P2;
    // P1, the other opponent, keeps its graveyard and life.
    assert_eq!(
        disciple_targets_p2(),
        ([Zone::Graveyard, Zone::Exile], [20, 20, 19])
    );
}

// ---------------------------------------------------------------------------
// Smoky Lounge // Misty Salon {2}{R} // {3}{U} Enchantment — Room, real card
// data; Rampaging Soulrager {2}{R} Creature — Spirit 1/4, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const RAMPAGING_SOULRAGER: &str = "This creature gets +3/+0 as long as there are two or more \
unlocked doors among Rooms you control.";

/// The real Smoky Lounge // Misty Salon faces, each re-read from its own
/// Oracle text by the current parser (the committed fixture keeps an older
/// reading), installed as the game's card database.
fn smoky_lounge_db() -> Option<engine::database::CardDatabase> {
    use serde_json::{Map, Value};
    let fixture = crate::support::shared_card_db()?;
    let export: Map<String, Value> = ["Smoky Lounge", "Misty Salon"]
        .into_iter()
        .map(|name| {
            let mut face = fixture
                .get_face_by_name(name)
                .unwrap_or_else(|| panic!("{name} is in the fixture"))
                .clone();
            let parsed = engine::parser::parse_oracle_text(
                &face.oracle_text.clone().unwrap_or_default(),
                &face.name,
                &[],
                &["Enchantment".to_string()],
                &["Room".to_string()],
            );
            face.abilities = parsed.abilities;
            face.triggers = parsed.triggers;
            face.static_abilities = parsed.statics;
            face.replacements = parsed.replacements;
            (
                name.to_lowercase(),
                serde_json::to_value(&face).expect("CardFace serializes"),
            )
        })
        .collect();
    Some(
        engine::database::CardDatabase::from_json_str(&Value::Object(export).to_string())
            .expect("re-read faces load"),
    )
}

/// Put a Smoky Lounge // Misty Salon Room onto the battlefield for `player`.
fn add_room(
    sc: &mut GameScenario,
    db: &engine::database::CardDatabase,
    player: PlayerId,
) -> ObjectId {
    use engine::game::scenario_db::GameScenarioDbExt;
    sc.add_real_card(player, "Smoky Lounge", Zone::Battlefield, db)
}

/// Give `room` the given unlocked designations (as if its halves were cast
/// or unlocked earlier).
fn set_unlocked(runner: &mut GameRunner, room: ObjectId, left: bool, right: bool) {
    runner
        .state_mut()
        .objects
        .get_mut(&room)
        .unwrap()
        .room_unlocks = Some(engine::game::game_object::RoomUnlockState {
        left_unlocked: left,
        right_unlocked: right,
    });
}

/// Three players. P0 controls a Room with Smoky Lounge unlocked (`lounge`);
/// P1 controls a fully unlocked Room. P0 pays to unlock Misty Salon. Returns
/// the (power, toughness, flying) of each Spirit token P0 then controls.
fn unlock_misty_salon(lounge: bool) -> Option<Vec<(i32, i32, bool)>> {
    use engine::game::game_object::RoomDoor;
    use engine::types::keywords::Keyword;
    use engine::types::mana::{ManaType, ManaUnit};
    let db = smoky_lounge_db()?;
    let mut sc = GameScenario::new_n_player(3, 9);
    sc.at_phase(Phase::PreCombatMain);
    let room = add_room(&mut sc, &db, P0);
    let theirs = add_room(&mut sc, &db, P1);
    let mut runner = sc.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), &db);
    set_unlocked(&mut runner, room, lounge, false);
    set_unlocked(&mut runner, theirs, true, true);
    for ty in [
        ManaType::Blue,
        ManaType::Blue,
        ManaType::Blue,
        ManaType::Blue,
    ] {
        runner.state_mut().players[0]
            .mana_pool
            .add(ManaUnit::new(ty, room, false, vec![]));
    }
    act(
        &mut runner,
        GameAction::UnlockRoomDoor {
            object_id: room,
            door: RoomDoor::Right,
        },
    );
    settle(&mut runner, &[]);
    let state = runner.state();
    Some(
        state
            .objects
            .values()
            .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.is_token)
            .map(|o| {
                (
                    o.power.unwrap_or_default(),
                    o.toughness.unwrap_or_default(),
                    o.has_keyword(&Keyword::Flying),
                )
            })
            .collect(),
    )
}

#[test]
fn misty_salon_spirit_counts_every_unlocked_door_among_your_rooms() {
    // CR 709.5c + CR 709.5h: unlocking Misty Salon leaves both doors of P0's
    // Room unlocked, so X is 2; P1's fully unlocked Room is not P0's.
    let Some(tokens) = unlock_misty_salon(true) else {
        return;
    };
    assert_eq!(tokens, vec![(2, 2, true)]);
}

#[test]
fn misty_salon_spirit_with_the_other_door_locked_is_one_one() {
    let Some(tokens) = unlock_misty_salon(false) else {
        return;
    };
    assert_eq!(tokens, vec![(1, 1, true)]);
}

/// Three players. P0 controls Rampaging Soulrager and Rooms with the given
/// unlocked designations; P1 controls a fully unlocked Room. Returns the
/// Soulrager's power.
fn soulrager_power(rooms: &[(bool, bool)]) -> Option<i32> {
    let db = smoky_lounge_db()?;
    let mut sc = GameScenario::new_n_player(3, 9);
    sc.at_phase(Phase::PreCombatMain);
    let soulrager = sc
        .add_creature_from_oracle(P0, "Rampaging Soulrager", 1, 4, RAMPAGING_SOULRAGER)
        .id();
    let mine: Vec<ObjectId> = rooms.iter().map(|_| add_room(&mut sc, &db, P0)).collect();
    let theirs = add_room(&mut sc, &db, P1);
    let mut runner = sc.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), &db);
    for (&room, &(left, right)) in mine.iter().zip(rooms) {
        set_unlocked(&mut runner, room, left, right);
    }
    set_unlocked(&mut runner, theirs, true, true);
    engine::game::layers::evaluate_layers(runner.state_mut());
    Some(runner.state().objects[&soulrager].power.unwrap_or_default())
}

#[test]
fn rampaging_soulrager_gets_three_with_two_unlocked_doors() {
    // CR 709.5c + CR 611.3a: one fully unlocked Room is two doors, and two
    // Rooms with one door each are also two.
    let Some(full) = soulrager_power(&[(true, true)]) else {
        return;
    };
    let split = soulrager_power(&[(true, false), (false, true)]).unwrap();
    assert_eq!((full, split), (4, 4));
}

#[test]
fn rampaging_soulrager_stays_one_with_a_single_unlocked_door() {
    // Only one of P0's doors is unlocked; P1's two doors don't count.
    let Some(power) = soulrager_power(&[(true, false), (false, false)]) else {
        return;
    };
    assert_eq!(power, 1);
}

// ---------------------------------------------------------------------------
// Capricious Efreet {4}{R}{R} Creature — Efreet 6/4 and Wild Swing {3}{R}
// Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const CAPRICIOUS_EFREET: &str = "At the beginning of your upkeep, choose target nonland \
permanent you control and up to two target nonland permanents you don't control. Destroy one of \
them at random.";

const WILD_SWING: &str = "Choose three target nonenchantment permanents. Destroy one of them at \
random.";

/// Three players. P0 controls Capricious Efreet; P1 controls creatures A and
/// C, P2 controls creature B. At P0's upkeep the trigger targets the Efreet
/// and `theirs` of (A, B). Returns which of (Efreet, A, B, C) are still on
/// the battlefield.
fn efreet_upkeep(seed: u64, theirs: usize) -> [bool; 4] {
    efreet_upkeep_with(seed, theirs, |_, _| {})
}

/// [`efreet_upkeep`], running `before_resolution` on the runner and creature
/// A once the trigger's targets are chosen.
fn efreet_upkeep_with(
    seed: u64,
    theirs: usize,
    before_resolution: impl FnOnce(&mut GameRunner, ObjectId),
) -> [bool; 4] {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::End);
    let efreet = sc
        .add_creature_from_oracle(P0, "Capricious Efreet", 6, 4, CAPRICIOUS_EFREET)
        .id();
    let a = sc.add_creature(P1, "Criatura A", 2, 2).id();
    let b = sc.add_creature(P2, "Criatura B", 2, 2).id();
    let c = sc.add_creature(P1, "Criatura C", 2, 2).id();
    let mut runner = sc.build();
    // P2's end step: the next turn is P0's.
    runner.state_mut().active_player = P2;
    runner.state_mut().priority_player = P2;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P2 };
    runner.advance_to_upkeep();
    assert_eq!(runner.state().active_player, P0);
    let targets: Vec<TargetRef> = [efreet, a, b]
        .into_iter()
        .take(1 + theirs)
        .map(TargetRef::Object)
        .collect();
    act(&mut runner, GameAction::SelectTargets { targets });
    before_resolution(&mut runner, a);
    settle(&mut runner, &[]);
    let state = runner.state();
    [efreet, a, b, c].map(|id| state.objects[&id].zone == Zone::Battlefield)
}

#[test]
fn capricious_efreet_destroys_exactly_one_of_its_targets_at_random() {
    // CR 608.2c: one of the three targets is destroyed; which one varies with
    // the game's random draws, and the untargeted creature never is.
    let mut destroyed = [0usize; 3];
    for seed in 0..24 {
        let alive = efreet_upkeep(seed, 2);
        assert!(alive[3], "seed {seed}: the untargeted creature survives");
        let gone: Vec<usize> = (0..3).filter(|&i| !alive[i]).collect();
        assert_eq!(
            gone.len(),
            1,
            "seed {seed}: exactly one target dies: {alive:?}"
        );
        destroyed[gone[0]] += 1;
    }
    assert!(
        destroyed.iter().all(|&n| n > 0),
        "every target can be the one picked: {destroyed:?}"
    );
}

#[test]
fn capricious_efreet_with_no_opposing_targets_destroys_itself() {
    // Ruling: zero permanents you don't control may be targeted; then the
    // Efreet is the only target and is the one destroyed.
    assert_eq!(efreet_upkeep(3, 0), [false, true, true, true]);
}

#[test]
fn capricious_efreet_never_picks_a_target_that_left_before_resolution() {
    // Ruling: a target that became illegal is not among those chosen from;
    // creature A leaves the battlefield with the trigger on the stack, so the
    // Efreet or creature B is destroyed — always exactly one of them.
    for seed in 0..12 {
        let alive = efreet_upkeep_with(seed, 2, |runner, a| {
            let mut events = Vec::new();
            engine::game::zones::move_to_zone(runner.state_mut(), a, Zone::Graveyard, &mut events);
        });
        assert!(!alive[1] && alive[3], "seed {seed}: {alive:?}");
        assert_eq!(
            [alive[0], alive[2]].iter().filter(|&&on| !on).count(),
            1,
            "seed {seed}: one of the remaining targets dies: {alive:?}"
        );
    }
}

/// Three players. P0 casts Wild Swing targeting creatures of P1 and P2 and
/// P0's own land-free artifact. Returns which targets survive, plus the
/// untargeted creature.
fn wild_swing(seed: u64) -> [bool; 4] {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Wild Swing", false, WILD_SWING)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![engine::types::mana::ManaCostShard::Red],
        })
        .id();
    let a = sc.add_creature(P1, "Criatura A", 2, 2).id();
    let b = sc.add_creature(P2, "Criatura B", 2, 2).id();
    let mine = sc.add_creature(P0, "Criatura D", 2, 2).id();
    let c = sc.add_creature(P1, "Criatura C", 2, 2).id();
    let mut runner = sc.build();
    cast_and_settle(&mut runner, spell, &[a, b, mine].map(TargetRef::Object));
    let state = runner.state();
    [a, b, mine, c].map(|id| state.objects[&id].zone == Zone::Battlefield)
}

#[test]
fn wild_swing_destroys_one_of_its_three_targets() {
    let mut destroyed = [0usize; 3];
    for seed in 0..24 {
        let alive = wild_swing(seed);
        assert!(alive[3], "seed {seed}: the untargeted creature survives");
        let gone: Vec<usize> = (0..3).filter(|&i| !alive[i]).collect();
        assert_eq!(
            gone.len(),
            1,
            "seed {seed}: exactly one target dies: {alive:?}"
        );
        destroyed[gone[0]] += 1;
    }
    assert!(destroyed.iter().all(|&n| n > 0), "{destroyed:?}");
}
