//! MagicFinder coverage routine, 31/12/2026 21 UTC: cards from the coverage
//! queue played through the engine with their real Oracle text, each beside a
//! control case.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn give_mana(runner: &mut GameRunner, player: PlayerId, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

/// What the run saw while answering prompts.
#[derive(Default)]
struct Seen {
    heist_offers: Vec<ObjectId>,
    discard_prompts: usize,
}

/// Passes priority until `stop` holds or nothing is left to do, answering
/// prompts: targets with `target`, discards with the first card offered, the
/// heist look with the first card offered.
fn drive(runner: &mut GameRunner, target: TargetRef, stop: impl Fn(&GameRunner) -> bool) -> Seen {
    let mut seen = Seen::default();
    for _ in 0..200 {
        if stop(runner) {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(target.clone()),
                    })
                    .expect("choose target");
            }
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                seen.heist_offers = cards.clone();
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("pick heisted card");
            }
            WaitingFor::DiscardChoice { cards, count, .. } => {
                seen.discard_prompts += 1;
                runner
                    .act(GameAction::SelectCards {
                        cards: cards.iter().take(count).copied().collect(),
                    })
                    .expect("discard");
            }
            WaitingFor::GameOver { .. } => break,
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|a| matches!(a, GameAction::PassPriority))
                    .or_else(|| {
                        engine::ai_support::legal_actions(runner.state())
                            .into_iter()
                            .next()
                    })
                    .expect("a legal action");
                runner.act(action).expect("act");
            }
        }
    }
    seen
}

/// Goes to the end step and resolves whatever triggered there.
fn end_step_and_resolve(runner: &mut GameRunner) -> Seen {
    for _ in 0..4 {
        if runner.state().phase == Phase::End {
            break;
        }
        runner.advance_to_end_step();
        if let WaitingFor::DeclareAttackers { .. } = runner.state().waiting_for {
            runner
                .act(GameAction::DeclareAttackers {
                    attacks: vec![],
                    bands: vec![],
                })
                .expect("no attack");
        }
    }
    assert_eq!(runner.state().phase, Phase::End);
    drive(runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    })
}

// ---------------------------------------------------------------------------
// "Discard a card, then heist target opponent's library."
// ---------------------------------------------------------------------------

const IMPETUOUS_LOOTMONGER: &str = "First strike\nWhen this creature enters, discard a card, then heist target opponent's library.\nWhenever you cast a spell you don't own, create a tapped Treasure token.";

