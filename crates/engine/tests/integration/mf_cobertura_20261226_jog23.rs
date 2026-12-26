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

/// A creature's (zone, controller, +1/+1 counters, core types, subtypes).
type CreatureState = (
    Zone,
    PlayerId,
    u32,
    Vec<engine::types::card_type::CoreType>,
    Vec<String>,
);

/// After the enter trigger, the Assessor attacks P1 (`attack`) or stays home.
/// Returns P1's dead bear's state and the zone of P1's exiled sorcery.
fn assessor_attacks(attack: bool) -> (CreatureState, Zone) {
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

// ---------------------------------------------------------------------------
// "For each flip you win/won" — Crazed Firecat {5}{R}{R} Creature — Elemental
// Cat 4/4, Goblin Traprunner {3}{R} Creature — Goblin 4/2, Mirror March
// {5}{R} Enchantment; verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const CRAZED_FIRECAT: &str = "When this creature enters, flip a coin until you lose a flip. Put \
a +1/+1 counter on this creature for each flip you won.";

const GOBLIN_TRAPRUNNER: &str = "Whenever this creature attacks, flip three coins. For each flip \
you win, create a 1/1 red Goblin creature token that's tapped and attacking.";

const MIRROR_MARCH: &str = "Whenever a nontoken creature you control enters, flip a coin until \
you lose a flip. For each flip you won, create a token that's a copy of that creature. Those \
tokens gain haste. Exile them at the beginning of the next end step.";

/// The won flips among `events`, and whether every event `later` picks came
/// after the last flip (the instruction ran once, after the run).
fn wins_then(events: &[GameEvent], later: impl Fn(&GameEvent) -> bool) -> (usize, bool) {
    let flips: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e, GameEvent::CoinFlipped { .. }))
        .map(|(i, _)| i)
        .collect();
    let wins = events
        .iter()
        .filter(|e| matches!(e, GameEvent::CoinFlipped { won: true, .. }))
        .count();
    let last_flip = flips.last().copied().unwrap_or(0);
    let after = events
        .iter()
        .enumerate()
        .filter(|(_, e)| later(e))
        .all(|(i, _)| i > last_flip);
    (wins, after)
}

const HARDENED_SCALES: &str = "If one or more +1/+1 counters would be put on a creature you \
control, that many plus one +1/+1 counters are put on it instead.";

/// Three players. P0 casts Crazed Firecat. Returns (won flips, +1/+1
/// counters on it, number of CounterAdded events, all after the run).
fn crazed_firecat(seed: u64) -> (usize, u32, usize, bool) {
    crazed_firecat_with(seed, false)
}

fn crazed_firecat_with(seed: u64, hardened_scales: bool) -> (usize, u32, usize, bool) {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    if hardened_scales {
        sc.add_enchantment_from_oracle(P0, "Hardened Scales", HARDENED_SCALES);
    }
    for _ in 0..7 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let cat = sc
        .add_creature_to_hand_from_oracle(P0, "Crazed Firecat", 4, 4, CRAZED_FIRECAT)
        .with_mana_cost(ManaCost::Cost {
            generic: 7,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&cat].card_id;
    let mut events = act(
        &mut runner,
        GameAction::CastSpell {
            object_id: cat,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            break;
        }
        events.extend(act(&mut runner, GameAction::PassPriority));
    }
    let is_counter = |e: &GameEvent| matches!(e, GameEvent::CounterAdded { object_id, counter_type: CounterType::Plus1Plus1, .. } if *object_id == cat);
    let (wins, after) = wins_then(&events, is_counter);
    let counters = runner.state().objects[&cat]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (
        wins,
        counters,
        events.iter().filter(|e| is_counter(e)).count(),
        after,
    )
}

#[test]
fn crazed_firecat_puts_all_its_counters_at_once_after_the_flips() {
    // CR 705.2 + CR 608.2c: the counters equal the won flips and go on in one
    // event, after the last flip; with no win there are none.
    let mut seen_many = false;
    let mut seen_none = false;
    for seed in 0..40 {
        let (wins, counters, events, after) = crazed_firecat(seed);
        assert_eq!(counters as usize, wins, "seed {seed}");
        assert!(after, "seed {seed}: counters come after the run");
        assert_eq!(events, usize::from(wins > 0), "seed {seed}: one event");
        seen_many |= wins >= 2;
        seen_none |= wins == 0;
    }
    assert!(seen_many && seen_none);
}

#[test]
fn crazed_firecat_with_hardened_scales_gets_one_extra_counter_in_all() {
    // CR 614.1a: the counters arrive in one event, so Hardened Scales adds one
    // in all — wins + 1, never one per win — and none without a win.
    let mut seen = [false; 2];
    for seed in 0..40 {
        let (wins, counters, _, _) = crazed_firecat_with(seed, true);
        let expected = if wins == 0 { 0 } else { wins + 1 };
        assert_eq!(counters as usize, expected, "seed {seed}");
        seen[0] |= wins >= 2;
        seen[1] |= wins == 0;
    }
    assert_eq!(seen, [true, true]);
}

/// Three players. P0's Goblin Traprunner attacks P1. Returns (won flips,
/// Goblin tokens, how many are tapped and attacking P1, all created after
/// the run).
fn goblin_traprunner(seed: u64) -> (usize, usize, usize, bool) {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let goblin = sc
        .add_creature_from_oracle(P0, "Goblin Traprunner", 4, 2, GOBLIN_TRAPRUNNER)
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    let mut events = runner
        .declare_attackers(&[(goblin, AttackTarget::Player(P1))])
        .expect("attack")
        .events;
    // CR 508.4: each token's controller chooses whom it attacks — P1 here.
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EntryAttackTargetChoice { .. } => {
                events.extend(act(
                    &mut runner,
                    GameAction::ChooseEntryAttackTarget {
                        target: AttackTarget::Player(P1),
                    },
                ));
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            _ => break,
        }
    }
    let (wins, after) = wins_then(&events, |e| matches!(e, GameEvent::TokenCreated { .. }));
    let state = runner.state();
    let tokens: Vec<ObjectId> = state
        .objects
        .values()
        .filter(|o| o.is_token && o.zone == Zone::Battlefield && o.controller == P0)
        .map(|o| o.id)
        .collect();
    let attacking = tokens
        .iter()
        .filter(|id| {
            state.objects[id].tapped
                && state.combat.as_ref().is_some_and(|c| {
                    c.attackers
                        .iter()
                        .any(|a| a.object_id == **id && a.defending_player == P1)
                })
        })
        .count();
    (wins, tokens.len(), attacking, after)
}

