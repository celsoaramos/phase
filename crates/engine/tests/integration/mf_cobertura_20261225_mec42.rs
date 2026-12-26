//! Faixa C cobertura (mec42): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

/// Coverage gaps of the face assembled from the Oracle text.
fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

// --- Mimeoplasm, Revered One ---------------------------------------------------

const MIMEOPLASM: &str = "As Mimeoplasm enters, exile up to X creature cards from your graveyard. It enters with three +1/+1 counters on it for each creature card exiled this way.\n{2}: Mimeoplasm becomes a copy of target creature card exiled with it, except it's 0/0 and has this ability.";

struct MimeoBoard {
    runner: GameRunner,
    mimeoplasm: ObjectId,
    hydra: ObjectId,
    bear: ObjectId,
    rat: ObjectId,
}

/// Mimeoplasm in hand with {X}{B}{G}{U} payable for X up to 4, and three
/// creature cards in the graveyard. These tests play its enters replacement;
/// its "{2}: becomes a copy of target creature card exiled with it" ability is
/// not covered (the card stays blocked on it).
fn mimeo_board() -> MimeoBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for color in [
        ManaColor::Black,
        ManaColor::Green,
        ManaColor::Blue,
        ManaColor::White,
        ManaColor::White,
        ManaColor::White,
        ManaColor::White,
    ] {
        sc.add_basic_land(P0, color);
    }
    let mimeoplasm = sc
        .add_creature_to_hand_from_oracle(P0, "Mimeoplasm, Revered One", 0, 0, MIMEOPLASM)
        .with_subtypes(vec!["Ooze"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::X,
                ManaCostShard::Black,
                ManaCostShard::Green,
                ManaCostShard::Blue,
            ],
            generic: 0,
        })
        .id();
    let hydra = sc
        .add_creature_to_graveyard(P0, "Old Hydra", 4, 4)
        .from_oracle_text("Trample")
        .id();
    let bear = sc.add_creature_to_graveyard(P0, "Grave Bear", 2, 2).id();
    let rat = sc.add_creature_to_graveyard(P0, "Grave Rat", 1, 1).id();
    MimeoBoard {
        runner: sc.build(),
        mimeoplasm,
        hydra,
        bear,
        rat,
    }
}

/// CR 614.1c + CR 107.3m: cast for X = 2, Mimeoplasm exiles two of the three
/// creature cards as it enters and enters with three +1/+1 counters for each.
#[test]
fn mimeoplasm_exiles_up_to_x_and_enters_with_three_counters_each() {
    let MimeoBoard {
        mut runner,
        mimeoplasm,
        hydra,
        bear,
        rat,
    } = mimeo_board();
    let outcome = runner
        .cast(mimeoplasm)
        .x(2)
        .effect_zone(&[hydra, bear])
        .resolve();
    assert_eq!(outcome.zone_of(mimeoplasm), Zone::Battlefield);
    assert_eq!(outcome.zone_of(hydra), Zone::Exile);
    assert_eq!(outcome.zone_of(bear), Zone::Exile);
    assert_eq!(outcome.zone_of(rat), Zone::Graveyard);
    assert_eq!(plus_counters(&runner, mimeoplasm), 6);
}

/// Control: cast for X = 0 nothing is exiled, it enters with no counters, and
/// the 0/0 dies (CR 704.5f).
#[test]
fn mimeoplasm_for_x_zero_exiles_nothing_and_dies() {
    let MimeoBoard {
        mut runner,
        mimeoplasm,
        hydra,
        ..
    } = mimeo_board();
    let outcome = runner.cast(mimeoplasm).x(0).resolve();
    assert_eq!(outcome.zone_of(hydra), Zone::Graveyard);
    assert_eq!(outcome.zone_of(mimeoplasm), Zone::Graveyard);
}

// --- Thief of Blood ------------------------------------------------------------

const THIEF_OF_BLOOD: &str = "Flying\nAs this creature enters, remove all counters from all permanents. This creature enters with a +1/+1 counter on it for each counter removed this way.";

/// Three players; P1 has a creature with two +1/+1 counters and P2 an artifact
/// with three charge counters when `countered`. Returns the Thief's counters,
/// and the counters left on the other permanents.
fn thief_enters(countered: bool) -> (u32, u32) {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let thief = sc
        .add_creature_to_hand_from_oracle(P0, "Thief of Blood", 1, 1, THIEF_OF_BLOOD)
        .with_subtypes(vec!["Vampire"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 4,
        })
        .id();
    let bear = sc.add_creature(P1, "Countered Bear", 2, 2).id();
    let relic = sc.add_artifact_from_oracle(p2, "Charged Relic", "").id();
    if countered {
        sc.with_counter(bear, CounterType::Plus1Plus1, 2);
        sc.with_counter(relic, CounterType::Generic("charge".to_string()), 3);
    }
    let mut runner = sc.build();
    runner.cast(thief).resolve();
    let left: u32 = [bear, relic]
        .iter()
        .map(|id| runner.state().objects[id].counters.values().sum::<u32>())
        .sum();
    (plus_counters(&runner, thief), left)
}

