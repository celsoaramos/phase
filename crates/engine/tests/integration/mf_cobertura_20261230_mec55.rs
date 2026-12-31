//! MagicFinder coverage, lane C (mec55): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table where the text names a player.

use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, ChosenAttribute, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Bounty of Skemfar
// ---------------------------------------------------------------------------

const BOUNTY_OF_SKEMFAR: &str = "Reveal the top six cards of your library. You may put up to one land card from among them onto the battlefield tapped and up to one Elf card from among them into your hand. Put the rest on the bottom of your library in a random order.";

struct BountyBoard {
    runner: GameRunner,
    land: ObjectId,
    elf: ObjectId,
    bear: ObjectId,
    revealed: Vec<ObjectId>,
}

/// Three players, P0's main phase. The top six of P0's library hold a Forest,
/// an Elf, a non-Elf creature and three more lands; a seventh card sits below.
fn cast_bounty() -> BountyBoard {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_to_library_top(P0, "Deep Card", 1, 1);
    let mut revealed = Vec::new();
    for name in ["Plains A", "Plains B", "Plains C"] {
        revealed.push(s.add_land_to_library_top(P0, name).id());
    }
    let bear = s.add_creature_to_library_top(P0, "Bear", 2, 2).id();
    revealed.push(bear);
    let elf = s
        .add_creature_to_library_top(P0, "Elf Scout", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    revealed.push(elf);
    let land = s.add_land_to_library_top(P0, "Forest").id();
    revealed.push(land);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Bounty of Skemfar", false, BOUNTY_OF_SKEMFAR)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]); 3],
    );
    let mut runner = s.build();
    runner.cast(spell).resolve();
    BountyBoard {
        runner,
        land,
        elf,
        bear,
        revealed,
    }
}

/// Answers each keep prompt with `pick(kept_destination, selectable)`, until
/// the resolution ends. Returns the destinations of the prompts seen.
fn answer_keeps(
    runner: &mut GameRunner,
    mut pick: impl FnMut(Option<Zone>, &[ObjectId]) -> Vec<ObjectId>,
) -> Vec<Option<Zone>> {
    let mut seen = Vec::new();
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DigChoice {
                kept_destination,
                selectable_cards,
                ..
            } => {
                seen.push(kept_destination);
                let cards = pick(kept_destination, &selectable_cards);
                runner.act(GameAction::SelectCards { cards }).expect("keep");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            _ => break,
        }
    }
    seen
}

#[test]
fn bounty_of_skemfar_puts_the_land_tapped_and_the_elf_in_hand() {
    let mut board = cast_bounty();
    let (land, elf, bear) = (board.land, board.elf, board.bear);
    let mut hand_offer = Vec::new();
    let seen = answer_keeps(&mut board.runner, |dest, selectable| match dest {
        Some(Zone::Battlefield) => vec![land],
        Some(Zone::Hand) => {
            hand_offer = selectable.to_vec();
            vec![elf]
        }
        _ => Vec::new(),
    });
    assert_eq!(seen, vec![Some(Zone::Battlefield), Some(Zone::Hand)]);
    assert_eq!(hand_offer, vec![elf], "only the Elf can go to the hand");
    let state = board.runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Battlefield);
    assert!(state.objects[&land].tapped, "the land enters tapped");
    assert_eq!(state.objects[&elf].zone, Zone::Hand);
    assert_eq!(state.objects[&bear].zone, Zone::Library);
    let library: Vec<ObjectId> = state.players[P0.0 as usize]
        .library
        .iter()
        .copied()
        .collect();
    let mut bottom: Vec<ObjectId> = library[1..].to_vec();
    bottom.sort();
    let mut rest: Vec<ObjectId> = board
        .revealed
        .iter()
        .copied()
        .filter(|id| *id != land && *id != elf)
        .collect();
    rest.sort();
    assert_eq!(bottom, rest, "the other four go to the bottom");
    assert!(state.stack.is_empty());
}

#[test]
fn bounty_of_skemfar_both_keeps_are_optional() {
    let mut board = cast_bounty();
    let seen = answer_keeps(&mut board.runner, |_, _| Vec::new());
    assert_eq!(seen, vec![Some(Zone::Battlefield), Some(Zone::Hand)]);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.land].zone, Zone::Library);
    assert_eq!(state.objects[&board.elf].zone, Zone::Library);
    assert_eq!(
        state.players[P0.0 as usize].library.len(),
        7,
        "all six go back under the deep card"
    );
    assert!(state.stack.is_empty());
}