#[test]
fn goblin_traprunner_makes_one_token_per_win_together_after_the_flips() {
    let mut seen = [false; 2];
    for seed in 0..30 {
        let (wins, tokens, attacking, after) = goblin_traprunner(seed);
        assert_eq!((tokens, attacking), (wins, wins), "seed {seed}");
        assert!(after, "seed {seed}: tokens come after the three flips");
        seen[0] |= wins >= 2;
        seen[1] |= wins == 0;
    }
    assert_eq!(seen, [true, true]);
}

/// Three players. P0 controls Mirror March and casts a 2/2 creature. Returns
/// (won flips, copies on the battlefield, copies with haste, copies left
/// after the end step).
fn mirror_march(seed: u64) -> (usize, usize, usize, usize) {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Mirror March", MIRROR_MARCH);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let bear = sc
        .add_creature_to_hand(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&bear].card_id;
    let mut events = act(
        &mut runner,
        GameAction::CastSpell {
            object_id: bear,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            break;
        }
        events.extend(act(&mut runner, GameAction::PassPriority));
    }
    let (wins, after) = wins_then(&events, |e| matches!(e, GameEvent::TokenCreated { .. }));
    assert!(after, "the copies come after the last flip");
    let copies = |runner: &GameRunner| -> Vec<ObjectId> {
        runner
            .state()
            .objects
            .values()
            .filter(|o| o.is_token && o.zone == Zone::Battlefield && o.name == "Urso")
            .map(|o| o.id)
            .collect()
    };
    let made = copies(&runner);
    let hasty = made
        .iter()
        .filter(|id| runner.state().objects[id].has_keyword(&Keyword::Haste))
        .count();
    runner.advance_to_combat();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        runner.declare_attackers(&[]).expect("no attack");
    }
    runner.advance_to_end_step();
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    assert_eq!(runner.state().phase, Phase::End);
    (wins, made.len(), hasty, copies(&runner).len())
}

#[test]
fn mirror_march_copies_once_per_win_all_hasty_and_all_exiled() {
    let mut seen_many = false;
    for seed in 0..40 {
        let (wins, made, hasty, left) = mirror_march(seed);
        assert_eq!((made, hasty, left), (wins, wins, 0), "seed {seed}");
        seen_many |= wins >= 2;
    }
    assert!(seen_many);
}

// ---------------------------------------------------------------------------
// Ral Zarek {2}{W}{U} Legendary Planeswalker — Ral (4) and Ral Zarek, Guest
// Lecturer {1}{B}{B} Legendary Planeswalker — Ral (3); verbatim Scryfall
// Oracle text. Both −7s count the coins that came up heads after the flips.
// ---------------------------------------------------------------------------

const RAL_ZAREK: &str = "+1: Tap target permanent, then untap another target permanent.\n\
−2: Ral Zarek deals 3 damage to any target.\n\
−7: Flip five coins. Take an extra turn after this one for each coin that comes up heads.";

const RAL_ZAREK_GUEST_LECTURER: &str = "+1: Surveil 2.\n\
−1: Any number of target players each discard a card.\n\
−2: Return target creature card with mana value 3 or less from your graveyard to the battlefield.\n\
−7: Flip five coins. Target opponent skips their next X turns, where X is the number of coins that came up heads.";

