//! MagicFinder coverage, lane C (mec56): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::attack_target::AttackTarget;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Elsha of the Infinite
// ---------------------------------------------------------------------------

const ELSHA_OF_THE_INFINITE: &str = "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)\nYou may look at the top card of your library any time.\nYou may cast noncreature spells from the top of your library. If you cast a spell this way, you may cast it as though it had flash.";

const GAIN_THREE: &str = "You gain 3 life.";

fn blue() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 0,
    }
}

/// Three players; P0 controls Elsha in a beginning-of-combat step, outside
/// sorcery timing. `top_is_creature` puts a creature card on top of P0's
/// library instead of the sorcery; a second copy of the sorcery waits in hand.
fn elsha_board(top_is_creature: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 56);
    s.at_phase(Phase::BeginCombat);
    s.add_creature_from_oracle(P0, "Elsha of the Infinite", 3, 3, ELSHA_OF_THE_INFINITE);
    s.add_land_to_library_top(P0, "Deep Land");
    let top = if top_is_creature {
        s.add_creature_to_library_top(P0, "Top Bear", 2, 2)
            .with_mana_cost(blue())
            .id()
    } else {
        let mut top = s.add_spell_to_library_top(P0, "Top Sorcery", false);
        top.from_oracle_text(GAIN_THREE).with_mana_cost(blue());
        top.id()
    };
    let in_hand = s
        .add_spell_to_hand_from_oracle(P0, "Hand Sorcery", false, GAIN_THREE)
        .with_mana_cost(blue())
        .id();
    s.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    let runner = s.build();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
        "{:?}",
        runner.state().waiting_for
    );
    (runner, top, in_hand)
}

fn cast(runner: &mut GameRunner, object_id: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&object_id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
}

fn resolve(runner: &mut GameRunner) {
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never emptied: {:?}", runner.state().stack);
}

/// The sorcery on top of the library is cast outside sorcery timing (as
/// though it had flash) and resolves.
#[test]
fn elsha_casts_a_sorcery_from_the_top_as_though_it_had_flash() {
    let (mut runner, top, _) = elsha_board(false);
    let life = runner.state().players[0].life;
    cast(&mut runner, top).expect("Elsha lets the top sorcery be cast at instant speed");
    resolve(&mut runner);
    assert_eq!(runner.state().players[0].life, life + 3);
    assert_ne!(runner.state().objects[&top].zone, Zone::Library);
}

/// The flash permission covers only spells cast "this way": the same
/// sorcery in hand still waits for sorcery timing, and a creature card on
/// top is not a noncreature spell at all.
#[test]
fn elsha_flash_does_not_reach_the_hand_or_creature_cards() {
    let (mut runner, _, in_hand) = elsha_board(false);
    assert!(
        cast(&mut runner, in_hand).is_err(),
        "the hand sorcery has no flash"
    );
    assert_eq!(runner.state().objects[&in_hand].zone, Zone::Hand);

    let (mut runner, top_bear, _) = elsha_board(true);
    assert!(
        cast(&mut runner, top_bear).is_err(),
        "creatures are not covered"
    );
    assert_eq!(runner.state().objects[&top_bear].zone, Zone::Library);
}

// ---------------------------------------------------------------------------
// Quintorius, Loremaster
// ---------------------------------------------------------------------------

const QUINTORIUS_LOREMASTER: &str = "Vigilance\nAt the beginning of your end step, exile target noncreature, nonland card from your graveyard. Create a 3/2 red and white Spirit creature token.\n{1}{R}{W}, {T}, Sacrifice a Spirit: Choose target card exiled with Quintorius. You may cast that card this turn without paying its mana cost. If that spell would be put into a graveyard, put it on the bottom of its owner's library instead.";

/// Answer every prompt on the way to an empty stack, aiming each target
/// choice at `target`.
fn drive_with_target(runner: &mut GameRunner, target: ObjectId) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(target)),
                    })
                    .expect("choose the target");
            }
            WaitingFor::PayCost { choices, count, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: choices.into_iter().take(count).collect(),
                    })
                    .expect("pay the cost");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the prompts never settled");
}

/// Three players; P0 controls Quintorius in its postcombat main phase with
/// an instant in the graveyard, and mana for the activation. The end step
/// trigger exiles the instant with Quintorius and makes the Spirit to
/// sacrifice. Returns the runner in the end step with P0 holding priority.
fn quintorius_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 57);
    s.at_phase(Phase::PostCombatMain);
    let quintorius = s
        .add_creature_from_oracle(P0, "Quintorius, Loremaster", 4, 5, QUINTORIUS_LOREMASTER)
        .id();
    let lost = {
        let mut card = s.add_spell_to_graveyard(P0, "Lost Lore", true);
        card.from_oracle_text(GAIN_THREE).with_mana_cost(blue());
        card.id()
    };
    let stranger = {
        let mut card = s.add_spell_to_exile(P0, "Stranger Lore", true);
        card.from_oracle_text(GAIN_THREE).with_mana_cost(blue());
        card.id()
    };
    let mut runner = s.build();
    for _ in 0..12 {
        if runner.state().phase == Phase::End {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass to the end step");
    }
    drive_with_target(&mut runner, lost);
    assert_eq!(runner.state().phase, Phase::End);
    assert_eq!(runner.state().objects[&lost].zone, Zone::Exile);
    // CR 500.5: mana empties between steps, so the activation's mana is added
    // in the end step itself.
    for color in [ManaType::Red, ManaType::White, ManaType::Red] {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            color,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    (runner, quintorius, lost, stranger)
}

fn activate_quintorius(runner: &mut GameRunner, quintorius: ObjectId, target: ObjectId) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: quintorius,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Quintorius activates");
    drive_with_target(runner, target);
}