// ---------------------------------------------------------------------------
// Nightshade Assassin
// ---------------------------------------------------------------------------

const NIGHTSHADE_ASSASSIN: &str = "First strike\nWhen this creature enters, you may reveal X black cards in your hand. If you do, target creature gets -X/-X until end of turn.\nMadness {1}{B}";

/// Three players. P0 casts Nightshade Assassin with two black cards and a red
/// card left in hand; P1 controls a 4/4. P0 reveals `reveal(black)` of the
/// black cards. Returns the runner, the 4/4 and the cards revealable.
fn cast_assassin(
    reveal: impl Fn(&[ObjectId]) -> Vec<ObjectId>,
) -> (GameRunner, ObjectId, Vec<ObjectId>, Vec<ObjectId>) {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    let brute = s.add_creature(P1, "Brute", 4, 4).id();
    let mut black = Vec::new();
    for name in ["Night Card A", "Night Card B"] {
        black.push(
            s.add_creature_to_hand(P0, name, 1, 1)
                .with_color(vec![ManaColor::Black])
                .id(),
        );
    }
    let red = s
        .add_creature_to_hand(P0, "Ember Card", 1, 1)
        .with_color(vec![ManaColor::Red])
        .id();
    let assassin = s
        .add_creature_to_hand_from_oracle(P0, "Nightshade Assassin", 2, 1, NIGHTSHADE_ASSASSIN)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Black; 2],
        })
        .with_color(vec![ManaColor::Black])
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]); 4],
    );
    let mut runner = s.build();
    runner.cast(assassin).commit();
    runner.resolve_top();
    let mut offered = Vec::new();
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(brute)),
                    })
                    .expect("target the 4/4");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("reveal");
            }
            WaitingFor::RevealChoice { cards, .. } => {
                offered = cards.clone();
                runner
                    .act(GameAction::SelectCards {
                        cards: reveal(&cards),
                    })
                    .expect("choose the cards to reveal");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let _ = red;
    (runner, brute, black, offered)
}

#[test]
fn nightshade_assassin_shrinks_by_the_black_cards_revealed() {
    let (runner, brute, black, offered) = cast_assassin(|cards| cards.to_vec());
    let mut offered = offered;
    offered.sort();
    let mut expected = black.clone();
    expected.sort();
    assert_eq!(offered, expected, "only the black cards can be revealed");
    let state = runner.state();
    assert_eq!(state.objects[&brute].power, Some(2), "4/4 gets -2/-2");
    assert_eq!(state.objects[&brute].toughness, Some(2));
    assert!(state.stack.is_empty());
}

#[test]
fn nightshade_assassin_x_is_the_number_chosen() {
    let (runner, brute, _, _) = cast_assassin(|cards| cards[..1].to_vec());
    let state = runner.state();
    assert_eq!(
        state.objects[&brute].power,
        Some(3),
        "one card revealed: -1/-1"
    );
    assert_eq!(state.objects[&brute].toughness, Some(3));
}

// ---------------------------------------------------------------------------
// Death in Heaven
// ---------------------------------------------------------------------------

const DEATH_IN_HEAVEN: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI, II \u{2014} Target player mills two cards, then exiles their graveyard.\nIII \u{2014} Put all creature cards exiled with this enchantment onto the battlefield face down under your control. They're 2/2 Cyberman artifact creatures.";

struct HeavenBoard {
    runner: GameRunner,
    saga: ObjectId,
    /// P1's creature card on top of their library (milled, then exiled).
    milled_creature: ObjectId,
    /// P1's land card under it (milled, then exiled).
    milled_land: ObjectId,
    /// A creature card already in P1's graveyard (exiled with it).
    buried_creature: ObjectId,
    /// P2's creature card already in exile, not exiled by the Saga.
    other_exile: ObjectId,
}