/// Three players. P0 activates the −7 (`index`) of a planeswalker with 8
/// loyalty, answering target prompts with `targets`. Returns the coins that
/// came up heads and the flips.
fn ral_ultimate(
    seed: u64,
    name: &str,
    text: &str,
    index: usize,
    targets: &[TargetRef],
) -> (GameRunner, usize, usize) {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let ral = sc
        .add_planeswalker_from_oracle(P0, name, "Ral", 8, text)
        .id();
    let mut runner = sc.build();
    let mut events = act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: ral,
            ability_index: index,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => events.extend(act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: targets.to_vec(),
                },
            )),
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            _ => break,
        }
    }
    assert!(runner.state().stack.is_empty());
    let flips = events
        .iter()
        .filter(|e| matches!(e, GameEvent::CoinFlipped { .. }))
        .count();
    let heads = events
        .iter()
        .filter(|e| matches!(e, GameEvent::CoinFlipped { won: true, .. }))
        .count();
    (runner, heads, flips)
}

#[test]
fn ral_zarek_takes_one_extra_turn_per_heads() {
    // CR 705.2 + CR 500.7: five flips, then that many extra turns as heads.
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let (runner, heads, flips) = ral_ultimate(seed, "Ral Zarek", RAL_ZAREK, 2, &[]);
        assert_eq!(flips, 5, "seed {seed}");
        let extra = &runner.state().extra_turns;
        assert_eq!(extra.len(), heads, "seed {seed}");
        assert!(extra.iter().all(|turn| turn.player == P0), "seed {seed}");
        seen.insert(heads);
    }
    assert!(seen.len() >= 3, "several heads counts: {seen:?}");
}

#[test]
fn ral_zarek_guest_lecturer_makes_the_target_skip_one_turn_per_heads() {
    // CR 705.2 + CR 614.10: X is the heads count; only the targeted opponent
    // skips turns.
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let (runner, heads, flips) = ral_ultimate(
            seed,
            "Ral Zarek, Guest Lecturer",
            RAL_ZAREK_GUEST_LECTURER,
            3,
            &[TargetRef::Player(P2)],
        );
        assert_eq!(flips, 5, "seed {seed}");
        let skip = &runner.state().turns_to_skip;
        let count = |p: PlayerId| skip.get(p.0 as usize).copied().unwrap_or(0) as usize;
        assert_eq!(
            (count(P0), count(P1), count(P2)),
            (0, 0, heads),
            "seed {seed}"
        );
        seen.insert(heads);
    }
    assert!(seen.len() >= 3, "several heads counts: {seen:?}");
}

// ---------------------------------------------------------------------------
// Karn's Sylex {3} Legendary Artifact; verbatim Scryfall Oracle text. Mana
// Confluence and Arguel's Blood Fast (front face) are verbatim too.
// ---------------------------------------------------------------------------

const KARNS_SYLEX: &str = "Karn's Sylex enters tapped.\nPlayers can't pay life to cast spells \
or to activate abilities that aren't mana abilities.\n{X}, {T}, Exile Karn's Sylex: Destroy each \
nonland permanent with mana value X or less. Activate only as a sorcery.";
const MANA_CONFLUENCE: &str = "{T}, Pay 1 life: Add one mana of any color.";
const ARGUELS_BLOOD_FAST: &str = "{1}{B}, Pay 2 life: Draw a card.\nAt the beginning of your \
upkeep, if you have 5 or less life, you may transform Arguel's Blood Fast.";

/// Three players; P2 controls Karn's Sylex when `sylex`. P0 holds Mana
/// Confluence, two Swamps and Arguel's Blood Fast.
fn sylex_board(sylex: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Your Card"; 4]);
    if sylex {
        sc.add_artifact_from_oracle(PlayerId(2), "Karn's Sylex", KARNS_SYLEX);
    }
    let confluence = sc
        .add_land_from_oracle(P0, "Mana Confluence", MANA_CONFLUENCE)
        .id();
    sc.add_basic_land(P0, ManaColor::Black);
    sc.add_basic_land(P0, ManaColor::Black);
    let blood_fast = sc
        .add_enchantment_from_oracle(P0, "Arguel's Blood Fast", ARGUELS_BLOOD_FAST)
        .id();
    (sc.build(), confluence, blood_fast)
}

fn activate_blood_fast(
    runner: &mut GameRunner,
    blood_fast: ObjectId,
) -> Result<(), engine::game::engine::EngineError> {
    use engine::types::game_state::CastPaymentMode;
    runner
        .act(GameAction::ActivateAbility {
            source_id: blood_fast,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
}

#[test]
fn karns_sylex_stops_paying_life_for_a_non_mana_ability() {
    // CR 118.3 + CR 602.2b: Arguel's Blood Fast's "Pay 2 life" can't be paid.
    let (mut runner, _, blood_fast) = sylex_board(true);
    let offered = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .any(|action| {
            matches!(action, GameAction::ActivateAbility { source_id, .. } if source_id == blood_fast)
        });
    assert!(!offered, "the life cost can't be paid, so it isn't offered");
    let hand = runner.state().players[0].hand.len();
    let _ = activate_blood_fast(&mut runner, blood_fast);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].life, 20, "no life was paid");
    assert_eq!(runner.state().players[0].hand.len(), hand, "no card drawn");

    // Control: without the Sylex the same activation pays 2 life and draws.
    let (mut runner, _, blood_fast) = sylex_board(false);
    let hand = runner.state().players[0].hand.len();
    activate_blood_fast(&mut runner, blood_fast).expect("payable without the Sylex");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].life, 18);
    assert_eq!(runner.state().players[0].hand.len(), hand + 1);
}