/// CR 607.2a + CR 608.2n + CR 614.1a: the card the end step trigger exiled
/// with Quintorius becomes castable for free this turn, and the spell goes
/// to the bottom of its owner's library instead of the graveyard.
#[test]
fn quintorius_casts_the_card_it_exiled_and_bottoms_it() {
    let (mut runner, quintorius, lost, _) = quintorius_board();
    activate_quintorius(&mut runner, quintorius, lost);
    assert_eq!(runner.state().objects[&lost].zone, Zone::Exile);
    let life = runner.state().players[0].life;
    cast(&mut runner, lost).expect("the exiled card is castable this turn");
    resolve(&mut runner);
    assert_eq!(runner.state().players[0].life, life + 3);
    assert_eq!(runner.state().objects[&lost].zone, Zone::Library);
    assert_eq!(
        runner.state().players[0].library.last().copied(),
        Some(lost),
        "the spell is on the bottom of its owner's library"
    );
}

/// The permission reaches only a card exiled with Quintorius: a card that
/// merely sits in exile cannot be chosen.
#[test]
fn quintorius_cannot_choose_a_card_it_did_not_exile() {
    let (mut runner, quintorius, _, stranger) = quintorius_board();
    let result = runner.act(GameAction::ActivateAbility {
        source_id: quintorius,
        ability_index: 0,
        payment_mode: CastPaymentMode::Auto,
    });
    if result.is_ok() {
        let chosen = runner.act(GameAction::ChooseTarget {
            target: Some(TargetRef::Object(stranger)),
        });
        assert!(chosen.is_err(), "the stranger card is not a legal target");
    }
    assert!(cast(&mut runner, stranger).is_err());
    assert_eq!(runner.state().objects[&stranger].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Fisher's Talent
// ---------------------------------------------------------------------------

const FISHERS_TALENT: &str = "(Gain the next level as a sorcery to add its ability.)\nAt the beginning of your upkeep, look at the top card of your library. You may reveal it if it's a land card. Create a 1/1 blue Fish creature token if you revealed it this way. Then draw a card.\n{G}{U}: Level 2\nIf you would create a Fish token, create a 3/3 blue Shark creature token instead.\n{2}{G}{U}: Level 3\nIf you would create a Shark token, create an 8/8 blue Octopus creature token instead.";

/// Three players; P0 controls Fisher's Talent at `level` and has `top_is_land`
/// deciding the top card of the library. Runs P0's upkeep, answering the
/// reveal offer with `reveal`, and returns the names of P0's tokens and
/// whether a reveal was offered at all.
fn fishers_talent_upkeep(level: u8, top_is_land: bool, reveal: bool) -> (Vec<String>, bool, usize) {
    let mut s = GameScenario::new_n_player(3, 58);
    s.at_phase(Phase::Untap);
    // The Class subtype must be in place before the text is parsed: it is
    // what turns the "Level N" sections into level-gated abilities.
    let talent = s
        .add_creature(P0, "Fisher's Talent", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Class"])
        .from_oracle_text(FISHERS_TALENT)
        .id();
    for _ in 0..3 {
        s.add_land_to_library_top(P0, "Deep Land");
    }
    if top_is_land {
        s.add_land_to_library_top(P0, "Top Island");
    } else {
        let mut top = s.add_spell_to_library_top(P0, "Top Sorcery", false);
        top.from_oracle_text(GAIN_THREE).with_mana_cost(blue());
    }
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&talent)
        .unwrap()
        .class_level = Some(level);
    let hand = runner.state().players[0].hand.len();
    runner.advance_to_upkeep();
    let mut offered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                offered = true;
                runner
                    .act(GameAction::DecideOptionalEffect { accept: reveal })
                    .expect("answer the reveal offer");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().phase, Phase::Upkeep);
    let tokens = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.is_token)
        .map(|o| {
            format!(
                "{} {}/{}",
                o.name,
                o.power.unwrap_or(0),
                o.toughness.unwrap_or(0)
            )
        })
        .collect();
    let drawn = runner.state().players[0].hand.len() - hand;
    (tokens, offered, drawn)
}

/// CR 701.20a + CR 608.2c: at level 1 a revealed land makes one 1/1 Fish,
/// and a card is drawn either way.
#[test]
fn fishers_talent_level_one_makes_a_fish_only_for_a_revealed_land() {
    let (tokens, offered, drawn) = fishers_talent_upkeep(1, true, true);
    assert!(offered, "a land on top can be revealed");
    assert_eq!(tokens, vec!["Fish 1/1".to_string()]);
    assert_eq!(drawn, 1);

    let (tokens, _, drawn) = fishers_talent_upkeep(1, true, false);
    assert!(tokens.is_empty(), "not revealed, no Fish: {tokens:?}");
    assert_eq!(drawn, 1);

    let (tokens, _, drawn) = fishers_talent_upkeep(1, false, true);
    assert!(
        tokens.is_empty(),
        "a nonland card cannot be revealed: {tokens:?}"
    );
    assert_eq!(drawn, 1);
}