/// CR 614.1c + CR 122.1: the Thief takes every counter on every permanent
/// as it enters — two +1/+1 and three charge counters make five +1/+1.
#[test]
fn thief_of_blood_removes_all_counters_and_enters_with_that_many() {
    assert_eq!(thief_enters(true), (5, 0));
}

/// Control: with no counters on the battlefield it enters with none.
#[test]
fn thief_of_blood_without_counters_enters_with_none() {
    assert_eq!(thief_enters(false), (0, 0));
}

#[test]
fn thief_of_blood_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Thief of Blood",
            &["Flying"],
            &["Creature"],
            &["Vampire"],
            THIEF_OF_BLOOD
        ),
        Vec::<String>::new()
    );
}

// --- Arsenal Thresher -----------------------------------------------------------

const ARSENAL_THRESHER: &str = "As this creature enters, you may reveal any number of other artifact cards from your hand. This creature enters with a +1/+1 counter on it for each card revealed this way.";

/// Arsenal Thresher in hand with {2}{W/B}{U} payable, two artifact cards and a
/// sorcery card beside it. Reveals the first `reveal` artifact cards (zero
/// declines the "you may") and returns the Thresher's +1/+1 counters.
fn thresher_enters(reveal: usize) -> u32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Blue,
        ManaColor::Blue,
    ] {
        sc.add_basic_land(P0, color);
    }
    let thresher = sc
        .add_creature_to_hand_from_oracle(P0, "Arsenal Thresher", 2, 2, ARSENAL_THRESHER)
        .as_artifact_creature()
        .with_subtypes(vec!["Construct"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::WhiteBlack, ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let relic = sc
        .add_artifact_to_hand_from_oracle(P0, "Hand Relic", "")
        .id();
    let idol = sc
        .add_artifact_to_hand_from_oracle(P0, "Hand Idol", "")
        .id();
    sc.add_spell_to_hand_from_oracle(P0, "Hand Sorcery", false, "Draw a card.");
    let mut runner = sc.build();
    if reveal == 0 {
        runner.cast(thresher).decline_optional().resolve();
    } else {
        runner.cast(thresher).accept_optional().resolve();
        // CR 614.12a: the reveal is chosen as it enters.
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::RevealChoice { .. }
        ));
        let revealed = [relic, idol][..reveal].to_vec();
        runner
            .act(GameAction::SelectCards { cards: revealed })
            .expect("reveal choice accepted");
    }
    assert_eq!(runner.state().objects[&thresher].zone, Zone::Battlefield);
    assert_eq!(
        runner.state().objects[&relic].zone,
        Zone::Hand,
        "revealed, not moved"
    );
    plus_counters(&runner, thresher)
}

/// CR 614.1c + CR 614.12a + CR 701.20a: revealing both artifact cards as it
/// enters makes it enter with two +1/+1 counters; revealing one, with one.
#[test]
fn arsenal_thresher_enters_with_a_counter_per_revealed_artifact() {
    assert_eq!(thresher_enters(2), 2);
    assert_eq!(thresher_enters(1), 1);
}

/// Control: declining the reveal leaves it without counters.
#[test]
fn arsenal_thresher_declining_the_reveal_enters_without_counters() {
    assert_eq!(thresher_enters(0), 0);
}

#[test]
fn arsenal_thresher_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Arsenal Thresher",
            &[],
            &["Artifact", "Creature"],
            &["Construct"],
            ARSENAL_THRESHER
        ),
        Vec::<String>::new()
    );
}

// --- Djinn of Infinite Deceits --------------------------------------------------

const DJINN: &str = "Flying\n{T}: Exchange control of two target nonlegendary creatures. You can't activate this ability during combat.";

/// The Djinn and a bear for P0, a wolf for P1, at `phase` with P0 holding
/// priority.
fn djinn_board(phase: Phase) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(phase);
    let djinn = sc
        .add_creature_from_oracle(P0, "Djinn of Infinite Deceits", 2, 7, DJINN)
        .with_subtypes(vec!["Djinn"])
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let wolf = sc.add_creature(P1, "Wolf", 3, 3).id();
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    (runner, djinn, bear, wolf)
}

fn djinn_activation_offered(runner: &GameRunner, djinn: ObjectId) -> bool {
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|action| {
            matches!(action, GameAction::ActivateAbility { source_id, .. } if *source_id == djinn)
        })
}

/// CR 701.12a: outside combat the Djinn exchanges control of the two targets.
#[test]
fn djinn_of_infinite_deceits_exchanges_control_outside_combat() {
    let (mut runner, djinn, bear, wolf) = djinn_board(Phase::PreCombatMain);
    assert!(djinn_activation_offered(&runner, djinn));
    runner
        .activate(djinn, 0)
        .target_objects(&[bear, wolf])
        .resolve();
    assert_eq!(runner.state().objects[&bear].controller, P1);
    assert_eq!(runner.state().objects[&wolf].controller, P0);
}