#[test]
fn karns_sylex_lets_a_mana_ability_pay_its_life() {
    // CR 605.1a: Mana Confluence's ability is a mana ability, so its life is
    // still paid.
    use engine::types::game_state::{CastPaymentMode, ManaChoice};
    use engine::types::mana::ManaType;
    let (mut runner, confluence, _) = sylex_board(true);
    let index = runner.state().objects[&confluence]
        .abilities
        .iter()
        .position(engine::types::ability::is_mana_ability)
        .expect("Mana Confluence has a mana ability");
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: confluence,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    if matches!(
        runner.state().waiting_for,
        WaitingFor::ChooseManaColor { .. }
    ) {
        act(
            &mut runner,
            GameAction::ChooseManaColor {
                choice: ManaChoice::SingleColor(ManaType::Red),
                count: 1,
            },
        );
    }
    assert_eq!(runner.state().players[0].life, 19, "the 1 life was paid");
    assert!(runner.state().objects[&confluence].tapped);
    assert_eq!(runner.state().players[0].mana_pool.total(), 1);
}

#[test]
fn karns_sylex_destroys_each_nonland_permanent_of_mana_value_x_or_less() {
    // CR 107.3 + CR 602.2: X = 2 is paid; each nonland permanent of mana value
    // 2 or less is destroyed, the 3-drop and the lands stay, and the Sylex is
    // exiled as a cost.
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let sylex = sc
        .add_artifact_from_oracle(P0, "Karn's Sylex", KARNS_SYLEX)
        .id();
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let two = sc
        .add_creature(P1, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![],
        })
        .id();
    let mine = sc
        .add_creature(P0, "One Drop", 1, 1)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![],
        })
        .id();
    let three = sc
        .add_creature(PlayerId(2), "Three Drop", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: sylex,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => {
                act(&mut runner, GameAction::ChooseX { value: 2 });
            }
            WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.objects[&sylex].zone, Zone::Exile);
    assert_eq!(state.objects[&two].zone, Zone::Graveyard);
    assert_eq!(state.objects[&mine].zone, Zone::Graveyard);
    assert_eq!(state.objects[&three].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Corpse Cobble {U}{B} Instant; verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const CORPSE_COBBLE: &str = "As an additional cost to cast this spell, sacrifice any number of \
creatures.\nCreate an X/X blue and black Zombie creature token with menace, where X is the total \
power of the sacrificed creatures.\nFlashback {3}{U}{B} (You may cast this card from your \
graveyard for its flashback cost. Then exile it.)";

/// P0 casts Corpse Cobble sacrificing `chosen` (by index into its three
/// creatures: a 2/2 with a +1/+1 counter, a 1/1 and a 4/4). Returns the
/// runner, the creatures and the Zombie tokens created.
fn corpse_cobble(chosen: &[usize]) -> (GameRunner, Vec<ObjectId>, Vec<ObjectId>) {
    use engine::types::counter::CounterType;
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let pumped = sc.add_creature(P0, "Pumped Bear", 2, 2).id();
    sc.with_counter(pumped, CounterType::Plus1Plus1, 1);
    let small = sc.add_creature(P0, "Small Squire", 1, 1).id();
    let big = sc.add_creature(P0, "Big Beast", 4, 4).id();
    let cobble = sc
        .add_spell_to_hand_from_oracle(P0, "Corpse Cobble", true, CORPSE_COBBLE)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let creatures = vec![pumped, small, big];
    let picks: Vec<ObjectId> = chosen.iter().map(|&i| creatures[i]).collect();
    let card_id = runner.state().objects[&cobble].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: cobble,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            // CR 601.2b: how many creatures are sacrificed is announced first.
            WaitingFor::ChooseXValue { .. } => {
                act(
                    &mut runner,
                    GameAction::ChooseX {
                        value: picks.len() as u32,
                    },
                );
            }
            other => {
                let label: String = format!("{other:?}").chars().take(160).collect();
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|action| match action {
                        GameAction::SelectCards { cards } => {
                            cards.len() == picks.len() && cards.iter().all(|c| picks.contains(c))
                        }
                        _ => false,
                    })
                    .unwrap_or_else(|| panic!("no matching sacrifice choice at {label}"));
                act(&mut runner, action);
            }
        }
    }
    let tokens = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].name.contains("Zombie"))
        .collect();
    (runner, creatures, tokens)
}