/// CR 614.1a + CR 716.2a: each level's replacement applies only from that
/// level up: level 2 turns the Fish into a 3/3 Shark, level 3 turns that
/// Shark into an 8/8 Octopus.
#[test]
fn fishers_talent_levels_two_and_three_replace_the_token() {
    let (tokens, _, _) = fishers_talent_upkeep(2, true, true);
    assert_eq!(tokens, vec!["Shark 3/3".to_string()]);
    let (tokens, _, _) = fishers_talent_upkeep(3, true, true);
    assert_eq!(tokens, vec!["Octopus 8/8".to_string()]);
}

// ---------------------------------------------------------------------------
// Kaalia of the Vast
// ---------------------------------------------------------------------------

const KAALIA_OF_THE_VAST: &str = "Flying\nWhenever Kaalia attacks an opponent, you may put an Angel, Demon, or Dragon creature card from your hand onto the battlefield tapped and attacking that opponent.";

/// Three players; P0 controls Kaalia and holds a Dragon, an Angel and a
/// non-Angel, non-Demon, non-Dragon creature card; P1 controls a planeswalker. Declares
/// Kaalia's attack on `attack`, accepts the "you may", picks the Dragon when
/// offered and records the entry destinations offered. Returns the runner
/// after combat damage begins, whether the trigger asked at all, the cards
/// offered, the destinations offered, and the ids of Kaalia, the Dragon,
/// the other creature card and P1's planeswalker.
struct KaaliaRun {
    runner: GameRunner,
    asked: bool,
    offered: Vec<ObjectId>,
    destinations: Option<Vec<AttackTarget>>,
    dragon: ObjectId,
    angel: ObjectId,
    bear: ObjectId,
}