/// Three players; P1 is the targeted opponent, P2 the bystander. Each
/// opponent's library holds three creatures.
fn lootmonger_scenario(
    with_card_in_hand: bool,
) -> (
    GameRunner,
    ObjectId,
    Option<ObjectId>,
    Vec<ObjectId>,
    Vec<ObjectId>,
) {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    let looter = s
        .add_creature_to_hand_from_oracle(P0, "Impetuous Lootmonger", 2, 1, IMPETUOUS_LOOTMONGER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let junk = with_card_in_hand.then(|| s.add_card_to_hand(P0, "Junk"));
    let mut p1_lib = Vec::new();
    let mut p2_lib = Vec::new();
    for name in ["Bear", "Goblin", "Elf"] {
        p1_lib.push(s.add_creature_to_library_top(P1, name, 2, 2).id());
        p2_lib.push(s.add_creature_to_library_top(P2, name, 2, 2).id());
    }
    let mut runner = s.build();
    give_mana(&mut runner, P0, &[ManaType::Red, ManaType::Colorless]);
    (runner, looter, junk, p1_lib, p2_lib)
}

fn cast(runner: &mut GameRunner, id: ObjectId) {
    let card_id = runner.state().objects[&id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: id,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast");
}

#[test]
fn impetuous_lootmonger_discards_then_heists_the_targeted_opponent() {
    let (mut runner, looter, junk, p1_lib, p2_lib) = lootmonger_scenario(true);
    cast(&mut runner, looter);
    let seen = drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    assert_eq!(zone(&runner, looter), Zone::Battlefield);
    assert_eq!(
        zone(&runner, junk.unwrap()),
        Zone::Graveyard,
        "discarded first"
    );
    assert_eq!(seen.heist_offers.len(), 3, "heist looked at three cards");
    assert!(seen.heist_offers.iter().all(|id| p1_lib.contains(id)));
    let exiled: Vec<_> = p1_lib
        .iter()
        .filter(|id| zone(&runner, **id) == Zone::Exile)
        .collect();
    assert_eq!(exiled.len(), 1, "one card of the targeted opponent heisted");
    // Control: the other opponent's library is untouched.
    assert!(p2_lib.iter().all(|id| zone(&runner, *id) == Zone::Library));
}

/// "Then" is sequential, not "if you do": with an empty hand nothing is
/// discarded and the heist still happens.
#[test]
fn impetuous_lootmonger_heists_even_with_an_empty_hand() {
    let (mut runner, looter, _, p1_lib, _) = lootmonger_scenario(false);
    cast(&mut runner, looter);
    let seen = drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    assert_eq!(seen.discard_prompts, 0);
    assert_eq!(
        p1_lib
            .iter()
            .filter(|id| zone(&runner, **id) == Zone::Exile)
            .count(),
        1
    );
}

const AXAVAR: &str = "Void — At the beginning of your end step, if a nonland permanent left the battlefield this turn or a spell was warped this turn, discard a card, then heist target opponent's library.\nWarp {B/R}";

const MURDER: &str = "Destroy target creature.";

/// Axavar on the battlefield; optionally a creature dies this turn; then the
/// turn goes to the end step.
fn axavar_end_step(kill_something: bool) -> (GameRunner, ObjectId, Vec<ObjectId>, Seen) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Axavar, Fate Thief", 4, 3, AXAVAR);
    let victim = s.add_creature(P1, "Victim", 2, 2).id();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    let junk = s.add_card_to_hand(P0, "Junk");
    let lib: Vec<_> = ["Bear", "Goblin", "Elf"]
        .into_iter()
        .map(|n| s.add_creature_to_library_top(P1, n, 2, 2).id())
        .collect();
    let mut runner = s.build();
    if kill_something {
        give_mana(&mut runner, P0, &[ManaType::Black]);
        runner.cast(murder).target_object(victim).resolve();
        assert_eq!(zone(&runner, victim), Zone::Graveyard);
    }
    let seen = end_step_and_resolve(&mut runner);
    let _ = junk;
    (runner, murder, lib, seen)
}

#[test]
fn axavar_heists_at_end_step_after_a_permanent_left() {
    let (runner, _, lib, seen) = axavar_end_step(true);
    assert_eq!(seen.heist_offers.len(), 3, "heist looked at three cards");
    assert_eq!(
        runner.state().players[0]
            .hand
            .iter()
            .filter(|id| runner.state().objects[*id].name == "Junk")
            .count(),
        0,
        "Junk discarded"
    );
    assert_eq!(
        lib.iter()
            .filter(|id| zone(&runner, **id) == Zone::Exile)
            .count(),
        1
    );
}

/// Control: no nonland permanent left the battlefield and nothing was warped,
/// so the void trigger does nothing.
#[test]
fn axavar_does_nothing_without_void() {
    let (runner, _, lib, seen) = axavar_end_step(false);
    assert!(seen.heist_offers.is_empty());
    assert!(runner.state().players[0]
        .hand
        .iter()
        .any(|id| runner.state().objects[id].name == "Junk"));
    assert!(lib.iter().all(|id| zone(&runner, *id) == Zone::Library));
}

// ---------------------------------------------------------------------------
// "Activate only if there are more cards in your graveyard than your library
// and only as a sorcery."
// ---------------------------------------------------------------------------

const PARADOX_KRAKEN: &str = "When this card is put into your graveyard from anywhere, conjure a card named Kraken Hatchling into your hand.\n{1}{U}: Return this card from your graveyard to the battlefield. Activate only if there are more cards in your graveyard than your library and only as a sorcery.";

fn kraken_activation(library_cards: usize) -> (GameRunner, ObjectId, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let kraken = s
        .add_creature_to_graveyard(P0, "Paradox Kraken", 6, 6)
        .from_oracle_text(PARADOX_KRAKEN)
        .id();
    s.with_graveyard(P0, &["Old A", "Old B"]);
    for i in 0..library_cards {
        s.add_card_to_library_top(P0, &format!("Lib {i}"));
    }
    let mut runner = s.build();
    give_mana(&mut runner, P0, &[ManaType::Blue, ManaType::Colorless]);
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: kraken,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    if ok {
        drive(&mut runner, TargetRef::Player(P1), |r| {
            matches!(r.state().waiting_for, WaitingFor::Priority { .. })
                && r.state().stack.is_empty()
        });
    }
    (runner, kraken, ok)
}

/// Graveyard 3 (Kraken + two) against a library of 2: the gate is open.
#[test]
fn paradox_kraken_returns_with_more_cards_in_graveyard_than_library() {
    let (runner, kraken, ok) = kraken_activation(2);
    assert!(ok, "activation allowed");
    assert_eq!(zone(&runner, kraken), Zone::Battlefield);
}

/// Control: graveyard 3 against a library of 3 is not "more".
#[test]
fn paradox_kraken_cannot_return_when_library_is_not_smaller() {
    let (runner, kraken, ok) = kraken_activation(3);
    assert!(!ok, "activation refused");
    assert_eq!(zone(&runner, kraken), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// "If a creature entered and a creature died this turn, ..."
// ---------------------------------------------------------------------------

const PERENNIAL_GRAVEWARDEN: &str = "Menace\nWhen this creature enters, it perpetually gets +1/+1.\nAt the beginning of your end step, if a creature entered and a creature died this turn, return this card from your graveyard to the battlefield tapped.";

fn gravewarden_turn(creature_enters: bool, creature_dies: bool) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let warden = s
        .add_creature_to_graveyard(P0, "Perennial Gravewarden", 2, 2)
        .from_oracle_text(PERENNIAL_GRAVEWARDEN)
        .id();
    let victim = s.add_creature(P1, "Victim", 2, 2).id();
    let bear = s
        .add_creature_to_hand_from_oracle(P0, "Bear", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let murder = s
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    let mut runner = s.build();
    if creature_enters {
        give_mana(&mut runner, P0, &[ManaType::Green]);
        cast(&mut runner, bear);
        drive(&mut runner, TargetRef::Player(P1), |r| {
            matches!(r.state().waiting_for, WaitingFor::Priority { .. })
                && r.state().stack.is_empty()
        });
        assert_eq!(zone(&runner, bear), Zone::Battlefield);
    }
    if creature_dies {
        give_mana(&mut runner, P0, &[ManaType::Black]);
        runner.cast(murder).target_object(victim).resolve();
        assert_eq!(zone(&runner, victim), Zone::Graveyard);
    }
    end_step_and_resolve(&mut runner);
    (runner, warden)
}

#[test]
fn perennial_gravewarden_returns_after_an_entry_and_a_death() {
    let (runner, warden) = gravewarden_turn(true, true);
    assert_eq!(zone(&runner, warden), Zone::Battlefield);
    assert!(runner.state().objects[&warden].tapped, "returns tapped");
}

/// Control: a death alone does not meet "entered and died".
#[test]
fn perennial_gravewarden_stays_after_only_a_death() {
    let (runner, warden) = gravewarden_turn(false, true);
    assert_eq!(zone(&runner, warden), Zone::Graveyard);
}

/// Control: an entry alone does not meet it either.
#[test]
fn perennial_gravewarden_stays_after_only_an_entry() {
    let (runner, warden) = gravewarden_turn(true, false);
    assert_eq!(zone(&runner, warden), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// "Each player discards a card and sacrifices a creature of their choice."
// ---------------------------------------------------------------------------

const RANKLE: &str = "Flying\nRankle has lifelink and haste as long as an opponent controls no creatures.\nWhen Rankle enters, you may pay 1 life. When you do, each player discards a card and sacrifices a creature of their choice.\nWhenever a player discards a card, Rankle perpetually gets +1/+0.";

struct RankleRun {
    runner: GameRunner,
    rankle: ObjectId,
    hands: Vec<ObjectId>,
    creatures: Vec<ObjectId>,
}

fn rankle_enters(pay: bool) -> RankleRun {
    let mut s = GameScenario::new_n_player(3, 11);
    s.at_phase(Phase::PreCombatMain);
    let rankle = s
        .add_creature_to_hand_from_oracle(P0, "Rankle, Pitiless Trickster", 3, 3, RANKLE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 1,
        })
        .id();
    let hands = vec![
        s.add_card_to_hand(P0, "Junk 0"),
        s.add_card_to_hand(P1, "Junk 1"),
        s.add_card_to_hand(P2, "Junk 2"),
    ];
    let creatures = vec![
        s.add_creature(P1, "Bear 1", 2, 2).id(),
        s.add_creature(P2, "Bear 2", 2, 2).id(),
    ];
    let mut runner = s.build();
    give_mana(
        &mut runner,
        P0,
        &[ManaType::Black, ManaType::Black, ManaType::Colorless],
    );
    cast(&mut runner, rankle);
    for _ in 0..200 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: pay })
                    .expect("decide");
            }
            WaitingFor::GameOver { .. } => break,
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let action = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::PassPriority))
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("a legal action");
                runner.act(action).expect("act");
            }
        }
    }
    RankleRun {
        runner,
        rankle,
        hands,
        creatures,
    }
}