#[test]
fn corpse_cobble_makes_a_zombie_as_big_as_the_sacrificed_creatures_power() {
    // CR 601.2h + CR 608.2h: the 3/3 (2/2 with a +1/+1 counter, read as it last
    // existed) and the 1/1 are sacrificed: a 4/4 Zombie with menace.
    let (runner, creatures, tokens) = corpse_cobble(&[0, 1]);
    let state = runner.state();
    assert_eq!(state.objects[&creatures[0]].zone, Zone::Graveyard);
    assert_eq!(state.objects[&creatures[1]].zone, Zone::Graveyard);
    assert_eq!(state.objects[&creatures[2]].zone, Zone::Battlefield);
    let [zombie] = tokens.as_slice() else {
        panic!("one Zombie token: {tokens:?}");
    };
    let zombie = &state.objects[zombie];
    assert_eq!((zombie.power, zombie.toughness), (Some(4), Some(4)));
    assert!(zombie
        .keywords
        .contains(&engine::types::keywords::Keyword::Menace));
}

#[test]
fn corpse_cobble_with_only_the_big_beast_makes_a_four_four() {
    // Control: a different set gives a different total.
    let (runner, _, tokens) = corpse_cobble(&[2]);
    let [zombie] = tokens.as_slice() else {
        panic!("one Zombie token: {tokens:?}");
    };
    let zombie = &runner.state().objects[zombie];
    assert_eq!((zombie.power, zombie.toughness), (Some(4), Some(4)));
    let (runner, _, tokens) = corpse_cobble(&[0, 1, 2]);
    let zombie = &runner.state().objects[&tokens[0]];
    assert_eq!((zombie.power, zombie.toughness), (Some(8), Some(8)));
}

// Soulblast {3}{R}{R}{R} Instant; verbatim Scryfall Oracle text. Same
// cost-paid population as Corpse Cobble.
const SOULBLAST: &str = "As an additional cost to cast this spell, sacrifice all creatures you \
control.\nSoulblast deals damage to any target equal to the total power of the sacrificed \
creatures.";

#[test]
fn soulblast_deals_the_total_power_of_every_creature_you_sacrificed() {
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let a = sc.add_creature(P0, "Bear", 2, 2).id();
    let b = sc.add_creature(P0, "Ogre", 3, 3).id();
    let theirs = sc.add_creature(P1, "Their Ogre", 3, 3).id();
    let blast = sc
        .add_spell_to_hand_from_oracle(P0, "Soulblast", true, SOULBLAST)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&blast].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: blast,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(PlayerId(2))),
                    },
                );
            }
            // "all creatures you control": every one of them is paid.
            WaitingFor::PayCost {
                choices, min_count, ..
            } => {
                assert_eq!(min_count, choices.len(), "all of them, none optional");
                act(&mut runner, GameAction::SelectCards { cards: choices });
            }
            other => {
                let label: String = format!("{other:?}").chars().take(200).collect();
                panic!("unexpected prompt {label}");
            }
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&a].zone, Zone::Graveyard);
    assert_eq!(state.objects[&b].zone, Zone::Graveyard);
    assert_eq!(state.objects[&theirs].zone, Zone::Battlefield, "only yours");
    assert_eq!(state.players[2].life, 15, "2 + 3 damage");
    assert_eq!(state.players[1].life, 20);
}

// ---------------------------------------------------------------------------
// Dracoplasm {U}{R} Creature — Shapeshifter 0/0; verbatim Scryfall Oracle text
// (Flying is the keyword line).
// ---------------------------------------------------------------------------

const DRACOPLASM: &str = "Flying\nAs this creature enters, sacrifice any number of creatures. \
This creature's power becomes the total power of those creatures and its toughness becomes their \
total toughness.\n{R}: This creature gets +1/+0 until end of turn.";

/// P0 casts Dracoplasm and sacrifices `chosen` of its creatures (a 2/2 with a
/// +1/+1 counter, a 1/4 and an opponent-irrelevant 5/5 left alone unless
/// picked). Returns the runner, Dracoplasm and the creatures.
fn dracoplasm(chosen: &[usize]) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    use engine::types::counter::CounterType;
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let pumped = sc.add_creature(P0, "Pumped Bear", 2, 2).id();
    sc.with_counter(pumped, CounterType::Plus1Plus1, 1);
    let wall = sc.add_creature(P0, "Tall Wall", 1, 4).id();
    let beast = sc.add_creature(P0, "Big Beast", 5, 5).id();
    let draco = sc
        .add_creature_to_hand_from_oracle(P0, "Dracoplasm", 0, 0, DRACOPLASM)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .id();
    let mut runner = sc.build();
    let creatures = vec![pumped, wall, beast];
    let picks: Vec<ObjectId> = chosen.iter().map(|&i| creatures[i]).collect();
    let card_id = runner.state().objects[&draco].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: draco,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => {
                let label: String = format!("{other:?}").chars().take(200).collect();
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|action| match action {
                        GameAction::SelectCards { cards } => {
                            cards.len() == picks.len() && cards.iter().all(|c| picks.contains(c))
                        }
                        _ => false,
                    })
                    .unwrap_or_else(|| panic!("no matching sacrifice choice at {label}"));
                act(&mut runner, action);
            }
        }
    }
    (runner, draco, creatures)
}