fn kaalia_attacks(attack: impl Fn(ObjectId) -> AttackTarget) -> KaaliaRun {
    let mut sc = GameScenario::new_n_player(3, 58);
    sc.at_phase(Phase::PreCombatMain);
    let kaalia = sc
        .add_creature(P0, "Kaalia of the Vast", 2, 2)
        .from_oracle_text_with_keywords(&["Flying"], KAALIA_OF_THE_VAST)
        .id();
    let dragon = sc
        .add_creature_to_hand(P0, "Hand Dragon", 5, 5)
        .with_subtypes(vec!["Dragon"])
        .id();
    let angel = sc
        .add_creature_to_hand(P0, "Hand Angel", 4, 4)
        .with_subtypes(vec!["Angel"])
        .id();
    let bear = sc
        .add_creature_to_hand(P0, "Hand Bear", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let walker = sc
        .add_planeswalker_from_oracle(P1, "Defending Walker", "Test", 3, "+1: You gain 1 life.")
        .id();
    let mut runner = sc.build();
    let target = attack(walker);
    let mut run = KaaliaRun {
        runner: {
            runner.advance_to_combat();
            runner
        },
        asked: false,
        offered: Vec::new(),
        destinations: None,
        dragon,
        angel,
        bear,
    };
    let mut declared = false;
    for _ in 0..200 {
        let state = run.runner.state();
        if matches!(
            state.phase,
            Phase::CombatDamage | Phase::EndCombat | Phase::PostCombatMain
        ) {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                let attacks = if declared {
                    Vec::new()
                } else {
                    vec![(kaalia, target.clone())]
                };
                declared = true;
                GameAction::DeclareAttackers {
                    attacks,
                    bands: Vec::new(),
                }
            }
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                run.asked = true;
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::ChooseFromZoneChoice { cards, .. }
            | WaitingFor::RevealChoice { cards, .. }
            | WaitingFor::EffectZoneChoice { cards, .. } => {
                run.offered.extend(cards.iter().copied());
                GameAction::SelectCards {
                    cards: vec![dragon],
                }
            }
            WaitingFor::EntryAttackTargetChoice { valid_targets, .. } => {
                let first = valid_targets[0].clone();
                run.destinations = Some(valid_targets);
                GameAction::ChooseEntryAttackTarget { target: first }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        run.runner.act(action).expect("answer");
    }
    run
}

fn attack_of(
    runner: &GameRunner,
    id: ObjectId,
) -> Option<(engine::types::player::PlayerId, AttackTarget)> {
    runner
        .state()
        .combat
        .as_ref()?
        .attackers
        .iter()
        .find(|a| a.object_id == id)
        .map(|a| (a.defending_player, a.attack_target.clone()))
}

/// CR 508.4 + CR 603.2: Kaalia attacking P1 puts the Dragon (not the Bear)
/// onto the battlefield tapped and attacking P1, the opponent Kaalia
/// attacks, never P2.
#[test]
fn kaalia_puts_a_dragon_in_attacking_the_opponent_it_attacks() {
    let run = kaalia_attacks(|_| AttackTarget::Player(P1));
    assert!(run.asked, "\"you may put\" asks Kaalia's controller");
    assert!(run.offered.contains(&run.dragon), "{:?}", run.offered);
    assert!(run.offered.contains(&run.angel), "{:?}", run.offered);
    assert!(!run.offered.contains(&run.bear), "{:?}", run.offered);
    // No prompt at all means the one destination named, P1, was the only one.
    if let Some(destinations) = &run.destinations {
        assert_eq!(destinations, &vec![AttackTarget::Player(P1)]);
    }
    assert_eq!(run.runner.state().objects[&run.angel].zone, Zone::Hand);
    let dragon = &run.runner.state().objects[&run.dragon];
    assert_eq!(dragon.zone, Zone::Battlefield);
    assert!(dragon.tapped);
    assert_eq!(
        attack_of(&run.runner, run.dragon),
        Some((P1, AttackTarget::Player(P1)))
    );
}

/// CR 508.1b + CR 603.2: attacking a planeswalker is not attacking an
/// opponent, so Kaalia's ability does not trigger and the Dragon stays in
/// hand.
#[test]
fn kaalia_attacking_a_planeswalker_does_not_trigger() {
    let run = kaalia_attacks(AttackTarget::Planeswalker);
    assert!(!run.asked, "no trigger for a planeswalker attack");
    assert_eq!(run.runner.state().objects[&run.dragon].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Finale of Devastation
// ---------------------------------------------------------------------------

const FINALE_OF_DEVASTATION: &str = "Search your library and/or graveyard for a creature card with mana value X or less and put it onto the battlefield. If you search your library this way, shuffle. If X is 10 or more, creatures you control get +X/+X and gain haste until end of turn.";

/// Three players; P0 casts Finale of Devastation for X = 4 with a 4-drop on
/// top of the library and a 4-drop in the graveyard, picks search branch
/// `branch` and takes the first card offered. Returns the cards offered, the
/// creature put onto the battlefield, and whether P0 shuffled.
fn finale_of_devastation(branch: usize) -> (Vec<ObjectId>, Option<ObjectId>, bool) {
    use engine::types::events::{GameEvent, PlayerActionKind};
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Finale of Devastation", false, FINALE_OF_DEVASTATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        })
        .id();
    let in_library = sc
        .add_creature_to_library_top(P0, "Library Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let in_graveyard = sc
        .add_creature_to_graveyard(P0, "Graveyard Giant", 3, 3)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    sc.with_mana_pool(
        P0,
        (0..6)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    let mut events = runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable")
        .events;
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 4 },
            WaitingFor::ChooseOneOfBranch { .. } => GameAction::ChooseBranch { index: branch },
            WaitingFor::SearchChoice { cards, .. } => {
                offered = cards.clone();
                GameAction::SelectCards {
                    cards: vec![cards[0]],
                }
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        };
        events.extend(runner.act(action).expect("legal").events);
    }
    let entered = [in_library, in_graveyard]
        .into_iter()
        .find(|id| runner.state().objects[id].zone == Zone::Battlefield);
    let shuffled = events.iter().any(|event| {
        matches!(
            event,
            GameEvent::PlayerPerformedAction {
                player_id,
                action: PlayerActionKind::ShuffledLibrary,
                ..
            } if *player_id == P0
        )
    });
    (offered, entered, shuffled)
}

/// CR 701.23a + CR 701.24a: searching the library and graveyard finds the
/// creature in either zone, puts the chosen one onto the battlefield, and
/// the library is shuffled because it was searched.
#[test]
fn finale_of_devastation_searching_the_library_shuffles_it() {
    let (offered, entered, shuffled) = finale_of_devastation(0);
    assert_eq!(offered.len(), 2, "both zones are searched: {offered:?}");
    assert_eq!(entered, Some(offered[0]));
    assert!(shuffled, "the library was searched, so it is shuffled");
}

/// CR 701.23a: searching only the graveyard leaves the library unsearched,
/// so it is not shuffled.
#[test]
fn finale_of_devastation_searching_only_the_graveyard_does_not_shuffle() {
    let (offered, entered, shuffled) = finale_of_devastation(1);
    assert_eq!(offered.len(), 1, "only the graveyard: {offered:?}");
    assert_eq!(entered, Some(offered[0]));
    assert!(!shuffled, "the library was not searched");
}

// ---------------------------------------------------------------------------
// Chandra, Fire of Kaladesh // Chandra, Roaring Flame
// ---------------------------------------------------------------------------

const CHANDRA_ROARING_FLAME: &str = "+1: Chandra deals 2 damage to target player or planeswalker.\n\u{2212}2: Chandra deals 2 damage to target creature.\n\u{2212}7: Chandra deals 6 damage to each opponent. Each player dealt damage this way gets an emblem with \"At the beginning of your upkeep, this emblem deals 3 damage to you.\"";

/// CR 114.2 + CR 503.1a + CR 120.3a: after the \u{2212}7, the emblem each damaged
/// opponent got deals 3 damage to that player at the beginning of their own
/// upkeep: P1's upkeep costs P1 3 life and nobody else anything, and
/// Chandra's controller, who got no emblem, never takes the 3.
#[test]
fn chandra_roaring_flame_emblem_burns_its_owner_at_their_upkeep() {
    let mut sc = GameScenario::new_n_player(3, 60);
    sc.at_phase(Phase::PreCombatMain);
    let chandra = sc
        .add_planeswalker_from_oracle(
            P0,
            "Chandra, Roaring Flame",
            "Chandra",
            7,
            CHANDRA_ROARING_FLAME,
        )
        .id();
    let mut runner = sc.build();
    runner.activate(chandra, 2).resolve();
    let lives = |runner: &GameRunner| -> Vec<i32> {
        runner.state().players.iter().map(|p| p.life).collect()
    };
    assert_eq!(lives(&runner), vec![20, 14, 14]);
    runner.advance_to_upkeep();
    for _ in 0..20 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && runner.state().phase != Phase::Upkeep
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().active_player, P1);
    assert_eq!(lives(&runner), vec![20, 11, 14]);
}

// ---------------------------------------------------------------------------
// Rory Williams
// ---------------------------------------------------------------------------

const RORY_WILLIAMS: &str = "Partner with Amy Pond\nFirst strike, lifelink\nThe Last Centurion \u{2014} When you cast this spell from anywhere other than exile, exile it with three time counters on it. It gains suspend. Then investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";

/// Answer every prompt until the stack is empty with P0 holding priority,
/// accepting each optional choice and choosing nothing when a search offers
/// no card.
fn settle_accepting(runner: &mut GameRunner) {
    for _ in 0..60 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
    panic!("the stack never settled");
}

fn clues(runner: &GameRunner) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|obj| obj.zone == Zone::Battlefield && obj.name == "Clue")
        .count()
}

/// CR 601.2a + CR 603.2 + CR 702.62a: cast from hand, Rory's trigger exiles
/// it with three time counters, it gains suspend and P0 investigates. When
/// suspend later casts it from exile, the trigger does not fire again: Rory
/// resolves onto the battlefield and no second Clue appears.
#[test]
fn rory_williams_suspends_itself_only_when_not_cast_from_exile() {
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    for seat in 0..3u8 {
        sc.with_library_top(
            engine::types::player::PlayerId(seat),
            &["Plains", "Plains", "Plains", "Plains", "Plains", "Plains"],
        );
    }
    let rory = sc
        .add_creature_to_hand_from_oracle(P0, "Rory Williams", 3, 3, RORY_WILLIAMS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]),
        ],
    );
    let mut runner = sc.build();
    let card_id = runner.state().objects[&rory].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: rory,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Rory is castable from hand");
    settle_accepting(&mut runner);
    let time = |runner: &GameRunner| {
        runner.state().objects[&rory]
            .counters
            .get(&engine::types::counter::CounterType::Time)
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(runner.state().objects[&rory].zone, Zone::Exile);
    assert_eq!(time(&runner), 3);
    assert_eq!(clues(&runner), 1, "P0 investigated once");

    for _ in 0..3 {
        let state = runner.state_mut();
        state.turn_number += 3;
        state.phase = Phase::Untap;
        state.active_player = P0;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
        runner.auto_advance_to_main_phase();
        settle_accepting(&mut runner);
    }
    assert_eq!(
        runner.state().objects[&rory].zone,
        Zone::Battlefield,
        "suspend cast Rory from exile and it resolved"
    );
    assert_eq!(clues(&runner), 1, "the cast from exile did not trigger");
}