#[test]
fn rankle_makes_each_player_discard_and_sacrifice() {
    let run = rankle_enters(true);
    let r = &run.runner;
    assert_eq!(r.state().players[0].life, 19, "paid 1 life");
    for id in &run.hands {
        assert_eq!(zone(r, *id), Zone::Graveyard, "each player discarded");
    }
    for id in &run.creatures {
        assert_eq!(zone(r, *id), Zone::Graveyard, "each opponent sacrificed");
    }
    // Rankle is its controller's only creature, so it is the one sacrificed.
    assert_eq!(zone(r, run.rankle), Zone::Graveyard);
}

/// Control: declining the life payment means the reflexive trigger never
/// happens.
#[test]
fn rankle_does_nothing_when_the_life_is_not_paid() {
    let run = rankle_enters(false);
    let r = &run.runner;
    assert_eq!(r.state().players[0].life, 20);
    for id in run.hands.iter().chain(&run.creatures) {
        assert_ne!(zone(r, *id), Zone::Graveyard);
    }
    assert_eq!(zone(r, run.rankle), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// "Each creature you control with an exhaust ability has haste."
// ---------------------------------------------------------------------------

const SALA: &str = "Each creature you control with an exhaust ability has haste.\nWhenever you activate an exhaust ability that isn't a mana ability, copy it. You may choose new targets for the copy.";

const EXHAUSTER: &str = "Exhaust — {2}: Put two +1/+1 counters on this creature. (Activate each exhaust ability only once.)";

fn has_haste(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .keywords
        .iter()
        .any(|k| matches!(k, engine::types::keywords::Keyword::Haste))
}

/// Sala on the battlefield beside one creature with an exhaust ability, one
/// with an ordinary activated ability and one opponent creature with exhaust.
#[test]
fn sala_gives_haste_only_to_own_creatures_with_an_exhaust_ability() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Sala, Deck Boss", 2, 3, SALA);
    let exhauster = s
        .add_creature_from_oracle(P0, "Exhauster", 2, 2, EXHAUSTER)
        .id();
    let pinger = s
        .add_creature_from_oracle(
            P0,
            "Pinger",
            1,
            1,
            "{2}: Put a +1/+1 counter on this creature.",
        )
        .id();
    let theirs = s
        .add_creature_from_oracle(P1, "Their Exhauster", 2, 2, EXHAUSTER)
        .id();
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(
        has_haste(&runner, exhauster),
        "own exhaust creature has haste"
    );
    // Control: an ordinary activated ability is not an exhaust ability, and
    // the opponent's creature is not one Sala's controller controls.
    assert!(!has_haste(&runner, pinger));
    assert!(!has_haste(&runner, theirs));
}

/// Control: without Sala the exhaust creature has no haste.
#[test]
fn exhaust_creature_has_no_haste_without_sala() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let exhauster = s
        .add_creature_from_oracle(P0, "Exhauster", 2, 2, EXHAUSTER)
        .id();
    let mut runner = s.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(!has_haste(&runner, exhauster));
}