/// CR 602.5 + CR 506.1: during combat the ability can't be activated.
#[test]
fn djinn_of_infinite_deceits_cant_be_activated_during_combat() {
    for phase in [
        Phase::BeginCombat,
        Phase::DeclareAttackers,
        Phase::EndCombat,
    ] {
        let (runner, djinn, _, _) = djinn_board(phase);
        assert!(!djinn_activation_offered(&runner, djinn), "{phase:?}");
    }
}

#[test]
fn djinn_of_infinite_deceits_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Djinn of Infinite Deceits",
            &["Flying"],
            &["Creature"],
            &["Djinn"],
            DJINN
        ),
        Vec::<String>::new()
    );
}

const SKYWAY_ROBBER: &str = "Flying\nEscape—{3}{U}, Exile five other cards from your graveyard. (You may cast this card from your graveyard for its escape cost.)\nThis creature escapes with \"Whenever this creature deals combat damage to a player, you may cast an artifact, instant, or sorcery spell from among cards exiled with this creature without paying its mana cost.\"";

fn skyway_robber_cost() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 3,
    }
}

/// Skyway Robber on the battlefield, cast with escape (`escape`) or from hand,
/// plus the sorcery that escape's cost exiled (or that stayed in the graveyard).
fn skyway_robber_attacks(escape: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    for i in 0..3 {
        sc.add_creature_to_library_top(P0, &format!("Library Card {i}"), 1, 1);
    }
    let robber = if escape {
        sc.add_creature_to_graveyard(P0, "Skyway Robber", 3, 3)
            .with_subtypes(vec!["Bird", "Rogue"])
            .with_mana_cost(skyway_robber_cost())
            .from_oracle_text(SKYWAY_ROBBER)
            .id()
    } else {
        sc.add_creature_to_hand_from_oracle(P0, "Skyway Robber", 3, 3, SKYWAY_ROBBER)
            .with_subtypes(vec!["Bird", "Rogue"])
            .with_mana_cost(skyway_robber_cost())
            .id()
    };
    let divination = sc
        .add_spell_to_graveyard(P0, "Divination", false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 2,
        })
        .from_oracle_text("Draw two cards.")
        .id();
    let mut filler = vec![divination];
    for i in 0..4 {
        filler.push(
            sc.add_creature_to_graveyard(P0, &format!("Graveyard Card {i}"), 1, 1)
                .id(),
        );
    }
    let mut runner = sc.build();
    let card_id = runner.state().objects[&robber].card_id;
    let mut waiting = runner
        .act(GameAction::CastSpell {
            object_id: robber,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("cast Skyway Robber")
        .waiting_for;
    for _ in 0..10 {
        match waiting {
            WaitingFor::PayCost { .. } => {
                waiting = runner
                    .act(GameAction::SelectCards {
                        cards: filler.clone(),
                    })
                    .expect("exile five other cards")
                    .waiting_for;
            }
            WaitingFor::ManaPayment { .. } | WaitingFor::Priority { .. } => {
                if runner.state().objects[&robber].zone == Zone::Battlefield {
                    break;
                }
                waiting = runner
                    .act(GameAction::PassPriority)
                    .expect("pay and resolve")
                    .waiting_for;
            }
            other => panic!("unexpected prompt while casting: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&robber].zone, Zone::Battlefield);
    let expected_zone = if escape { Zone::Exile } else { Zone::Graveyard };
    assert_eq!(runner.state().objects[&divination].zone, expected_zone);
    {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&robber).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(robber, engine::game::combat::AttackTarget::Player(P1))])
        .expect("Skyway Robber attacks");
    (runner, robber, divination)
}

/// Pass through combat to the postcombat main phase, accepting Skyway
/// Robber's optional cast and picking the offered card (`offered` records it).
fn resolve_skyway_combat(runner: &mut GameRunner, divination: ObjectId, offered: &mut bool) {
    for _ in 0..40 {
        if runner.state().phase == Phase::PostCombatMain && runner.state().stack.is_empty() {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::CastOffer {
                kind: engine::types::game_state::CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => {
                assert_eq!(
                    candidates,
                    vec![divination],
                    "only the escape-exiled sorcery"
                );
                *offered = true;
                GameAction::FreeCastWindowChoice {
                    selection: Some(divination),
                }
            }
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt in combat: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    panic!("combat never reached the postcombat main phase");
}

/// CR 702.138d + CR 607.2q: an escaped Skyway Robber has the quoted trigger,
/// and "cards exiled with this creature" are the cards its escape cost
/// exiled: after combat damage P0 casts Divination from among them for free.
#[test]
fn skyway_robber_escaped_casts_an_escape_exiled_sorcery_for_free() {
    let (mut runner, _robber, divination) = skyway_robber_attacks(true);
    let hand_before = runner.state().players[0].hand.len();
    let mut cast = false;
    resolve_skyway_combat(&mut runner, divination, &mut cast);
    assert!(cast, "the trigger offered Divination");
    assert_eq!(runner.state().objects[&divination].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[1].life, 17);
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 2);
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        0,
        "Divination cost no mana"
    );
}

/// CR 702.138b: a Skyway Robber cast from hand didn't escape, so it lacks the
/// quoted trigger: combat damage casts nothing.
#[test]
fn skyway_robber_cast_from_hand_has_no_combat_damage_trigger() {
    let (mut runner, _robber, divination) = skyway_robber_attacks(false);
    let hand_before = runner.state().players[0].hand.len();
    let mut offered = false;
    resolve_skyway_combat(&mut runner, divination, &mut offered);
    assert!(!offered, "a hard-cast Skyway Robber has no trigger");
    assert_eq!(runner.state().players[1].life, 17);
    assert_eq!(runner.state().objects[&divination].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].hand.len(), hand_before);
}

#[test]
fn skyway_robber_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Skyway Robber",
        &["Flying", "Escape"],
        &["Creature"],
        &["Bird", "Rogue"],
        SKYWAY_ROBBER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Everlasting Torment / Phyrexian Unlife -------------------------------------

const EVERLASTING_TORMENT: &str = "Players can't gain life.\nDamage can't be prevented.\nAll damage is dealt as though its source had wither. (A source with wither deals damage to creatures in the form of -1/-1 counters.)";

const LEYLINE_OF_PUNISHMENT: &str = "If this card is in your opening hand, you may begin the game with it on the battlefield.\nPlayers can't gain life.\nDamage can't be prevented.";

const PHYREXIAN_UNLIFE: &str = "You don't lose the game for having 0 or less life.\nAs long as you have 0 or less life, all damage is dealt to you as though its source had infect. (Damage is dealt to you in the form of poison counters.)";

const SUNSPINE_LYNX: &str = "Players can't gain life.\nDamage can't be prevented.\nWhen this creature enters, it deals damage to each player equal to the number of nonbasic lands that player controls.";

const TORMENT_BOLT: &str = "Torment Bolt deals 2 damage to any target.";

struct TormentBoard {
    runner: GameRunner,
    bolt: ObjectId,
    gain: ObjectId,
    bear: ObjectId,
}

/// Three players. P0 holds a two-damage instant and a three-life sorcery with
/// mana for both; P1 controls a 3/3 bear; P2 controls "Prevent all damage that
/// would be dealt to you." P0 controls `enchantment` (printed Oracle) if any.
fn torment_board(enchantment: Option<(&str, &str)>) -> TormentBoard {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
        sc.add_basic_land(P0, ManaColor::White);
    }
    if let Some((name, oracle)) = enchantment {
        sc.add_enchantment_from_oracle(P0, name, oracle);
    }
    let bolt = sc
        .add_spell_to_hand_from_oracle(P0, "Torment Bolt", true, TORMENT_BOLT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let gain = sc
        .add_spell_to_hand_from_oracle(P0, "Torment Balm", false, "You gain 3 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let bear = sc.add_creature(P1, "Bear", 3, 3).id();
    sc.add_enchantment_from_oracle(
        p2,
        "Personal Ward",
        "Prevent all damage that would be dealt to you.",
    );
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    TormentBoard {
        runner,
        bolt,
        gain,
        bear,
    }
}

fn minus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Minus1Minus1)
        .copied()
        .unwrap_or(0)
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn poison(runner: &GameRunner, player: PlayerId) -> u32 {
    runner.state().players[player.0 as usize].poison_counters
}

const TORMENT: Option<(&str, &str)> = Some(("Everlasting Torment", EVERLASTING_TORMENT));

/// CR 120.3d + CR 702.80a: under Everlasting Torment the bolt's damage to the
/// bear is two -1/-1 counters and no marked damage, though the bolt has no
/// wither.
#[test]
fn everlasting_torment_deals_damage_to_creatures_as_minus_counters() {
    let mut board = torment_board(TORMENT);
    board
        .runner
        .cast(board.bolt)
        .target_objects(&[board.bear])
        .resolve();
    let bear = &board.runner.state().objects[&board.bear];
    assert_eq!(bear.damage_marked, 0);
    assert_eq!(minus_counters(&board.runner, board.bear), 2);
}

/// Control: without it the bolt marks two damage and puts no counters.
#[test]
fn without_everlasting_torment_damage_is_marked_on_the_creature() {
    let mut board = torment_board(None);
    board
        .runner
        .cast(board.bolt)
        .target_objects(&[board.bear])
        .resolve();
    let bear = &board.runner.state().objects[&board.bear];
    assert_eq!(bear.damage_marked, 2);
    assert_eq!(minus_counters(&board.runner, board.bear), 0);
}

/// CR 615.12: under Everlasting Torment P2's prevention shield prevents none of
/// the bolt; damage to a player is still life loss (wither acts on creatures
/// only, CR 120.3a). Control: without it the shield prevents all of it.
#[test]
fn everlasting_torment_makes_damage_unpreventable() {
    let p2 = PlayerId(2);
    for (enchantment, expected) in [(TORMENT, 18), (None, 20)] {
        let mut board = torment_board(enchantment);
        board.runner.cast(board.bolt).target_player(p2).resolve();
        assert_eq!(life(&board.runner, p2), expected, "{enchantment:?}");
        assert_eq!(poison(&board.runner, p2), 0);
    }
}

/// CR 119.7: players can't gain life under Everlasting Torment. Control:
/// without it the sorcery gains three.
#[test]
fn everlasting_torment_players_cant_gain_life() {
    for (enchantment, expected) in [(TORMENT, 20), (None, 23)] {
        let mut board = torment_board(enchantment);
        board.runner.cast(board.gain).resolve();
        assert_eq!(life(&board.runner, P0), expected, "{enchantment:?}");
    }
}

/// CR 615.12 + CR 604.1: Leyline of Punishment's printed "Damage can't be
/// prevented." is a static of the permanent, not an until-end-of-turn effect:
/// it still applies on a later turn.
#[test]
fn leyline_of_punishment_damage_cant_be_prevented_on_any_turn() {
    let p2 = PlayerId(2);
    let mut board = torment_board(Some(("Leyline of Punishment", LEYLINE_OF_PUNISHMENT)));
    board.runner.state_mut().turn_number += 3;
    board.runner.cast(board.bolt).target_player(p2).resolve();
    assert_eq!(life(&board.runner, p2), 18);
    // Damage to a creature is marked normally: the Leyline gives no wither.
    let mut board = torment_board(Some(("Leyline of Punishment", LEYLINE_OF_PUNISHMENT)));
    board
        .runner
        .cast(board.bolt)
        .target_objects(&[board.bear])
        .resolve();
    assert_eq!(board.runner.state().objects[&board.bear].damage_marked, 2);
}

/// CR 120.3b + CR 702.90b: at 0 life, damage dealt to Phyrexian Unlife's
/// controller is poison counters and costs no life; damage to the bear is
/// marked as usual (the static names only "you"). Control: above 0 life the
/// damage is ordinary life loss.
#[test]
fn phyrexian_unlife_turns_damage_to_you_into_poison_at_zero_life() {
    for (start, life_after, poison_after) in [(0, 0, 2), (5, 3, 0)] {
        let mut board = torment_board(Some(("Phyrexian Unlife", PHYREXIAN_UNLIFE)));
        board.runner.state_mut().players[0].life = start;
        board.runner.cast(board.bolt).target_player(P0).resolve();
        assert_eq!(life(&board.runner, P0), life_after, "start {start}");
        assert_eq!(poison(&board.runner, P0), poison_after, "start {start}");
        assert!(
            !board.runner.state().players[0].is_eliminated,
            "start {start}"
        );
    }
}

#[test]
fn damage_rule_modifying_enchantments_have_no_coverage_gap() {
    for (name, oracle) in [
        ("Everlasting Torment", EVERLASTING_TORMENT),
        ("Leyline of Punishment", LEYLINE_OF_PUNISHMENT),
        ("Phyrexian Unlife", PHYREXIAN_UNLIFE),
    ] {
        assert_eq!(
            gaps_with_subtypes(name, &[], &["Enchantment"], &[], oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
    assert_eq!(
        gaps_with_subtypes(
            "Sunspine Lynx",
            &[],
            &["Creature"],
            &["Elemental", "Cat"],
            SUNSPINE_LYNX
        ),
        Vec::<String>::new()
    );
}

// --- Ixidron --------------------------------------------------------------------

const IXIDRON: &str = "As this creature enters, turn all other nontoken creatures face down. (They're 2/2 creatures.)\nIxidron's power and toughness are each equal to the number of face-down creatures on the battlefield.";

const ENTRY_WATCHER: &str = "Whenever another creature enters, you gain 1 life.";

struct IxidronBoard {
    runner: GameRunner,
    ixidron: ObjectId,
    nontoken: Vec<ObjectId>,
    token: ObjectId,
}

/// Three players: P0 casts Ixidron beside its own 1/1, P1 has a 3/3 that gains
/// life whenever another creature enters, P2 a 4/4 flier and a token. With
/// `with_nontoken` false, the token is the only other creature.
fn ixidron_board(with_nontoken: bool) -> IxidronBoard {
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 17);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    let ixidron = sc
        .add_creature_to_hand_from_oracle(P0, "Ixidron", 0, 0, IXIDRON)
        .with_subtypes(vec!["Illusion"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 3,
        })
        .id();
    let mut nontoken = Vec::new();
    if with_nontoken {
        nontoken.push(sc.add_creature(P0, "Own Elf", 1, 1).id());
        nontoken.push(
            sc.add_creature_from_oracle(P1, "Entry Watcher", 3, 3, ENTRY_WATCHER)
                .id(),
        );
        nontoken.push(
            sc.add_creature(p2, "Sky Flier", 4, 4)
                .with_keyword(Keyword::Flying)
                .id(),
        );
    }
    let token = sc.add_creature(p2, "Spirit Token", 1, 1).id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    runner.cast(ixidron).resolve();
    IxidronBoard {
        runner,
        ixidron,
        nontoken,
        token,
    }
}

/// CR 708.2a + CR 614.1c: as Ixidron enters, every other nontoken creature
/// (its controller's and the opponents') becomes a face-down 2/2 with no
/// abilities; the token stays face up. Ixidron counts the three face-down
/// creatures. The watcher was face down before Ixidron entered, so its "another
/// creature enters" ability never triggers (Ixidron ruling).
#[test]
fn ixidron_turns_other_nontoken_creatures_face_down_as_it_enters() {
    let board = ixidron_board(true);
    let state = board.runner.state();
    for id in &board.nontoken {
        let obj = &state.objects[id];
        assert!(obj.face_down, "{} must be face down", obj.name);
        assert_eq!(
            (obj.power, obj.toughness),
            (Some(2), Some(2)),
            "{}",
            obj.name
        );
        assert!(!obj.has_keyword(&Keyword::Flying), "{}", obj.name);
    }
    let token = &state.objects[&board.token];
    assert!(!token.face_down, "a token is not turned face down");
    let ixidron = &state.objects[&board.ixidron];
    assert_eq!(ixidron.zone, Zone::Battlefield);
    assert!(!ixidron.face_down, "Ixidron itself stays face up");
    assert_eq!((ixidron.power, ixidron.toughness), (Some(3), Some(3)));
    assert_eq!(
        state.players[1].life, 20,
        "the face-down watcher never triggers"
    );
}

/// Control: with only a token beside it, nothing is turned face down, so
/// Ixidron is 0/0 and dies (CR 704.5f).
#[test]
fn ixidron_beside_only_a_token_turns_nothing_and_dies() {
    let board = ixidron_board(false);
    let state = board.runner.state();
    assert!(!state.objects[&board.token].face_down);
    assert_eq!(state.objects[&board.ixidron].zone, Zone::Graveyard);
}

#[test]
fn ixidron_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes("Ixidron", &[], &["Creature"], &["Illusion"], IXIDRON),
        Vec::<String>::new()
    );
}

const PHYLACTERY_LICH: &str = "Indestructible\nAs this creature enters, put a phylactery counter on an artifact you control.\nWhen you control no permanents with phylactery counters on them, sacrifice this creature.";

fn phylactery_count(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Generic("phylactery".to_string()))
        .copied()
        .unwrap_or(0)
}

/// Phylactery Lich ({B}{B}{B}, 5/5 Zombie) cast with three players. P0's
/// artifacts are given by `own_artifacts`; P1 has an artifact of its own,
/// which "an artifact you control" never reaches.
fn phylactery_board(own_artifacts: usize) -> (GameRunner, ObjectId, Vec<ObjectId>, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let lich = sc
        .add_creature_to_hand_from_oracle(P0, "Phylactery Lich", 5, 5, PHYLACTERY_LICH)
        .with_subtypes(vec!["Zombie"])
        .with_keyword(Keyword::Indestructible)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Black,
                ManaCostShard::Black,
                ManaCostShard::Black,
            ],
            generic: 0,
        })
        .id();
    let own: Vec<ObjectId> = (0..own_artifacts)
        .map(|i| {
            sc.add_artifact_from_oracle(P0, &format!("Own Relic {i}"), "")
                .id()
        })
        .collect();
    let theirs = sc.add_artifact_from_oracle(P1, "Their Relic", "").id();
    let runner = sc.build();
    (runner, lich, own, theirs)
}