/// Three players at P0's upkeep; P0's Saga has one lore counter, so chapter
/// II triggers after the draw step. Its target is always P1.
fn heaven_board() -> HeavenBoard {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::Upkeep);
    let saga = s
        .add_creature(P0, "Death in Heaven", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(DEATH_IN_HEAVEN)
        .id();
    s.with_counter(saga, CounterType::Lore, 1);
    for player in [P0, P1, P2] {
        s.with_library_top(player, &["Draw 1", "Draw 2", "Draw 3"]);
    }
    let milled_land = s.add_land_to_library_top(P1, "Milled Forest").id();
    let milled_creature = s.add_creature_to_library_top(P1, "Milled Bear", 3, 3).id();
    let buried_creature = s.add_creature_to_graveyard(P1, "Buried Giant", 5, 5).id();
    let other_exile = s.add_creature_to_exile(P2, "Stranger", 4, 4).id();
    HeavenBoard {
        runner: s.build(),
        saga,
        milled_creature,
        milled_land,
        buried_creature,
        other_exile,
    }
}

/// Passes priority, targeting P1 for each chapter, until P0's precombat
/// main of a turn after `after_turn`, with an empty stack.
fn run_to_p0_main(runner: &mut GameRunner, after_turn: u32) {
    for _ in 0..600 {
        let state = runner.state();
        if state.phase == Phase::PreCombatMain
            && state.active_player == P0
            && state.turn_number > after_turn
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal action");
    }
    panic!("did not reach P0's main phase");
}

#[test]
fn death_in_heaven_chapter_two_mills_then_exiles_the_graveyard() {
    let mut board = heaven_board();
    let start = board.runner.state().turn_number;
    run_to_p0_main(&mut board.runner, start - 1);
    let state = board.runner.state();
    for card in [
        board.milled_creature,
        board.milled_land,
        board.buried_creature,
    ] {
        assert_eq!(state.objects[&card].zone, Zone::Exile, "{card:?} exiled");
    }
    assert_eq!(state.objects[&board.saga].zone, Zone::Battlefield);
}

/// CR 714.2b + CR 708.2a + CR 708.3 + CR 607.2a: chapter III returns only the
/// creature cards the Saga exiled, face down under P0's control as 2/2
/// Cyberman artifact creatures; the land it exiled and a creature card some
/// other effect exiled stay in exile.
#[test]
fn death_in_heaven_chapter_three_returns_its_creatures_face_down() {
    let mut board = heaven_board();
    let start = board.runner.state().turn_number;
    run_to_p0_main(&mut board.runner, start - 1);
    let second = board.runner.state().turn_number;
    run_to_p0_main(&mut board.runner, second);
    let state = board.runner.state();
    for card in [board.milled_creature, board.buried_creature] {
        let obj = &state.objects[&card];
        assert_eq!(obj.zone, Zone::Battlefield, "{} returns", obj.name);
        assert!(obj.face_down, "{} is face down", obj.name);
        assert_eq!(obj.controller, P0);
        assert_eq!((obj.power, obj.toughness), (Some(2), Some(2)));
        assert!(obj.card_types.core_types.contains(&CoreType::Artifact));
        assert!(obj.card_types.core_types.contains(&CoreType::Creature));
        assert!(obj.card_types.subtypes.iter().any(|t| t == "Cyberman"));
    }
    assert_eq!(state.objects[&board.milled_land].zone, Zone::Exile);
    assert_eq!(state.objects[&board.other_exile].zone, Zone::Exile);
    assert_ne!(
        state.objects[&board.saga].zone,
        Zone::Battlefield,
        "sacrificed after III"
    );
}

// ---------------------------------------------------------------------------
// Radiant Destiny
// ---------------------------------------------------------------------------

const RADIANT_DESTINY: &str = "Ascend (If you control ten or more permanents, you get the city's blessing for the rest of the game.)\nAs this enchantment enters, choose a creature type.\nCreatures you control of the chosen type get +1/+1. As long as you have the city's blessing, they also have vigilance.";