#[test]
fn dracoplasm_takes_the_total_power_and_toughness_of_what_it_sacrificed() {
    // CR 614.1c + CR 613.4b + CR 608.2h: the 3/3 (2/2 with a counter, as it
    // last existed) and the 1/4 are sacrificed as Dracoplasm enters: it is a
    // 4/7 and lives.
    let (runner, draco, creatures) = dracoplasm(&[0, 1]);
    let state = runner.state();
    assert_eq!(state.objects[&creatures[0]].zone, Zone::Graveyard);
    assert_eq!(state.objects[&creatures[1]].zone, Zone::Graveyard);
    assert_eq!(state.objects[&creatures[2]].zone, Zone::Battlefield);
    let draco = &state.objects[&draco];
    assert_eq!(draco.zone, Zone::Battlefield);
    assert_eq!((draco.power, draco.toughness), (Some(4), Some(7)));
}

#[test]
fn dracoplasm_sacrificing_nothing_is_a_zero_zero_that_dies() {
    // Control: an empty choice leaves 0/0 and state-based actions (CR 704.5f)
    // put it into the graveyard; the other creatures stay.
    let (runner, draco, creatures) = dracoplasm(&[]);
    let state = runner.state();
    assert_eq!(state.objects[&draco].zone, Zone::Graveyard);
    assert!(creatures
        .iter()
        .all(|c| state.objects[c].zone == Zone::Battlefield));
}

#[test]
fn dracoplasm_values_stay_fixed_and_its_pump_still_applies() {
    // CR 608.2h: the totals are fixed when it enters; the {R} pump (layer 7c)
    // still adds on top of the layer-7b set.
    let (mut runner, draco, _) = dracoplasm(&[2]);
    assert_eq!(
        (
            runner.state().objects[&draco].power,
            runner.state().objects[&draco].toughness
        ),
        (Some(5), Some(5))
    );
    runner.state_mut().players[0]
        .mana_pool
        .add(engine::types::mana::ManaUnit::new(
            engine::types::mana::ManaType::Red,
            ObjectId(0),
            false,
            vec![],
        ));
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: draco,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    for _ in 0..6 {
        if runner.state().stack.is_empty() {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    let obj = &runner.state().objects[&draco];
    assert_eq!((obj.power, obj.toughness), (Some(6), Some(5)));
}

// ---------------------------------------------------------------------------
// Moorland Rescuer {5}{W} Creature — Human Knight 4/4 and Pair o' Dice Lost
// {3}{G}{G} Instant, verbatim Scryfall Oracle text. Both return "any number"
// of cards chosen as the ability resolves, capped by a TOTAL over the chosen
// set (CR 608.2d: an over-budget set is not a legal option).

const MOORLAND_RESCUER: &str = "When this creature dies, return any number of other creature \
cards with total power X or less from your graveyard to the battlefield, where X is this \
creature's power. Exile this card.";

const PAIR_O_DICE_LOST: &str = "Roll two six-sided dice. Return any number of cards with total \
mana value X or less from your graveyard to your hand, where X is the total of those results. \
Exile Pair o' Dice Lost.";

/// Drive the stack until the resolution-time zone choice opens; returns the
/// events seen on the way.
fn settle_to_zone_choice(runner: &mut GameRunner) -> Vec<GameEvent> {
    let mut seen = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { .. } => return seen,
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                seen.extend(act(runner, GameAction::PassPriority));
            }
            other => panic!("unexpected prompt before the zone choice: {other:?}"),
        }
    }
    panic!("the zone choice never opened");
}

/// The selections the engine itself offers (the AI's legal actions).
fn offered_selections(runner: &GameRunner) -> Vec<Vec<ObjectId>> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .filter_map(|action| match action {
            GameAction::SelectCards { cards } => {
                let mut cards = cards;
                cards.sort();
                Some(cards)
            }
            _ => None,
        })
        .collect()
}

fn sorted(mut ids: Vec<ObjectId>) -> Vec<ObjectId> {
    ids.sort();
    ids
}

/// Three players. Moorland Rescuer (with `counters` +1/+1 counters) dies with
/// 3-, 2- and 1-power creature cards in P0's graveyard and a 1-power one in
/// P1's. Returns the runner at the zone choice and the four card ids.
fn moorland_dies(counters: u32) -> (GameRunner, ObjectId, [ObjectId; 4]) {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let rescuer = sc
        .add_creature_from_oracle(P0, "Moorland Rescuer", 4, 4, MOORLAND_RESCUER)
        .id();
    let three = sc.add_creature_to_graveyard(P0, "Three Power", 3, 3).id();
    let two = sc.add_creature_to_graveyard(P0, "Two Power", 2, 2).id();
    let one = sc.add_creature_to_graveyard(P0, "One Power", 1, 1).id();
    let foreign = sc.add_creature_to_graveyard(P1, "Not Yours", 1, 1).id();
    let mut runner = sc.build();
    if counters > 0 {
        // The live (layer 7) power reflects the counters before it dies.
        *runner
            .state_mut()
            .objects
            .get_mut(&rescuer)
            .unwrap()
            .counters
            .entry(engine::types::counter::CounterType::Plus1Plus1)
            .or_insert(0) += counters;
        engine::game::layers::evaluate_layers(runner.state_mut());
    }
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), rescuer, Zone::Graveyard, &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    settle_to_zone_choice(&mut runner);
    (runner, rescuer, [three, two, one, foreign])
}