/// CR 122.1 + CR 614.12: as the Lich enters, its controller puts a phylactery
/// counter on one artifact they control — never an opponent's — and the Lich
/// stays while a permanent with a phylactery counter remains.
#[test]
fn phylactery_lich_puts_a_phylactery_counter_on_an_artifact_you_control() {
    let (mut runner, lich, own, theirs) = phylactery_board(2);
    runner.cast(lich).resolve();
    let WaitingFor::ChooseFromZoneChoice {
        player,
        cards,
        count,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the artifact choice, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P0);
    assert_eq!(count, 1);
    let mut offered = cards.clone();
    offered.sort();
    assert_eq!(offered, own, "only the artifacts P0 controls are offered");
    runner
        .act(GameAction::SelectCards {
            cards: vec![own[1]],
        })
        .expect("choose the second relic");
    let state = runner.state();
    assert_eq!(state.objects[&lich].zone, Zone::Battlefield);
    assert_eq!(phylactery_count(&runner, own[1]), 1);
    assert_eq!(phylactery_count(&runner, own[0]), 0);
    assert_eq!(phylactery_count(&runner, theirs), 0);
    assert_eq!(phylactery_count(&runner, lich), 0);
    assert!(
        state.stack.is_empty(),
        "with a phylactery permanent the sacrifice trigger never fires"
    );
}