/// Three players; P0 controls Radiant Destiny (Elf chosen), a 2/2 Elf and a
/// 2/2 Goblin, and P1 controls a 2/2 Elf. Returns (runner, P0's Elf, P0's
/// Goblin, P1's Elf).
fn radiant_board(blessing: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    let destiny = s
        .add_enchantment_from_oracle(P0, "Radiant Destiny", RADIANT_DESTINY)
        .id();
    let elf = s
        .add_creature(P0, "Elf Scout", 2, 2)
        .with_subtypes(vec!["Elf"])
        .id();
    let goblin = s
        .add_creature(P0, "Goblin Raider", 2, 2)
        .with_subtypes(vec!["Goblin"])
        .id();
    let their_elf = s
        .add_creature(P1, "Elf Rival", 2, 2)
        .with_subtypes(vec!["Elf"])
        .id();
    let mut runner = s.build();
    // The enchantment is already on the battlefield, so its as-enters choice
    // is written as the value it recorded then.
    runner
        .state_mut()
        .objects
        .get_mut(&destiny)
        .unwrap()
        .chosen_attributes = vec![ChosenAttribute::CreatureType("Elf".to_string())];
    if blessing {
        runner.state_mut().city_blessing.insert(P0);
    }
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    (runner, elf, goblin, their_elf)
}

/// CR 611.3a + CR 702.131c: with the city's blessing, "they" are the
/// creatures of the chosen type its controller controls: they get +1/+1 and
/// vigilance; a Goblin and an opponent's Elf get neither.
#[test]
fn radiant_destiny_gives_its_creatures_vigilance_with_the_blessing() {
    let (runner, elf, goblin, their_elf) = radiant_board(true);
    let state = runner.state();
    let elf = &state.objects[&elf];
    assert_eq!((elf.power, elf.toughness), (Some(3), Some(3)));
    assert!(
        elf.has_keyword(&Keyword::Vigilance),
        "the Elf has vigilance"
    );
    let goblin = &state.objects[&goblin];
    assert_eq!((goblin.power, goblin.toughness), (Some(2), Some(2)));
    assert!(!goblin.has_keyword(&Keyword::Vigilance));
    let their_elf = &state.objects[&their_elf];
    assert_eq!((their_elf.power, their_elf.toughness), (Some(2), Some(2)));
    assert!(!their_elf.has_keyword(&Keyword::Vigilance));
}

#[test]
fn radiant_destiny_without_the_blessing_is_only_the_anthem() {
    let (runner, elf, _, _) = radiant_board(false);
    let elf = &runner.state().objects[&elf];
    assert_eq!((elf.power, elf.toughness), (Some(3), Some(3)));
    assert!(!elf.has_keyword(&Keyword::Vigilance));
}

// ---------------------------------------------------------------------------
// Conspicuous Snoop
// ---------------------------------------------------------------------------

const CONSPICUOUS_SNOOP: &str = "Play with the top card of your library revealed.\nYou may cast Goblin spells from the top of your library.\nAs long as the top card of your library is a Goblin card, this creature has all activated abilities of that card.";

/// Three players; P0 controls Conspicuous Snoop, and the top card of P0's
/// library is a creature card of `subtype` whose text is "{T}: Draw a card.",
/// with a plain card under it.
fn snoop_board(subtype: &str) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    let snoop = s
        .add_creature_from_oracle(P0, "Conspicuous Snoop", 2, 2, CONSPICUOUS_SNOOP)
        .with_subtypes(vec!["Goblin", "Rogue"])
        .id();
    s.with_library_top(P0, &["Plain Card"]);
    s.add_creature_to_library_top(P0, "Archivist", 1, 1)
        .with_subtypes(vec![subtype])
        .from_oracle_text("{T}: Draw a card.");
    let mut runner = s.build();
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    (runner, snoop)
}

fn granted_draw(runner: &GameRunner, snoop: ObjectId) -> Option<usize> {
    runner.state().objects[&snoop]
        .abilities
        .iter()
        .position(|a| {
            matches!(a.kind, AbilityKind::Activated)
                && matches!(a.effect.as_ref(), Effect::Draw { .. })
        })
}