#[test]
fn moorland_rescuer_returns_creatures_totalling_at_most_its_power() {
    let (mut runner, rescuer, [three, two, one, foreign]) = moorland_dies(0);
    // The choice offers only P0's other creature cards, never the Rescuer.
    let WaitingFor::EffectZoneChoice { cards, .. } = runner.state().waiting_for.clone() else {
        unreachable!()
    };
    assert_eq!(sorted(cards), sorted(vec![three, two, one]));
    // CR 608.2d: 3 + 2 = 5 is over the Rescuer's power 4, so it is not offered
    // and a submission of it is refused; 3 + 1 = 4 is offered.
    let offered = offered_selections(&runner);
    assert!(!offered.contains(&sorted(vec![three, two])), "{offered:?}");
    assert!(
        !offered.contains(&sorted(vec![three, two, one])),
        "{offered:?}"
    );
    assert!(offered.contains(&sorted(vec![three, one])), "{offered:?}");
    assert!(runner
        .act(GameAction::SelectCards {
            cards: vec![three, two],
        })
        .is_err());
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![three, one],
        },
    );
    let s = runner.state();
    assert_eq!(
        (
            s.objects[&three].zone,
            s.objects[&one].zone,
            s.objects[&two].zone,
            s.objects[&foreign].zone,
            s.objects[&rescuer].zone,
        ),
        (
            Zone::Battlefield,
            Zone::Battlefield,
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Exile,
        )
    );
}

#[test]
fn moorland_rescuer_reads_its_power_as_it_last_existed() {
    // CR 608.2h: X is the Rescuer's power as it last existed on the
    // battlefield, counters included: 5, so 3 + 2 is now within budget.
    let (mut runner, _, [three, two, one, _]) = moorland_dies(1);
    let offered = offered_selections(&runner);
    assert!(offered.contains(&sorted(vec![three, two])), "{offered:?}");
    assert!(
        !offered.contains(&sorted(vec![three, two, one])),
        "{offered:?}"
    );
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![three, two],
        },
    );
    let s = runner.state();
    assert_eq!(
        (
            s.objects[&three].zone,
            s.objects[&two].zone,
            s.objects[&one].zone
        ),
        (Zone::Battlefield, Zone::Battlefield, Zone::Graveyard)
    );
}