// ---------------------------------------------------------------------------
// Deathmist Raptor
// ---------------------------------------------------------------------------

const DEATHMIST_RAPTOR: &str = "Deathtouch\nWhenever a permanent you control is turned face up, you may return this card from your graveyard to the battlefield face up or face down.\nMegamorph {4}{G} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its megamorph cost and put a +1/+1 counter on it.)";

/// P0 casts a Morph {G} creature face down, turns it face up and answers
/// Deathmist Raptor's trigger with `branch` (`None` declines the "you may").
/// Returns the runner and Raptor's id.
fn deathmist_raptor_returns(branch: Option<usize>) -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 67);
    sc.at_phase(Phase::PreCombatMain);
    let raptor = sc
        .add_creature_to_graveyard(P0, "Deathmist Raptor", 3, 3)
        .from_oracle_text(DEATHMIST_RAPTOR)
        .id();
    let morph = sc
        .add_creature_to_hand_from_oracle(P0, "Morph Probe", 3, 3, "Morph {G}")
        .id();
    sc.with_mana_pool(
        P0,
        (0..4)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let card_id = runner.state().objects[&morph].card_id;
    runner
        .act(GameAction::PlayFaceDown {
            object_id: morph,
            card_id,
        })
        .expect("cast face down for {3}");
    runner.advance_until_stack_empty();
    assert!(runner.state().objects[&morph].face_down);
    runner
        .act(GameAction::TurnFaceUp {
            object_id: morph,
            x: 0,
        })
        .expect("turn the morph face up for {G}");
    let mut offered = 0;
    for _ in 0..30 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect {
                accept: branch.is_some(),
            },
            WaitingFor::ChooseOneOfBranch { branches, .. } => {
                offered = branches.len();
                GameAction::ChooseBranch {
                    index: branch.expect("the branch choice follows acceptance"),
                }
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("legal action");
    }
    if branch.is_some() {
        assert_eq!(offered, 2, "CR 608.2d: face up or face down is offered");
    }
    (runner, raptor)
}