/// CR 613.1f + CR 401.2: with a Goblin card on top, the Snoop has its
/// activated ability and can use it; once that card is drawn and a non-Goblin
/// card is on top, the ability is gone.
#[test]
fn conspicuous_snoop_has_the_top_goblin_cards_activated_abilities() {
    let (mut runner, snoop) = snoop_board("Goblin");
    let index = granted_draw(&runner, snoop).expect("the Snoop has {T}: Draw a card");
    let hand = runner.state().players[0].hand.len();
    runner
        .act(GameAction::ActivateAbility {
            source_id: snoop,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the granted ability is activatable");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand + 1,
        "drew a card"
    );
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    assert_eq!(
        granted_draw(&runner, snoop),
        None,
        "a non-Goblin card is on top now"
    );
}

#[test]
fn conspicuous_snoop_ignores_a_non_goblin_top_card() {
    let (runner, snoop) = snoop_board("Elf");
    assert_eq!(granted_draw(&runner, snoop), None);
}

// ---------------------------------------------------------------------------
// Venture Forth
// ---------------------------------------------------------------------------

const VENTURE_FORTH: &str = "Exile cards from the top of your library until you exile a land card. Put that card onto the battlefield and the rest on the bottom of your library in a random order. Exile Venture Forth with three time counters on it.\nSuspend 3—{1}{G}";

/// Generic "until you exile a land card" body with a hand destination: the
/// same found-card-and-rest instruction over another zone.
const FOUND_LAND_TO_HAND: &str = "Exile cards from the top of your library until you exile a land card. Put that card into your hand and the rest on the bottom of your library in a random order.";

struct ExileUntilBoard {
    runner: GameRunner,
    spell: ObjectId,
    land: ObjectId,
    skipped: Vec<ObjectId>,
    deep: ObjectId,
}

/// Three players, P0's main phase. P0's library, top first: two nonland
/// cards, a Forest, then a card below it that the loop never reaches.
fn cast_exile_until(name: &str, oracle: &str) -> ExileUntilBoard {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::PreCombatMain);
    let deep = s.add_creature_to_library_top(P0, "Deep Card", 1, 1).id();
    let land = s.add_land_to_library_top(P0, "Forest").id();
    let skipped = vec![
        s.add_creature_to_library_top(P0, "Skipped B", 2, 2).id(),
        s.add_spell_to_library_top(P0, "Skipped A", true).id(),
    ];
    let spell = s
        .add_spell_to_hand_from_oracle(P0, name, false, oracle)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]); 4],
    );
    let mut runner = s.build();
    runner.cast(spell).resolve();
    ExileUntilBoard {
        runner,
        spell,
        land,
        skipped,
        deep,
    }
}

/// CR 608.2c + CR 400.7: Venture Forth puts the land it found onto the
/// battlefield, puts the other exiled cards on the bottom of the library, and
/// exiles itself with three time counters (CR 702.62a).
#[test]
fn venture_forth_puts_the_found_land_onto_the_battlefield_and_the_rest_on_the_bottom() {
    let board = cast_exile_until("Venture Forth", VENTURE_FORTH);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.land].zone, Zone::Battlefield);
    assert_eq!(state.objects[&board.land].controller, P0);
    let library = &state.players[0].library;
    assert_eq!(
        library.front(),
        Some(&board.deep),
        "the deep card is on top"
    );
    let bottom: Vec<ObjectId> = library.iter().rev().take(2).copied().collect();
    for card in &board.skipped {
        assert_eq!(state.objects[card].zone, Zone::Library);
        assert!(bottom.contains(card), "{card:?} goes to the bottom");
    }
    let spell = &state.objects[&board.spell];
    assert_eq!(spell.zone, Zone::Exile);
    assert_eq!(spell.counters.get(&CounterType::Time), Some(&3));
}