/// Control: with no artifact to put the counter on, the Lich controls no
/// permanent with a phylactery counter and is sacrificed (indestructible does
/// not stop a sacrifice, CR 701.21a).
#[test]
fn phylactery_lich_without_an_artifact_is_sacrificed() {
    let (mut runner, lich, _own, theirs) = phylactery_board(0);
    runner.cast(lich).resolve();
    let state = runner.state();
    assert_eq!(state.objects[&lich].zone, Zone::Graveyard);
    assert_eq!(phylactery_count(&runner, theirs), 0);
}

#[test]
fn phylactery_lich_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Phylactery Lich",
            &["Indestructible"],
            &["Creature"],
            &["Zombie"],
            PHYLACTERY_LICH
        ),
        Vec::<String>::new()
    );
}

const HOT_PURSUIT: &str = "When this enchantment enters, suspect target creature an opponent controls. As long as this enchantment remains on the battlefield, that creature is also goaded. (A suspected creature has menace and can't block. A goaded creature attacks each combat if able and attacks a player other than you if able.)\nAt the beginning of combat on your turn, if two or more players have lost the game, gain control of all goaded and/or suspected creatures until end of turn. Untap them. They gain haste until end of turn.";

/// Answers the prompts of a resolving chain: each object target is taken from
/// `wants` in order; priority is passed until the stack is empty.
fn drive_with_targets(runner: &mut GameRunner, wants: &[ObjectId]) {
    use engine::types::ability::TargetRef;
    let mut wants = wants.iter().map(|id| TargetRef::Object(*id));
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: wants.next(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    panic!("the chain did not settle");
}

/// CR 701.15b: whether the creature matches "goaded creature" — the same
/// filter Hot Pursuit's combat trigger reads.
fn is_goaded_by_static(runner: &GameRunner, id: ObjectId) -> bool {
    use engine::game::filter::{matches_target_filter, FilterContext};
    use engine::types::ability::{FilterProp, TargetFilter, TypedFilter};
    let goaded = TargetFilter::Typed(TypedFilter::creature().properties(vec![FilterProp::Goaded]));
    matches_target_filter(runner.state(), id, &goaded, &FilterContext::neutral())
}

/// CR 701.60a + CR 701.15a + CR 611.2b: Hot Pursuit enters in a four-player
/// game: the chosen opposing creature is suspected and, while the enchantment
/// remains on the battlefield, also goaded; another opponent's creature is
/// untouched. Once the enchantment leaves, the goad ends and the suspicion
/// stays (CR 701.60a: until it leaves the battlefield).
#[test]
fn hot_pursuit_suspects_and_goads_the_target_while_it_remains() {
    let mut sc = GameScenario::new_n_player(4, 29);
    sc.at_phase(Phase::PreCombatMain);
    let pursuit = sc
        .add_enchantment_to_hand_from_oracle(P0, "Hot Pursuit", HOT_PURSUIT)
        .id();
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let wolf = sc.add_creature(PlayerId(2), "Wolf", 3, 3).id();
    let mut runner = sc.build();
    runner
        .cast(pursuit)
        .free_cast()
        .target_object(bear)
        .resolve();
    drive_with_targets(&mut runner, &[]);
    let state = runner.state();
    assert_eq!(state.objects[&pursuit].zone, Zone::Battlefield);
    assert!(state.objects[&bear].is_suspected);
    assert!(state.objects[&bear].has_keyword(&Keyword::Menace));
    assert!(
        is_goaded_by_static(&runner, bear),
        "goaded while it remains: {:?}",
        runner.state().transient_continuous_effects
    );
    assert!(!state.objects[&wolf].is_suspected);
    assert!(!is_goaded_by_static(&runner, wolf));

    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), pursuit, Zone::Graveyard, &mut events);
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(!is_goaded_by_static(&runner, bear), "the goad ends with it");
    assert!(runner.state().objects[&bear].is_suspected);
}