/// CR 608.2d + CR 708.3 + CR 708.2a: when a permanent P0 controls is turned
/// face up, Deathmist Raptor may return from the graveyard face up (a 3/3
/// with deathtouch) or face down (a vanilla 2/2 that megamorph can turn up).
/// Declining leaves it in the graveyard.
#[test]
fn deathmist_raptor_returns_face_up_or_face_down() {
    let (runner, raptor) = deathmist_raptor_returns(Some(0));
    let obj = &runner.state().objects[&raptor];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert!(!obj.face_down, "the face-up branch");
    assert_eq!((obj.power, obj.toughness), (Some(3), Some(3)));

    let (runner, raptor) = deathmist_raptor_returns(Some(1));
    let obj = &runner.state().objects[&raptor];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert!(obj.face_down, "the face-down branch");
    assert_eq!((obj.power, obj.toughness), (Some(2), Some(2)));

    let (runner, raptor) = deathmist_raptor_returns(None);
    assert_eq!(runner.state().objects[&raptor].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Plagiarize — "Until end of turn, if target player would draw a card, instead
// that player skips that draw and you draw a card." (CR 614.1a + CR 611.2a:
// the resolving spell installs the replacement on the player it targets for
// the rest of the turn; CR 121.6: each of that player's draws is replaced.)
// ---------------------------------------------------------------------------

const P2: engine::types::player::PlayerId = engine::types::player::PlayerId(2);

const PLAGIARIZE: &str = "Until end of turn, if target player would draw a card, instead that player skips that draw and you draw a card.";

/// Three players, P0's main phase. P0 casts Plagiarize targeting P1, then
/// makes `drawers` draw one card each with its "{T}: Target player draws a
/// card." artifacts. Returns the hand sizes `[P0, P1, P2]` before and after
/// the draws.
fn plagiarize_then_draw(drawers: &[engine::types::player::PlayerId]) -> ([usize; 3], [usize; 3]) {
    let mut s = GameScenario::new_n_player(3, 73);
    s.at_phase(Phase::PreCombatMain);
    let plagiarize = s
        .add_spell_to_hand_from_oracle(P0, "Plagiarize", true, PLAGIARIZE)
        .with_mana_cost(blue())
        .id();
    let lenses: Vec<ObjectId> = drawers
        .iter()
        .map(|_| {
            s.add_artifact_from_oracle(P0, "Peeking Lens", "{T}: Target player draws a card.")
                .id()
        })
        .collect();
    for player in [P0, P1, P2] {
        for _ in 0..4 {
            s.add_card_to_library_top(player, "Library Card");
        }
    }
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![])],
    );
    let mut runner = s.build();
    let card_id = runner.state().objects[&plagiarize].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: plagiarize,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Plagiarize can be cast");
    choose_player_targets(&mut runner, P1);
    resolve(&mut runner);
    let hands = |runner: &GameRunner| -> [usize; 3] {
        let players = &runner.state().players;
        [
            players[0].hand.len(),
            players[1].hand.len(),
            players[2].hand.len(),
        ]
    };
    let before = hands(&runner);
    for (lens, drawer) in lenses.into_iter().zip(drawers) {
        runner
            .act(GameAction::ActivateAbility {
                source_id: lens,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("the draw ability can be activated");
        choose_player_targets(&mut runner, *drawer);
        resolve(&mut runner);
    }
    (before, hands(&runner))
}

/// Answers every pending target prompt with `player`.
fn choose_player_targets(runner: &mut GameRunner, player: engine::types::player::PlayerId) {
    while matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Player(player)),
            })
            .expect("the player is a legal target");
    }
}

/// Each draw of the targeted player is skipped and its caster draws instead;
/// another player's draw is untouched.
#[test]
fn plagiarize_steals_each_draw_of_the_targeted_player() {
    let (before, after) = plagiarize_then_draw(&[P1, P1]);
    assert_eq!(after[1], before[1], "the targeted player draws nothing");
    assert_eq!(
        after[0],
        before[0] + 2,
        "both draws go to Plagiarize's caster"
    );
    assert_eq!(after[2], before[2]);

    let (before, after) = plagiarize_then_draw(&[P2]);
    assert_eq!(
        after[2],
        before[2] + 1,
        "an untargeted player draws normally"
    );
    assert_eq!(after[0], before[0]);
}

// ---------------------------------------------------------------------------
// Disciple of Caelus Nin — "Permanents can't phase in." (CR 702.26a + CR
// 101.2: a phasing lock on every permanent; the permanents its enter trigger
// phased out stay out on their controllers' untap steps while it is on the
// battlefield.)
// ---------------------------------------------------------------------------

const DISCIPLE_OF_CAELUS_NIN: &str = "When this creature enters, starting with you, each player chooses up to five permanents they control. All permanents other than this creature that weren't chosen this way phase out.\nPermanents can't phase in.";

/// The same card without its lock line: the control for the phase-in step.
const DISCIPLE_WITHOUT_LOCK: &str = "When this creature enters, starting with you, each player chooses up to five permanents they control. All permanents other than this creature that weren't chosen this way phase out.";

struct Disciple {
    runner: GameRunner,
    my_bear: ObjectId,
    my_forest: ObjectId,
    their_bear: ObjectId,
    their_elf: ObjectId,
    far_wolf: ObjectId,
    asked: Vec<engine::types::player::PlayerId>,
}

/// Three players, P0's main phase. P0 casts the Disciple (`oracle`); P0
/// keeps its bear, P1 keeps its bear and P2 keeps nothing.
fn disciple_enters(oracle: &str) -> Disciple {
    let mut s = GameScenario::new_n_player(3, 74);
    s.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, P2] {
        for _ in 0..6 {
            s.add_card_to_library_top(player, "Library Card");
        }
    }
    let my_bear = s.add_creature(P0, "My Bear", 2, 2).id();
    let my_forest = s.add_land(P0, "My Forest").id();
    let their_bear = s.add_creature(P1, "Their Bear", 2, 2).id();
    let their_elf = s.add_creature(P1, "Their Elf", 1, 1).id();
    let far_wolf = s.add_creature(P2, "Far Wolf", 3, 3).id();
    let disciple = s
        .add_creature_to_hand_from_oracle(P0, "Disciple of Caelus Nin", 3, 4, oracle)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&disciple].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: disciple,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Disciple can be cast");
    let picks = |player: engine::types::player::PlayerId| -> Vec<TargetRef> {
        match player {
            p if p == P0 => vec![TargetRef::Object(my_bear)],
            p if p == P1 => vec![TargetRef::Object(their_bear)],
            _ => vec![],
        }
    };
    let mut asked = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection { player, .. }
            | WaitingFor::TriggerTargetSelection { player, .. }
            | WaitingFor::TargetSelection { player, .. } => {
                asked.push(player);
                runner
                    .act(GameAction::SelectTargets {
                        targets: picks(player),
                    })
                    .expect("each player chooses permanents they control");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority can be passed");
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    assert!(
        runner.state().stack.is_empty(),
        "the enter trigger resolved"
    );
    Disciple {
        runner,
        my_bear,
        my_forest,
        their_bear,
        their_elf,
        far_wolf,
        asked,
    }
}