#[test]
fn pair_o_dice_lost_returns_cards_within_the_dice_total() {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Pair o' Dice Lost", true, PAIR_O_DICE_LOST)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![],
        })
        .id();
    let mana_value = |generic| ManaCost::Cost {
        generic,
        shards: vec![],
    };
    // Mana values 12, 11 and 1: any two dice total 2..=12.
    let twelve = sc
        .add_creature_to_graveyard(P0, "Twelve Drop", 1, 1)
        .with_mana_cost(mana_value(12))
        .id();
    let eleven = sc
        .add_creature_to_graveyard(P0, "Eleven Drop", 1, 1)
        .with_mana_cost(mana_value(11))
        .id();
    let one = sc
        .add_creature_to_graveyard(P0, "One Drop", 1, 1)
        .with_mana_cost(mana_value(1))
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    let mut seen = act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    seen.extend(settle_to_zone_choice(&mut runner));
    let rolls: Vec<i32> = seen
        .iter()
        .filter_map(|event| match event {
            GameEvent::DieRolled {
                player_id: P0,
                sides: 6,
                result: Some(result),
                ..
            } => Some(i32::from(*result)),
            _ => None,
        })
        .collect();
    assert_eq!(rolls.len(), 2, "{seen:?}");
    let x: i32 = rolls.iter().sum();
    // CR 608.2d: every offered set totals X or less, and the largest card set
    // within budget is offered.
    let value_of = |id: &ObjectId| match id {
        id if *id == twelve => 12,
        id if *id == eleven => 11,
        _ => 1,
    };
    let offered = offered_selections(&runner);
    assert!(!offered.is_empty());
    for set in &offered {
        assert!(set.iter().map(value_of).sum::<i32>() <= x, "X={x}: {set:?}");
    }
    let best = if x == 12 {
        sorted(vec![eleven, one])
    } else if x >= 11 {
        sorted(vec![eleven])
    } else {
        vec![one]
    };
    assert!(offered.contains(&best), "X={x}: {offered:?}");
    // Twelve plus One is 13, over any two-dice total.
    assert!(runner
        .act(GameAction::SelectCards {
            cards: vec![twelve, one],
        })
        .is_err());
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: best.clone(),
        },
    );
    let s = runner.state();
    for id in &best {
        assert_eq!(s.objects[id].zone, Zone::Hand);
    }
    assert_eq!(s.objects[&twelve].zone, Zone::Graveyard);
    assert_eq!(s.objects[&spell].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Baba Lysaga, Night Witch {1}{B}{G} Legendary Creature — Human Warlock 3/3,
// verbatim Scryfall Oracle text.

const BABA_LYSAGA: &str = "{T}, Sacrifice up to three permanents: If there were three or more \
card types among the sacrificed permanents, each opponent loses 3 life, you gain 3 life, and you \
draw three cards.";

struct BabaBoard {
    runner: GameRunner,
    baba: ObjectId,
    /// An artifact creature, a land, an enchantment and a plain creature.
    artifact_creature: ObjectId,
    land: ObjectId,
    enchantment: ObjectId,
    creature: ObjectId,
}

fn baba_board() -> BabaBoard {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let baba = sc
        .add_creature_from_oracle(P0, "Baba Lysaga, Night Witch", 3, 3, BABA_LYSAGA)
        .id();
    let artifact_creature = sc.add_artifact_from_oracle(P0, "Clockwork Hound", "").id();
    let land = sc.add_land(P0, "Wastes").id();
    let enchantment = sc.add_enchantment_from_oracle(P0, "Quiet Charm", "").id();
    let creature = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    for name in ["Draw A", "Draw B", "Draw C", "Draw D"] {
        sc.add_card_to_library_top(P0, name);
    }
    let mut runner = sc.build();
    // Clockwork Hound is an artifact creature: two card types in one permanent.
    {
        let hound = runner
            .state_mut()
            .objects
            .get_mut(&artifact_creature)
            .unwrap();
        hound
            .card_types
            .core_types
            .push(engine::types::card_type::CoreType::Creature);
        hound.base_card_types = hound.card_types.clone();
        hound.power = Some(1);
        hound.toughness = Some(1);
        hound.base_power = Some(1);
        hound.base_toughness = Some(1);
    }
    BabaBoard {
        runner,
        baba,
        artifact_creature,
        land,
        enchantment,
        creature,
    }
}

/// Activate Baba Lysaga sacrificing `chosen`; returns (life totals, P0's hand
/// size) once the stack is empty.
fn activate_baba(board: &mut BabaBoard, chosen: &[ObjectId]) -> ([i32; 3], usize) {
    let hand_before = board.runner.state().players[0].hand.len();
    let runner = &mut board.runner;
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: board.baba,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost {
                choices,
                count,
                min_count,
                ..
            } => {
                // CR 601.2h + CR 602.2b: up to three, possibly none.
                assert_eq!((count, min_count), (3, 0));
                // CR 601.2h: costs are paid in any order, so Baba herself is
                // one of the permanents the cost can sacrifice.
                assert!(choices.contains(&board.baba));
                act(
                    runner,
                    GameAction::SelectCards {
                        cards: chosen.to_vec(),
                    },
                );
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                act(runner, GameAction::PassPriority);
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let s = runner.state();
    (
        [s.players[0].life, s.players[1].life, s.players[2].life],
        s.players[0].hand.len() - hand_before,
    )
}

#[test]
fn baba_lysaga_with_three_card_types_drains_each_opponent_and_draws() {
    let mut board = baba_board();
    let (land, enchantment, creature) = (board.land, board.enchantment, board.creature);
    // Land + enchantment + creature: three card types.
    let result = activate_baba(&mut board, &[land, enchantment, creature]);
    assert_eq!(result, ([23, 17, 17], 3));
    for id in [land, enchantment, creature] {
        assert_eq!(board.runner.state().objects[&id].zone, Zone::Graveyard);
    }
}

#[test]
fn baba_lysaga_counts_card_types_not_permanents() {
    // An artifact creature plus a land: two permanents, three card types
    // (artifact, creature, land).
    let mut board = baba_board();
    let (hound, land) = (board.artifact_creature, board.land);
    assert_eq!(activate_baba(&mut board, &[hound, land]), ([23, 17, 17], 3));
}

#[test]
fn baba_lysaga_with_two_card_types_or_none_does_nothing() {
    // Creature + land: two card types — the cost is paid, nothing else happens.
    let mut board = baba_board();
    let (creature, land) = (board.creature, board.land);
    assert_eq!(
        activate_baba(&mut board, &[creature, land]),
        ([20, 20, 20], 0)
    );
    assert_eq!(
        board.runner.state().objects[&creature].zone,
        Zone::Graveyard
    );

    // Sacrificing nothing is a legal payment and finds no card types.
    let mut board = baba_board();
    assert_eq!(activate_baba(&mut board, &[]), ([20, 20, 20], 0));
}

#[test]
fn baba_lysaga_cannot_sacrifice_more_than_three() {
    let mut board = baba_board();
    let ids = [
        board.artifact_creature,
        board.land,
        board.enchantment,
        board.creature,
    ];
    let runner = &mut board.runner;
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: board.baba,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    assert!(runner
        .act(GameAction::SelectCards {
            cards: ids.to_vec(),
        })
        .is_err());
}