/// Four players; P1 controls a suspected Bear, a Wolf goaded by P0 and a plain
/// Ox, all tapped. `lost` players are eliminated before P0's combat.
fn hot_pursuit_combat(lost: &[PlayerId]) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(4, 31);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Hot Pursuit", HOT_PURSUIT);
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let wolf = sc.add_creature(P1, "Wolf", 3, 3).id();
    let ox = sc.add_creature(P1, "Ox", 2, 4).id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&bear).unwrap().is_suspected = true;
        state.objects.get_mut(&wolf).unwrap().goaded_by.insert(P0);
        for id in [bear, wolf, ox] {
            state.objects.get_mut(&id).unwrap().tapped = true;
        }
        let mut events = Vec::new();
        for player in lost {
            engine::game::elimination::eliminate_player(
                state,
                *player,
                engine::types::events::LossReason::Conceded,
                &mut events,
            );
        }
    }
    runner.advance_to_phase(Phase::BeginCombat);
    drive_with_targets(&mut runner, &[]);
    (runner, bear, wolf, ox)
}

/// CR 104.3 + CR 613.1b: with two players out of the game, at P0's beginning
/// of combat P0 gains control of every goaded or suspected creature, untaps
/// them and gives them haste; a creature that is neither stays put and tapped.
#[test]
fn hot_pursuit_takes_goaded_and_suspected_creatures_once_two_players_lost() {
    let (runner, bear, wolf, ox) = hot_pursuit_combat(&[PlayerId(2), PlayerId(3)]);
    let state = runner.state();
    for id in [bear, wolf] {
        let obj = &state.objects[&id];
        assert_eq!(obj.controller, P0, "{}", obj.name);
        assert!(!obj.tapped, "{} untapped", obj.name);
        assert!(obj.has_keyword(&Keyword::Haste), "{} has haste", obj.name);
    }
    let ox = &state.objects[&ox];
    assert_eq!(ox.controller, P1);
    assert!(ox.tapped);
}