/// Passes every window until `player`'s turn has begun and its untap step
/// has happened.
fn advance_to_main_of(runner: &mut GameRunner, player: engine::types::player::PlayerId) {
    for _ in 0..400 {
        if runner.state().active_player == player && runner.state().phase == Phase::PreCombatMain {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: Vec::new(),
                bands: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(runner.state())
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {}", other.variant_name())),
        };
        runner.act(action).expect("passing the turn");
    }
    panic!("never reached {player:?}'s main phase");
}

#[test]
fn disciple_of_caelus_nin_keeps_phased_out_permanents_out() {
    let mut d = disciple_enters(DISCIPLE_OF_CAELUS_NIN);
    assert_eq!(
        d.asked,
        vec![P0, P1, P2],
        "each player chooses, starting with P0"
    );
    let phased = |d: &Disciple, id: ObjectId| d.runner.state().objects[&id].is_phased_out();
    assert!(
        !phased(&d, d.my_bear) && !phased(&d, d.their_bear),
        "chosen ones stay"
    );
    assert!(phased(&d, d.my_forest) && phased(&d, d.their_elf) && phased(&d, d.far_wolf));

    // CR 702.26a: on P1's and P2's untap steps their permanents would phase
    // in; the Disciple's lock keeps them out.
    advance_to_main_of(&mut d.runner, P1);
    assert!(phased(&d, d.their_elf), "P1's elf can't phase in");
    advance_to_main_of(&mut d.runner, P2);
    assert!(phased(&d, d.far_wolf), "P2's wolf can't phase in");
    advance_to_main_of(&mut d.runner, P0);
    assert!(phased(&d, d.my_forest), "P0's forest can't phase in");

    // Control: without the lock line, the untap step phases them back in.
    let mut d = disciple_enters(DISCIPLE_WITHOUT_LOCK);
    assert!(phased(&d, d.their_elf));
    advance_to_main_of(&mut d.runner, P1);
    assert!(
        !phased(&d, d.their_elf),
        "P1's elf phases in on P1's untap step"
    );
}

// ---------------------------------------------------------------------------
// Cephalid Shrine
// ---------------------------------------------------------------------------

const CEPHALID_SHRINE: &str = "Whenever a player casts a spell, counter that spell unless that player pays {X}, where X is the number of cards in all graveyards with the same name as the spell.";

/// Casts `spell` for P1 and answers the Shrine's payment prompt with `pay`.
/// Returns whether P1 was asked.
fn cast_at_cephalid_shrine(runner: &mut GameRunner, spell: ObjectId, pay: bool) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the spell can be cast");
    let mut asked = false;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(player, P1, "the caster pays");
                asked = true;
                runner
                    .act(GameAction::PayUnlessCost { pay })
                    .expect("the payment prompt is answered");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return asked,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority can be passed");
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    panic!("the spell never resolved");
}

/// CR 118.12a + CR 201.2a: Cephalid Shrine taxes a spell by the number of
/// same-named cards in every graveyard; the spell itself is on the stack, so
/// it does not count. A spell no graveyard card shares a name with costs {0}.
#[test]
fn cephalid_shrine_taxes_each_spell_by_its_namesakes_in_graveyards() {
    let mut s = GameScenario::new_n_player(3, 75);
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Cephalid Shrine", CEPHALID_SHRINE);
    let free = || ManaCost::Cost {
        shards: vec![],
        generic: 0,
    };
    let echo = s
        .add_creature_to_hand(P1, "Echo", 1, 1)
        .with_mana_cost(free())
        .id();
    let second_echo = s
        .add_creature_to_hand(P1, "Echo", 1, 1)
        .with_mana_cost(free())
        .id();
    let lonely = s
        .add_creature_to_hand(P1, "Lonely", 1, 1)
        .with_mana_cost(free())
        .id();
    s.add_creature_to_graveyard(P0, "Echo", 1, 1);
    s.add_creature_to_graveyard(P2, "Echo", 1, 1);
    s.add_creature_to_graveyard(P2, "Unrelated", 1, 1);
    s.with_mana_pool(
        P1,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let pool = |r: &GameRunner| r.state().players[1].mana_pool.total();
    let zone = |r: &GameRunner, id: ObjectId| r.state().objects[&id].zone;

    // Two Echoes in the graveyards: paying {2} lets the spell resolve.
    assert!(cast_at_cephalid_shrine(&mut runner, echo, true));
    assert_eq!(zone(&runner, echo), Zone::Battlefield);
    assert_eq!(pool(&runner), 1, "X was 2");

    // Control: no graveyard card is named Lonely, so X is 0.
    cast_at_cephalid_shrine(&mut runner, lonely, true);
    assert_eq!(zone(&runner, lonely), Zone::Battlefield);
    assert_eq!(pool(&runner), 1, "X was 0");

    // Declining counters the spell.
    assert!(cast_at_cephalid_shrine(&mut runner, second_echo, false));
    assert_eq!(zone(&runner, second_echo), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Urza's Sylex — "Each player chooses six lands they control. Destroy all
// other permanents." (CR 608.2c: every player's choice joins one set, and the
// destruction spares the whole set, not only the last chooser's lands.)
// ---------------------------------------------------------------------------

const URZAS_SYLEX: &str = "{2}{W}{W}, {T}, Exile Urza's Sylex: Each player chooses six lands they control. Destroy all other permanents. Activate only as a sorcery.\nWhen Urza's Sylex is put into exile from the battlefield, you may pay {2}. If you do, search your library for a planeswalker card, reveal it, put it into your hand, then shuffle.";

#[test]
fn urzas_sylex_spares_the_lands_every_player_chose() {
    let mut s = GameScenario::new_n_player(3, 76);
    s.at_phase(Phase::PreCombatMain);
    let mut lands = std::collections::HashMap::new();
    let mut spare_land = Vec::new();
    let mut creatures = Vec::new();
    for (index, player) in [P0, P1, P2].into_iter().enumerate() {
        let kept: Vec<ObjectId> = (0..6)
            .map(|n| s.add_land(player, &format!("Land {index}-{n}")).id())
            .collect();
        lands.insert(player, kept);
        spare_land.push(s.add_land(player, &format!("Spare Land {index}")).id());
        creatures.push(s.add_creature(player, &format!("Bear {index}"), 2, 2).id());
    }
    let sylex = s
        .add_artifact_from_oracle(P0, "Urza's Sylex", URZAS_SYLEX)
        .id();
    s.with_mana_pool(
        P0,
        (0..4)
            .map(|_| ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: sylex,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Sylex can be activated");
    let mut asked = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseObjectsSelection { player, .. } => {
                asked.push(player);
                runner
                    .act(GameAction::SelectTargets {
                        targets: lands[&player]
                            .iter()
                            .map(|id| TargetRef::Object(*id))
                            .collect(),
                    })
                    .expect("each player chooses six lands they control");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority can be passed");
            }
            WaitingFor::OptionalCostChoice { .. } | WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: false })
                    .expect("the {2} search is declined");
            }
            other => panic!("unexpected prompt: {}", other.variant_name()),
        }
    }
    assert_eq!(asked, vec![P0, P1, P2], "each player chooses");
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    for player in [P0, P1, P2] {
        for land in &lands[&player] {
            assert_eq!(
                zone(*land),
                Zone::Battlefield,
                "{player:?}'s chosen land stays"
            );
        }
    }
    for id in spare_land.iter().chain(&creatures) {
        assert_eq!(
            zone(*id),
            Zone::Graveyard,
            "every other permanent is destroyed"
        );
    }
    assert_eq!(
        zone(sylex),
        Zone::Exile,
        "the Sylex exiled itself as a cost"
    );
}