/// Control: the same instruction with a hand destination puts the found land
/// into the hand, not onto the battlefield, and still bottoms the rest.
#[test]
fn exile_until_found_card_into_hand_keeps_its_own_destination() {
    let board = cast_exile_until("Land Seeker", FOUND_LAND_TO_HAND);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.land].zone, Zone::Hand);
    let library = &state.players[0].library;
    assert_eq!(library.front(), Some(&board.deep));
    let bottom: Vec<ObjectId> = library.iter().rev().take(2).copied().collect();
    for card in &board.skipped {
        assert!(bottom.contains(card), "{card:?} goes to the bottom");
    }
    assert_eq!(state.objects[&board.spell].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Scattering Stroke
// ---------------------------------------------------------------------------

const SCATTERING_STROKE: &str = "Counter target spell. Clash with an opponent. If you win, at the beginning of your next main phase, you may add an amount of {C} equal to that spell's mana value. (Each clashing player reveals the top card of their library, then puts that card on their choice of the top or bottom. A player wins if their card had a greater mana value.)";

/// Three players, P0's `phase`. P0 casts a four-mana instant and counters it
/// with Scattering Stroke, clashing with P1. With `p0_wins` P0's top card has
/// mana value 6 and P1's is a land (mana value 0); otherwise the reverse.
fn cast_stroke(phase: Phase, p0_wins: bool) -> GameRunner {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(phase);
    let six = ManaCost::Cost {
        generic: 6,
        shards: vec![],
    };
    if p0_wins {
        s.add_spell_to_library_top(P0, "Heavy Top", false)
            .with_mana_cost(six);
        s.add_land_to_library_top(P1, "Light Top");
    } else {
        s.add_land_to_library_top(P0, "Light Top");
        s.add_spell_to_library_top(P1, "Heavy Top", false)
            .with_mana_cost(six);
    }
    s.add_land_to_library_top(P2, "Other Top");
    let big = s
        .add_spell_to_hand_from_oracle(P0, "Big Instant", true, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![],
        })
        .id();
    let stroke = s
        .add_spell_to_hand_from_oracle(P0, "Scattering Stroke", true, SCATTERING_STROKE)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue; 2],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]); 8],
    );
    let mut runner = s.build();
    for (spell, target) in [(big, None), (stroke, Some(TargetRef::Object(big)))] {
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast");
        let mut target = target;
        for _ in 0..8 {
            let action = match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: target.take(),
                },
                WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
                _ => break,
            };
            runner.act(action).expect("answer the cast prompt");
        }
    }
    settle(&mut runner);
    assert_eq!(
        runner.state().objects[&big].zone,
        Zone::Graveyard,
        "countered"
    );
    runner
}

/// Answers the clash, the optional mana and priority until the stack is empty.
fn settle(runner: &mut GameRunner) {
    for _ in 0..32 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ClashChooseOpponent { .. } => {
                GameAction::ChooseClashOpponent { opponent: P1 }
            }
            WaitingFor::ClashCardPlacement { .. } => GameAction::ChooseTopOrBottom { top: true },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            _ => return,
        };
        runner.act(action).expect("settle");
    }
}

/// From P0's precombat main phase, through a combat with no attackers, to
/// the postcombat main phase, settling what triggers there. Every step is
/// left by passing priority, so no phase's beginning is processed twice.
fn to_postcombat_main(runner: &mut GameRunner) {
    for _ in 0..24 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("no attackers");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            ref other => panic!("unexpected prompt before the second main: {other:?}"),
        }
    }
    settle(runner);
}

fn colorless(runner: &GameRunner) -> u32 {
    runner.state().players[0]
        .mana_pool
        .count_color(ManaType::Colorless) as u32
}

/// CR 505.1 + CR 603.7b: cast in P0's precombat main phase, "your next main
/// phase" is that same turn's postcombat main phase.
#[test]
fn scattering_stroke_adds_the_mana_in_the_same_turns_postcombat_main() {
    let mut runner = cast_stroke(Phase::PreCombatMain, true);
    assert_eq!(colorless(&runner), 0);
    to_postcombat_main(&mut runner);
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(colorless(&runner), 4, "the countered spell's mana value");
}

/// CR 505.1 + CR 603.7a: cast in P0's end step, the mana waits through the
/// other players' main phases and arrives in P0's next precombat main phase.
#[test]
fn scattering_stroke_from_the_end_step_waits_for_its_controllers_next_main() {
    let mut runner = cast_stroke(Phase::End, true);
    let mut seen_other_main = false;
    for _ in 0..12 {
        runner.advance_to_phase(Phase::PreCombatMain);
        settle(&mut runner);
        let state = runner.state();
        if state.active_player == P0 && state.phase == Phase::PreCombatMain {
            break;
        }
        assert_eq!(
            colorless(&runner),
            0,
            "no mana on {:?}'s turn",
            state.active_player
        );
        seen_other_main = true;
        runner.advance_to_phase(Phase::PostCombatMain);
        settle(&mut runner);
        assert_eq!(colorless(&runner), 0);
        runner.advance_to_phase(Phase::End);
    }
    assert!(seen_other_main, "the other players' turns passed first");
    assert_eq!(runner.state().active_player, P0);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    assert_eq!(colorless(&runner), 4);
}