/// Control: with only one player out, the combat trigger does nothing.
#[test]
fn hot_pursuit_with_one_player_lost_takes_nothing() {
    let (runner, bear, wolf, _ox) = hot_pursuit_combat(&[PlayerId(3)]);
    let state = runner.state();
    for id in [bear, wolf] {
        assert_eq!(state.objects[&id].controller, P1);
        assert!(state.objects[&id].tapped);
    }
}

#[test]
fn hot_pursuit_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes("Hot Pursuit", &[], &["Enchantment"], &[], HOT_PURSUIT),
        Vec::<String>::new()
    );
}

/// CR 508.1c + CR 508.5: the attack restriction reads the defending player of
/// each proposed attack (played in `mf_cobertura_20261220_mec9`); the coverage
/// report now agrees.
#[test]
fn chained_throatseeker_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Chained Throatseeker",
            &["Infect"],
            &["Creature"],
            &["Phyrexian", "Horror"],
            "Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)\nThis creature can't attack unless defending player is poisoned."
        ),
        Vec::<String>::new()
    );
}

const PRECIPITOUS_DROP: &str = "Enchant creature\nWhen this Aura enters, venture into the dungeon. (Enter the first room or advance to the next room.)\nEnchanted creature gets -2/-2. It gets -5/-5 instead as long as you've completed a dungeon.";