// ---------------------------------------------------------------------------
// "Discard a card, then seek a nonland card. When you discard a card this
// way, ~ deals damage equal to the discarded card's mana value to any target."
// ---------------------------------------------------------------------------

const CHOMPING_MASTASAUR: &str = "Whenever this creature enters or attacks, discard a card, then seek a nonland card. When you discard a card this way, this creature deals damage equal to the discarded card's mana value to any target.";

fn mastasaur_enters(discard_mv: Option<u32>) -> (GameRunner, Seen) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saur = s
        .add_creature_to_hand_from_oracle(P0, "Chomping Mastasaur", 5, 5, CHOMPING_MASTASAUR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    if let Some(mv) = discard_mv {
        s.add_spell_to_hand_from_oracle(P0, "Fodder", false, "Draw a card.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: mv,
            });
    }
    s.add_spell_to_library_top(P0, "Sought", false);
    let mut runner = s.build();
    cast(&mut runner, saur);
    let seen = drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    (runner, seen)
}

#[test]
fn chomping_mastasaur_deals_the_discarded_cards_mana_value() {
    let (runner, _) = mastasaur_enters(Some(4));
    assert_eq!(runner.state().players[1].life, 16);
    assert!(
        runner.state().players[0]
            .hand
            .iter()
            .any(|id| runner.state().objects[id].name == "Sought"),
        "seek happened"
    );
}

/// Control: with an empty hand nothing is discarded, so no damage; the seek
/// still happens.
#[test]
fn chomping_mastasaur_deals_nothing_without_a_discard() {
    let (runner, _) = mastasaur_enters(None);
    assert_eq!(runner.state().players[1].life, 20);
    assert!(runner.state().players[0]
        .hand
        .iter()
        .any(|id| runner.state().objects[id].name == "Sought"));
}