/// Control: losing the clash adds no mana in the postcombat main phase.
#[test]
fn scattering_stroke_adds_nothing_when_the_clash_is_lost() {
    let mut runner = cast_stroke(Phase::PreCombatMain, false);
    to_postcombat_main(&mut runner);
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(colorless(&runner), 0);
}

// ---------------------------------------------------------------------------
// The Ruinous Powers: "When you cast a spell this way" waits for the exiled
// card, not for any spell its controller casts.
// ---------------------------------------------------------------------------

const THE_RUINOUS_POWERS: &str = "At the beginning of your upkeep, choose an opponent at random. Exile the top card of that player's library. Until end of turn, you may play that card and you may spend mana as though it were mana of any color to cast it. When you cast a spell this way, its owner loses life equal to its mana value.";

struct RuinousBoard {
    runner: GameRunner,
    quick: ObjectId,
}

/// P0 controls The Ruinous Powers. Each opponent's library starts with a
/// mana value 3 green creature card; P0 holds a one-mana instant and only
/// blue mana. The upkeep trigger resolves, then P0 reaches the main phase.
fn ruinous_board() -> RuinousBoard {
    let mut s = GameScenario::new_n_player(3, 55);
    s.at_phase(Phase::Untap);
    s.add_enchantment_from_oracle(P0, "The Ruinous Powers", THE_RUINOUS_POWERS);
    for (player, name) in [(P1, "First Beast"), (P2, "Second Beast")] {
        s.add_creature_to_library_top(player, name, 3, 3)
            .with_mana_cost(ManaCost::Cost {
                generic: 2,
                shards: vec![ManaCostShard::Green],
            });
    }
    s.add_land_to_library_top(P0, "Drawn Land");
    let quick = s
        .add_spell_to_hand_from_oracle(P0, "Quick Study", true, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    s.add_land_to_library_top(P0, "Second Land");
    let mut runner = s.build();
    runner.advance_to_upkeep();
    runner.advance_until_stack_empty();
    // Leave the upkeep by passing priority, so its beginning is not processed
    // a second time.
    for _ in 0..24 {
        if runner.state().phase == Phase::PreCombatMain {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    runner.state_mut().players[0].mana_pool.clear();
    for _ in 0..8 {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            ManaType::Blue,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    RuinousBoard { runner, quick }
}

fn cast_and_resolve(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    for _ in 0..8 {
        match runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            _ => break,
        }
    }
    runner.advance_until_stack_empty();
}

fn lives(runner: &GameRunner) -> [i32; 3] {
    [P0, P1, P2].map(|p| runner.life(p))
}

#[test]
fn the_ruinous_powers_drains_the_owner_when_the_exiled_card_is_cast() {
    let mut board = ruinous_board();
    let exiled: Vec<ObjectId> = board.runner.state().exile.iter().copied().collect();
    assert_eq!(exiled.len(), 1, "one card exiled: {exiled:?}");
    let beast = exiled[0];
    let owner = board.runner.state().objects[&beast].owner;
    assert_ne!(owner, P0);
    let before = lives(&board.runner);

    // Another spell P0 casts is not cast "this way".
    cast_and_resolve(&mut board.runner, board.quick);
    assert_eq!(lives(&board.runner), before, "the instant drains no one");

    // The exiled card, cast with blue mana spent as though it were green.
    cast_and_resolve(&mut board.runner, beast);
    assert_eq!(board.runner.state().objects[&beast].zone, Zone::Battlefield);
    let mut expected = before;
    expected[owner.0 as usize] -= 3;
    assert_eq!(
        lives(&board.runner),
        expected,
        "only the owner, {owner:?}, loses its mana value"
    );
}

#[test]
fn the_ruinous_powers_without_the_exiled_card_drains_no_one() {
    let mut board = ruinous_board();
    let before = lives(&board.runner);
    cast_and_resolve(&mut board.runner, board.quick);
    board.runner.advance_to_end_step();
    board.runner.advance_until_stack_empty();
    assert_eq!(lives(&board.runner), before);
}