// ---------------------------------------------------------------------------
// Do or Die — "Separate all creatures target player controls into two piles.
// Destroy all creatures in the pile of that player's choice. They can't be
// regenerated." (CR 700.3: you separate, the target player chooses, and the
// chosen pile is destroyed without regeneration, CR 701.19c.)
// ---------------------------------------------------------------------------

const DO_OR_DIE: &str = "Separate all creatures target player controls into two piles. Destroy all creatures in the pile of that player's choice. They can't be regenerated.";

#[test]
fn do_or_die_destroys_the_pile_the_target_player_chooses() {
    use engine::types::ability::{ReplacementDefinition, TargetFilter};
    use engine::types::game_state::PileSide;
    use engine::types::replacements::ReplacementEvent;
    let mut s = GameScenario::new_n_player(3, 77);
    s.at_phase(Phase::PreCombatMain);
    let kept = s.add_creature(P1, "Kept Bear", 2, 2).id();
    // Infrastructure: the shield a regeneration ability would create.
    let shielded = {
        let mut builder = s.add_creature(P1, "Shielded Wolf", 3, 3);
        let id = builder.id();
        builder.with_replacement_definition(
            ReplacementDefinition::new(ReplacementEvent::Destroy)
                .valid_card(TargetFilter::SelfRef)
                .description("Regenerate".to_string())
                .regeneration_shield(),
        );
        id
    };
    let lost = s.add_creature(P1, "Lost Elk", 3, 3).id();
    let mine = s.add_creature(P0, "My Bear", 2, 2).id();
    let far = s
        .add_creature(engine::types::player::PlayerId(2), "Far Wolf", 2, 2)
        .id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Do or Die", false, DO_OR_DIE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    let outcome = runner.cast(spell).target_players(&[P1]).resolve();
    match outcome.final_waiting_for() {
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            assert_eq!(*player, P0, "the caster separates");
            assert_eq!(eligible.len(), 3, "only the target player's creatures");
            assert!(!eligible.contains(&mine) && !eligible.contains(&far));
        }
        other => panic!("expected the partition, got {}", other.variant_name()),
    }
    runner
        .act(GameAction::SubmitPilePartition { pile_a: vec![kept] })
        .expect("partition accepted");
    match &runner.state().waiting_for {
        WaitingFor::SeparatePilesChoice { player, .. } => {
            assert_eq!(*player, P1, "the target player chooses")
        }
        other => panic!("expected the pile choice, got {}", other.variant_name()),
    }
    runner
        .act(GameAction::ChoosePile { pile: PileSide::B })
        .expect("pile choice accepted");
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    assert_eq!(zone(kept), Zone::Battlefield, "the other pile stays");
    assert_eq!(zone(lost), Zone::Graveyard, "the chosen pile is destroyed");
    assert_eq!(
        zone(shielded),
        Zone::Graveyard,
        "a regeneration shield does not save it"
    );
    assert_eq!(
        zone(mine),
        Zone::Battlefield,
        "control: the caster's creature"
    );
    assert_eq!(
        zone(far),
        Zone::Battlefield,
        "control: a third player's creature"
    );
}