// ---------------------------------------------------------------------------
// "Seek a <card> and manifest it" / "… and cloak it": the found card enters
// face down.
// ---------------------------------------------------------------------------

const HAMZA: &str = "Whenever a creature you control is turned face up, it endures X, where X is that creature's toughness.\nLandfall — Whenever a land you control enters, seek a creature card and manifest it.";

fn hamza_landfall(library_has_creature: bool) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Hamza, Might of the Yathan", 5, 5, HAMZA);
    let land = s.add_land_to_hand(P0, "Forest").id();
    let found = if library_has_creature {
        s.add_creature_to_library_top(P0, "Sought Beast", 4, 4).id()
    } else {
        s.add_spell_to_library_top(P0, "Sought Spell", false).id()
    };
    let mut runner = s.build();
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("play land");
    drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    (runner, found)
}

#[test]
fn hamza_seeks_a_creature_and_manifests_it() {
    let (runner, beast) = hamza_landfall(true);
    let obj = &runner.state().objects[&beast];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert!(obj.face_down, "manifested face down");
    assert!(runner.state().players[0].hand.iter().all(|id| *id != beast));
}

/// Control: no creature card to seek, so nothing is manifested and the
/// noncreature card stays in the library.
#[test]
fn hamza_manifests_nothing_without_a_creature_to_seek() {
    let (runner, spell) = hamza_landfall(false);
    assert_eq!(zone(&runner, spell), Zone::Library);
    assert!(!runner
        .state()
        .objects
        .values()
        .any(|o| o.zone == Zone::Battlefield && o.face_down));
}

const SLEUTH_INSTRUCTOR: &str = "Disguise {1}{W}\nWhenever this creature or another permanent you control is turned face up, seek a non-Elephant creature card with mana value 3 or less and cloak it. This ability triggers only once.";

fn sleuth_turned_up(sought_mv: u32) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sleuth = s
        .add_creature_to_hand_from_oracle(P0, "Sleuth Instructor", 2, 2, SLEUTH_INSTRUCTOR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 1,
        })
        .id();
    let found = s
        .add_creature_to_library_top(P0, "Small Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: sought_mv,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, P0, &[ManaType::Colorless; 3]);
    let card_id = runner.state().objects[&sleuth].card_id;
    runner
        .act(GameAction::PlayFaceDown {
            object_id: sleuth,
            card_id,
        })
        .expect("cast face down");
    drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    assert!(runner.state().objects[&sleuth].face_down);
    give_mana(&mut runner, P0, &[ManaType::White, ManaType::Colorless]);
    runner
        .act(GameAction::TurnFaceUp {
            object_id: sleuth,
            x: 0,
        })
        .expect("turn face up");
    drive(&mut runner, TargetRef::Player(P1), |r| {
        matches!(r.state().waiting_for, WaitingFor::Priority { .. }) && r.state().stack.is_empty()
    });
    (runner, found)
}

#[test]
fn sleuth_instructor_seeks_and_cloaks_the_card() {
    let (runner, bear) = sleuth_turned_up(2);
    let obj = &runner.state().objects[&bear];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert!(obj.face_down, "cloaked face down");
}

/// Control: a mana value 4 creature is not a card the seek can find.
#[test]
fn sleuth_instructor_cloaks_nothing_above_mana_value_three() {
    let (runner, bear) = sleuth_turned_up(4);
    assert_eq!(zone(&runner, bear), Zone::Library);
}

// ---------------------------------------------------------------------------
// Coverage: the cards of this round carry no gap any more.
// ---------------------------------------------------------------------------

fn gaps(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::game::coverage::card_face_gaps(&engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    })
}

#[test]
fn round_cards_have_no_coverage_gaps() {
    for (name, keywords, oracle) in [
        (
            "Impetuous Lootmonger",
            &["First strike"][..],
            IMPETUOUS_LOOTMONGER,
        ),
        ("Axavar, Fate Thief", &["Warp"][..], AXAVAR),
        ("Paradox Kraken", &[][..], PARADOX_KRAKEN),
        (
            "Perennial Gravewarden",
            &["Menace"][..],
            PERENNIAL_GRAVEWARDEN,
        ),
        ("Rankle, Pitiless Trickster", &["Flying"][..], RANKLE),
        ("Sala, Deck Boss", &[][..], SALA),
        ("Chomping Mastasaur", &[][..], CHOMPING_MASTASAUR),
        ("Hamza, Might of the Yathan", &[][..], HAMZA),
        ("Sleuth Instructor", &["Disguise"][..], SLEUTH_INSTRUCTOR),
    ] {
        assert_eq!(
            gaps(name, keywords, &["Creature"], oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}