/// P0 casts Precipitous Drop on P1's 7/7 and answers every venture prompt;
/// then `completer` (if any) has completed a dungeon. Returns the 7/7's P/T.
fn precipitous_drop_pt(completer: Option<PlayerId>) -> (i32, i32) {
    use engine::game::dungeon::{DungeonId, DungeonProgress};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let drop = sc
        .add_enchantment_to_hand_from_oracle(P0, "Precipitous Drop", PRECIPITOUS_DROP)
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant", "Venture into the dungeon"], PRECIPITOUS_DROP)
        .id();
    let host = sc.add_creature(P1, "Big Target", 7, 7).id();
    let mut runner = sc.build();
    runner.cast(drop).free_cast().target_object(host).resolve();
    for _ in 0..30 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("a legal answer"),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(runner.state().objects[&drop].zone, Zone::Battlefield);
    assert!(
        runner.state().dungeon_progress[&P0]
            .current_dungeon
            .is_some(),
        "the enter trigger ventured into the dungeon"
    );
    if let Some(player) = completer {
        let mut progress = DungeonProgress::default();
        progress.completed.insert(DungeonId::LostMineOfPhandelver);
        runner.state_mut().dungeon_progress.insert(player, progress);
    }
    let state = runner.state_mut();
    state.layers_dirty.mark_full();
    engine::game::layers::flush_layers(state);
    assert!(runner.state().objects[&drop].attached_to.is_some());
    let host = &runner.state().objects[&host];
    (host.power.unwrap(), host.toughness.unwrap())
}

/// CR 613.4c + CR 611.3a: the Aura gives -2/-2, or -5/-5 instead (not both)
/// once its controller has completed a dungeon (CR 309.7).
#[test]
fn precipitous_drop_gives_minus_five_instead_once_you_completed_a_dungeon() {
    assert_eq!(precipitous_drop_pt(None), (5, 5));
    assert_eq!(precipitous_drop_pt(Some(P0)), (2, 2));
}

/// Control: an opponent's completed dungeon is not "you've completed".
#[test]
fn precipitous_drop_ignores_an_opponents_completed_dungeon() {
    assert_eq!(precipitous_drop_pt(Some(P1)), (5, 5));
}

#[test]
fn precipitous_drop_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Precipitous Drop",
            &["Enchant", "Venture into the dungeon"],
            &["Enchantment"],
            &["Aura"],
            PRECIPITOUS_DROP
        ),
        Vec::<String>::new()
    );
}
