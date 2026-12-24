//! Coverage block jog15 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Ecological Appreciation {X}{2}{G} Sorcery, verbatim Scryfall Oracle text.
const ECOLOGICAL_APPRECIATION: &str = "Search your library and graveyard for up to four \
creature cards with different names that each have mana value X or less and reveal them. An \
opponent chooses two of those cards. Shuffle the chosen cards into your library and put the \
rest onto the battlefield. Exile Ecological Appreciation.";

fn mana_value(generic: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic,
    }
}

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

struct Board {
    runner: GameRunner,
    spell: ObjectId,
    /// Library creatures: mana value 1, 2 and 5.
    lib_elf: ObjectId,
    lib_bear: ObjectId,
    lib_giant: ObjectId,
    /// Graveyard creatures: mana value 3 and 2.
    grave_wolf: ObjectId,
    grave_hound: ObjectId,
}

fn board() -> Board {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P1, &["Their Card"; 6]);
    scenario.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    let lib_elf = scenario
        .add_creature_to_library_top(P0, "Lib Elf", 1, 1)
        .with_mana_cost(mana_value(1))
        .id();
    let lib_bear = scenario
        .add_creature_to_library_top(P0, "Lib Bear", 2, 2)
        .with_mana_cost(mana_value(2))
        .id();
    let lib_giant = scenario
        .add_creature_to_library_top(P0, "Lib Giant", 5, 5)
        .with_mana_cost(mana_value(5))
        .id();
    let grave_wolf = scenario
        .add_creature_to_graveyard(P0, "Grave Wolf", 3, 3)
        .with_mana_cost(mana_value(3))
        .id();
    let grave_hound = scenario
        .add_creature_to_graveyard(P0, "Grave Hound", 2, 2)
        .with_mana_cost(mana_value(2))
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Ecological Appreciation",
            false,
            ECOLOGICAL_APPRECIATION,
        )
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    Board {
        runner: scenario.build(),
        spell,
        lib_elf,
        lib_bear,
        lib_giant,
        grave_wolf,
        grave_hound,
    }
}

/// P0 announces X, pays it and both players pass; returns the cards the search
/// offers.
fn cast_to_search(board: &mut Board, x: u32) -> Vec<ObjectId> {
    let runner = &mut board.runner;
    for _ in 0..x {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    let card_id = runner.state().objects[&board.spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => act(runner, GameAction::ChooseX { value: x }),
            WaitingFor::ManaPayment { .. } | WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority)
            }
            WaitingFor::SearchChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(*player, P0);
                // "up to four", clamped to the eligible cards.
                assert_eq!(*count, 4.min(cards.len()));
                return cards.clone();
            }
            other => panic!("unexpected prompt while casting: {other:?}"),
        }
    }
    panic!("the search never opened: {:?}", runner.state().waiting_for);
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// X = 3: the search offers the creatures of mana value 3 or less from the
/// library and the graveyard, not the 5-drop. The opponent picks two; those
/// are shuffled into the library (one comes from the graveyard), the other
/// two enter the battlefield under P0's control, and the spell is exiled.
#[test]
fn ecological_appreciation_opponent_sends_two_back_and_the_rest_enter() {
    let mut b = board();
    let offered = cast_to_search(&mut b, 3);
    let mut eligible = vec![b.lib_elf, b.lib_bear, b.grave_wolf, b.grave_hound];
    eligible.sort();
    let mut offered_sorted = offered.clone();
    offered_sorted.sort();
    assert_eq!(offered_sorted, eligible, "mana value X or less, both zones");
    assert!(!offered.contains(&b.lib_giant));

    let found = vec![b.lib_elf, b.lib_bear, b.grave_wolf, b.grave_hound];
    act(
        &mut b.runner,
        GameAction::SelectCards {
            cards: found.clone(),
        },
    );
    let WaitingFor::ChooseFromZoneChoice {
        player,
        cards,
        count,
        ..
    } = b.runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the opponent's choice, got {:?}",
            b.runner.state().waiting_for
        );
    };
    assert_eq!(player, P1, "an opponent chooses");
    assert_eq!(count, 2);
    let mut cards_sorted = cards.clone();
    cards_sorted.sort();
    assert_eq!(cards_sorted, eligible);

    act(
        &mut b.runner,
        GameAction::SelectCards {
            cards: vec![b.lib_bear, b.grave_wolf],
        },
    );
    let r = &b.runner;
    assert_eq!(zone(r, b.lib_bear), Zone::Library);
    assert_eq!(
        zone(r, b.grave_wolf),
        Zone::Library,
        "shuffled into the library"
    );
    assert!(r.state().library_of(P0).contains(&b.grave_wolf));
    for id in [b.lib_elf, b.grave_hound] {
        assert_eq!(zone(r, id), Zone::Battlefield, "{id:?}");
        assert_eq!(r.state().objects[&id].controller, P0);
    }
    assert_eq!(zone(r, b.lib_giant), Zone::Library);
    assert_eq!(
        zone(r, b.spell),
        Zone::Exile,
        "Exile Ecological Appreciation"
    );
    assert!(r.state().stack.is_empty());
}

/// Control: X = 1 offers only the 1-drop, so the opponent's choice takes it
/// back and nothing enters.
#[test]
fn ecological_appreciation_low_x_offers_only_small_creatures() {
    let mut b = board();
    let offered = cast_to_search(&mut b, 1);
    assert_eq!(offered, vec![b.lib_elf]);
    act(
        &mut b.runner,
        GameAction::SelectCards {
            cards: vec![b.lib_elf],
        },
    );
    for _ in 0..4 {
        match b.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P1);
                act(&mut b.runner, GameAction::SelectCards { cards });
            }
            _ => break,
        }
    }
    let r = &b.runner;
    assert_eq!(zone(r, b.lib_elf), Zone::Library);
    for id in [b.lib_bear, b.lib_giant] {
        assert_eq!(zone(r, id), Zone::Library, "{id:?}");
    }
    for id in [b.grave_wolf, b.grave_hound] {
        assert_eq!(zone(r, id), Zone::Graveyard, "{id:?}");
    }
    assert!(r.state().battlefield.is_empty(), "nothing enters");
    assert_eq!(zone(r, b.spell), Zone::Exile);
}

/// Unstable Glyphbridge (front face), verbatim Scryfall Oracle text of the
/// enters trigger.
const UNSTABLE_GLYPHBRIDGE: &str = "When this artifact enters, if you cast it, for each \
player, choose a creature with power 2 or less that player controls. Then destroy all \
creatures except creatures chosen this way.";

/// The zone-choice prompts seen while resolving: (chooser, offered cards).
type OfferedChoices = Vec<(engine::types::player::PlayerId, Vec<ObjectId>)>;

/// P0 casts Unstable Glyphbridge for free and plays the trigger out, picking
/// from each prompt the first offered card in `keep`. Returns the prompts.
fn glyphbridge(runner: &mut GameRunner, artifact: ObjectId, keep: &[ObjectId]) -> OfferedChoices {
    let card_id = runner.state().objects[&artifact].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: artifact,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = Vec::new();
    for _ in 0..30 {
        let done = runner.state().stack.is_empty()
            && zone(runner, artifact) == Zone::Battlefield
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. });
        if done {
            return offered;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(runner, GameAction::PassPriority)
            }
            // CR 101.4: the controller picks whose choice is made next.
            WaitingFor::ChooseFromZoneOpponentChooser { candidates, .. } => act(
                runner,
                GameAction::ChooseZoneOpponentChooser {
                    opponent: candidates[0],
                },
            ),
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                offered.push((player, cards.clone()));
                let pick: Vec<ObjectId> = cards
                    .iter()
                    .copied()
                    .filter(|id| keep.contains(id))
                    .take(1)
                    .collect();
                act(runner, GameAction::SelectCards { cards: pick });
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "the trigger never finished: {:?}",
        runner.state().waiting_for
    );
}

fn glyphbridge_scenario() -> (GameScenario, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 5]);
    }
    let artifact = scenario
        .add_artifact_to_hand_from_oracle(P0, "Unstable Glyphbridge", UNSTABLE_GLYPHBRIDGE)
        .with_mana_cost(mana_value(0))
        .id();
    (scenario, artifact)
}

/// One creature with power 2 or less is chosen for each player; every other
/// creature, on both sides, is destroyed. Power 3 or more is never offered.
#[test]
fn unstable_glyphbridge_keeps_one_small_creature_per_player() {
    let (mut scenario, artifact) = glyphbridge_scenario();
    let my_small = scenario.add_creature(P0, "My Small", 2, 2).id();
    let my_big = scenario.add_creature(P0, "My Big", 4, 4).id();
    let their_small = scenario.add_creature(P1, "Their Small", 1, 1).id();
    let their_other_small = scenario.add_creature(P1, "Their Other Small", 2, 1).id();
    let their_big = scenario.add_creature(P1, "Their Big", 3, 3).id();
    let mut runner = scenario.build();

    let offered = glyphbridge(&mut runner, artifact, &[my_small, their_small]);
    assert_eq!(offered.len(), 2, "one choice per player: {offered:?}");
    assert!(
        offered.iter().all(|(chooser, _)| *chooser == P0),
        "you choose"
    );
    let mut first = offered[0].1.clone();
    first.sort();
    assert_eq!(first, vec![my_small]);
    let mut second = offered[1].1.clone();
    second.sort();
    let mut theirs = vec![their_small, their_other_small];
    theirs.sort();
    assert_eq!(second, theirs, "power 2 or less, that player's creatures");

    for id in [my_small, their_small] {
        assert_eq!(zone(&runner, id), Zone::Battlefield, "{id:?} was chosen");
    }
    for id in [my_big, their_other_small, their_big] {
        assert_eq!(zone(&runner, id), Zone::Graveyard, "{id:?} was not chosen");
    }
    assert_eq!(zone(&runner, artifact), Zone::Battlefield);
}

/// Control: a player who controls no creature with power 2 or less gets no
/// choice, so all of that player's creatures are destroyed while the chosen
/// one of the other player survives.
#[test]
fn unstable_glyphbridge_player_without_a_small_creature_keeps_nothing() {
    let (mut scenario, artifact) = glyphbridge_scenario();
    let my_small = scenario.add_creature(P0, "My Small", 1, 1).id();
    let their_big = scenario.add_creature(P1, "Their Big", 3, 3).id();
    let their_huge = scenario.add_creature(P1, "Their Huge", 5, 5).id();
    let mut runner = scenario.build();

    let offered = glyphbridge(&mut runner, artifact, &[my_small]);
    assert!(
        offered
            .iter()
            .all(|(_, cards)| !cards.contains(&their_big) && !cards.contains(&their_huge)),
        "{offered:?}"
    );
    assert_eq!(zone(&runner, my_small), Zone::Battlefield);
    for id in [their_big, their_huge] {
        assert_eq!(zone(&runner, id), Zone::Graveyard, "{id:?}");
    }
}

/// Revival Experiment, verbatim Scryfall Oracle text.
const REVIVAL_EXPERIMENT: &str = "For each permanent type, return up to one card of that \
type from your graveyard to the battlefield. You lose 3 life for each card returned this \
way. Exile Revival Experiment.";

struct Revival {
    runner: GameRunner,
    spell: ObjectId,
    bear: ObjectId,
    wolf: ObjectId,
    land: ObjectId,
    relic: ObjectId,
    bolt: ObjectId,
}

fn revival() -> Revival {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 5]);
    }
    let bear = scenario
        .add_creature_to_graveyard(P0, "Grave Bear", 2, 2)
        .id();
    let wolf = scenario
        .add_creature_to_graveyard(P0, "Grave Wolf", 3, 3)
        .id();
    let land = scenario.add_land_to_graveyard(P0, "Grave Land").id();
    let relic = scenario.add_artifact_to_graveyard(P0, "Grave Relic").id();
    let bolt = scenario.add_spell_to_graveyard(P0, "Grave Bolt", true).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Revival Experiment", false, REVIVAL_EXPERIMENT)
        .with_mana_cost(mana_value(0))
        .id();
    Revival {
        runner: scenario.build(),
        spell,
        bear,
        wolf,
        land,
        relic,
        bolt,
    }
}

/// Casts Revival Experiment and passes until its graveyard choice is offered.
fn cast_revival(board: &mut Revival) -> Vec<ObjectId> {
    let card_id = board.runner.state().objects[&board.spell].card_id;
    act(
        &mut board.runner,
        GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..10 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                count,
                up_to,
                ..
            } => {
                assert_eq!(player, P0);
                assert_eq!(
                    count,
                    6.min(cards.len()),
                    "one card for each of the six permanent types"
                );
                assert!(up_to, "up to one of each");
                return cards;
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut board.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "no graveyard choice: {:?}",
        board.runner.state().waiting_for
    );
}

fn life(runner: &GameRunner) -> i32 {
    runner.state().players[0].life
}

/// One creature, one land and one artifact come back; the second creature,
/// sharing the creature type with the first, stays, and you lose 3 life for
/// each card returned. The spell is exiled.
#[test]
fn revival_experiment_returns_one_card_of_each_permanent_type() {
    let mut board = revival();
    let start = life(&board.runner);
    let offered = cast_revival(&mut board);
    for id in [board.bear, board.wolf, board.land, board.relic] {
        assert!(
            offered.contains(&id),
            "{id:?} is a permanent card: {offered:?}"
        );
    }
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.bear, board.land, board.relic],
        },
    );
    for id in [board.bear, board.land, board.relic] {
        assert_eq!(
            zone(&board.runner, id),
            Zone::Battlefield,
            "{id:?} returned"
        );
    }
    assert_eq!(zone(&board.runner, board.wolf), Zone::Graveyard);
    assert_eq!(zone(&board.runner, board.bolt), Zone::Graveyard);
    assert_eq!(life(&board.runner), start - 9, "3 life for each of 3 cards");
    assert_eq!(zone(&board.runner, board.spell), Zone::Exile);
}

/// Control: two creatures can't both be returned (one card per permanent
/// type), nor can an instant; a single creature costs only 3 life.
#[test]
fn revival_experiment_refuses_two_of_one_type() {
    let mut board = revival();
    let start = life(&board.runner);
    cast_revival(&mut board);
    for illegal in [vec![board.bear, board.wolf], vec![board.bolt]] {
        assert!(
            board
                .runner
                .act(GameAction::SelectCards {
                    cards: illegal.clone()
                })
                .is_err(),
            "{illegal:?} is not one card per permanent type"
        );
    }
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.wolf],
        },
    );
    assert_eq!(zone(&board.runner, board.wolf), Zone::Battlefield);
    assert_eq!(zone(&board.runner, board.bear), Zone::Graveyard);
    assert_eq!(life(&board.runner), start - 3);
}

/// Sudden Salvation, verbatim Scryfall Oracle text.
const SUDDEN_SALVATION: &str = "Choose up to three target permanent cards in graveyards that \
were put there from the battlefield this turn. Return them to the battlefield tapped under \
their owners' control. You draw a card for each opponent who controls one or more of those \
permanents.";

/// Three players. Each one's creature died this turn; P1 also has a card that
/// was already in the graveyard. Returns the runner, the spell, the three
/// creatures that died (P0, P1, P2) and P1's old card.
fn salvation_board() -> (GameRunner, ObjectId, [ObjectId; 3], ObjectId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let players = [P0, P1, engine::types::player::PlayerId(2)];
    for player in players {
        scenario.with_library_top(player, &["Library Card"; 5]);
    }
    let victims = players.map(|player| scenario.add_creature(player, "Fallen", 2, 2).id());
    let old = scenario
        .add_creature_to_graveyard(P1, "Long Gone", 2, 2)
        .id();
    let wrath = scenario
        .add_spell_to_hand_from_oracle(P0, "Wrath", true, "Destroy all creatures.")
        .with_mana_cost(mana_value(0))
        .id();
    let salvation = scenario
        .add_spell_to_hand_from_oracle(P0, "Sudden Salvation", true, SUDDEN_SALVATION)
        .with_mana_cost(mana_value(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(wrath).try_resolve().expect("resolve Wrath");
    runner.advance_until_stack_empty();
    for victim in victims {
        assert_eq!(zone(&runner, victim), Zone::Graveyard);
    }
    (runner, salvation, victims, old)
}

fn hand_size(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner
        .state()
        .players
        .iter()
        .find(|p| p.id == player)
        .expect("player")
        .hand
        .len()
}

fn returned_under(runner: &GameRunner, controller: engine::types::player::PlayerId) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|o| o.name == "Fallen" && o.controller == controller && o.tapped)
        .count()
}

/// Returning one creature of each opponent and one of yours draws two cards:
/// one per opponent who controls a returned permanent, not one per permanent,
/// and your own permanent does not count.
#[test]
fn sudden_salvation_draws_one_card_per_opponent_controlling_a_returned_permanent() {
    let (mut runner, salvation, victims, _) = salvation_board();
    let before = hand_size(&runner, P0);
    runner
        .cast(salvation)
        .target_objects(&victims)
        .try_resolve()
        .expect("resolve Sudden Salvation");
    runner.advance_until_stack_empty();
    assert_eq!(returned_under(&runner, P0), 1);
    assert_eq!(returned_under(&runner, P1), 1);
    assert_eq!(
        returned_under(&runner, engine::types::player::PlayerId(2)),
        1
    );
    // The spell left the hand; two cards were drawn.
    assert_eq!(hand_size(&runner, P0), before - 1 + 2);
}

/// Control: returning only your own creature draws nothing, and a card that
/// went to the graveyard before this turn cannot be chosen.
#[test]
fn sudden_salvation_returning_only_your_permanent_draws_nothing() {
    let (mut runner, salvation, victims, old) = salvation_board();
    let before = hand_size(&runner, P0);
    // A card put into the graveyard before this turn is not a legal target:
    // naming it is refused, or the spell resolves without returning it.
    if runner
        .cast(salvation)
        .target_objects(&[old])
        .try_resolve()
        .is_ok()
    {
        runner.advance_until_stack_empty();
    }
    assert_eq!(zone(&runner, old), Zone::Graveyard, "the old card stays");

    let (mut runner, salvation, victims2, _) = salvation_board();
    let _ = victims;
    runner
        .cast(salvation)
        .target_objects(&[victims2[0]])
        .try_resolve()
        .expect("resolve Sudden Salvation");
    runner.advance_until_stack_empty();
    assert_eq!(returned_under(&runner, P0), 1);
    assert_eq!(returned_under(&runner, P1), 0);
    assert_eq!(
        hand_size(&runner, P0),
        before - 1,
        "no opponent controls one"
    );
}

/// Niv-Mizzet Reborn {W}{U}{B}{R}{G} 6/6, verbatim Scryfall Oracle text.
const NIV_MIZZET_REBORN: &str = "Flying\nWhen Niv-Mizzet enters, reveal the top ten cards of \
your library. For each color pair, choose a card that's exactly those colors from among them. \
Put the chosen cards into your hand and the rest on the bottom of your library in a random order.";

struct Niv {
    runner: GameRunner,
    niv: ObjectId,
    /// Revealed, top first: blue-red, blue-red, white-black, red, white-blue-black.
    izzet_a: ObjectId,
    izzet_b: ObjectId,
    orzhov: ObjectId,
    mono_red: ObjectId,
    three_color: ObjectId,
    /// The five revealed fillers and the card beneath the ten.
    fillers: Vec<ObjectId>,
    eleventh: ObjectId,
    /// How many color pairs the revealed cards can fill at once.
    expected_count: usize,
}

fn niv() -> Niv {
    use engine::types::mana::ManaColor::{Black, Blue, Red, White};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P1, &["Their Card"; 6]);
    scenario.with_library_top(P0, &["Beneath"]);
    let mut fillers = Vec::new();
    for _ in 0..5 {
        fillers.push(scenario.add_card_to_library_top(P0, "Colorless Filler"));
    }
    fillers.reverse();
    let mut colored = |name: &str, colors: Vec<engine::types::mana::ManaColor>| {
        scenario
            .add_creature_to_library_top(P0, name, 1, 1)
            .with_color(colors)
            .id()
    };
    let three_color = colored("Esper Card", vec![White, Blue, Black]);
    let mono_red = colored("Red Card", vec![Red]);
    let orzhov = colored("Orzhov Card", vec![White, Black]);
    let izzet_b = colored("Izzet Card B", vec![Blue, Red]);
    let izzet_a = colored("Izzet Card A", vec![Red, Blue]);
    let niv = scenario
        .add_creature_to_hand_from_oracle(P0, "Niv-Mizzet Reborn", 6, 6, NIV_MIZZET_REBORN)
        .with_mana_cost(mana_value(0))
        .id();
    let runner = scenario.build();
    let library = &runner.state().players[0].library;
    let eleventh = library[10];
    assert_eq!(runner.state().objects[&eleventh].name, "Beneath");
    Niv {
        runner,
        niv,
        izzet_a,
        izzet_b,
        orzhov,
        mono_red,
        three_color,
        fillers,
        eleventh,
        expected_count: 2,
    }
}

/// Casts Niv-Mizzet and passes until its color-pair choice is offered.
fn cast_niv(board: &mut Niv) -> Vec<ObjectId> {
    let card_id = board.runner.state().objects[&board.niv].card_id;
    act(
        &mut board.runner,
        GameAction::CastSpell {
            object_id: board.niv,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..12 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                up_to,
                count,
                ..
            } => {
                assert_eq!(count, board.expected_count, "one per color pair present");
                assert_eq!(player, P0);
                assert!(!up_to, "the choice is mandatory");
                return cards;
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut board.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "no color-pair choice: {:?}",
        board.runner.state().waiting_for
    );
}

#[test]
fn niv_mizzet_reborn_takes_one_card_per_color_pair_and_bottoms_the_rest() {
    let mut board = niv();
    let offered = cast_niv(&mut board);
    assert_eq!(offered.len(), 10, "the ten revealed cards");
    assert!(!offered.contains(&board.eleventh));
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.izzet_a, board.orzhov],
        },
    );
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.izzet_a), Zone::Hand);
    assert_eq!(zone(&board.runner, board.orzhov), Zone::Hand);
    assert_eq!(zone(&board.runner, board.niv), Zone::Battlefield);
    // The other eight revealed cards went to the bottom; the card beneath the
    // ten is now on top.
    let library = board.runner.state().players[0].library.clone();
    assert_eq!(library.len(), 9);
    assert_eq!(library[0], board.eleventh, "the unrevealed card is on top");
    let mut rest: Vec<_> = board.fillers.clone();
    rest.extend([board.izzet_b, board.mono_red, board.three_color]);
    for id in rest {
        assert!(
            library.iter().skip(1).any(|card| *card == id),
            "{id:?} is on the bottom"
        );
    }
}

/// Control: two cards for one color pair, a one-color card, a three-color card
/// and leaving a fillable pair empty are each refused, and the choice stays
/// pending.
#[test]
fn niv_mizzet_reborn_refuses_cards_that_are_not_one_per_exact_pair() {
    let mut board = niv();
    cast_niv(&mut board);
    for bad in [
        vec![board.izzet_a, board.izzet_b],
        vec![board.mono_red, board.orzhov],
        vec![board.three_color, board.izzet_a],
        vec![board.izzet_a],
        vec![],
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
    // The other card of the same pair is an equally legal choice.
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.izzet_b, board.orzhov],
        },
    );
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.izzet_b), Zone::Hand);
    assert_eq!(zone(&board.runner, board.izzet_a), Zone::Library);
}

/// Distended Mindbender {8}{B}{B} 5/5, verbatim Scryfall Oracle text.
const DISTENDED_MINDBENDER: &str = "Emerge {5}{B}{B} (You may cast this spell by sacrificing \
a creature and paying the emerge cost reduced by that creature's mana value.)\nWhen you cast \
this spell, target opponent reveals their hand. You choose from it a nonland card with mana \
value 3 or less and a card with mana value 4 or greater. That player discards those cards.";

struct Mindbender {
    runner: GameRunner,
    mindbender: ObjectId,
    /// The opponent's hand: mana values 1, 2, 4 and 6, and a land.
    bolt: ObjectId,
    bear: ObjectId,
    ogre: ObjectId,
    titan: ObjectId,
    land: ObjectId,
}

fn mindbender() -> Mindbender {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 5]);
    }
    let bolt = scenario
        .add_spell_to_hand(P1, "Their Bolt", true)
        .with_mana_cost(mana_value(1))
        .id();
    let bear = scenario
        .add_creature_to_hand(P1, "Their Bear", 2, 2)
        .with_mana_cost(mana_value(2))
        .id();
    let ogre = scenario
        .add_creature_to_hand(P1, "Their Ogre", 4, 4)
        .with_mana_cost(mana_value(4))
        .id();
    let titan = scenario
        .add_creature_to_hand(P1, "Their Titan", 6, 6)
        .with_mana_cost(mana_value(6))
        .id();
    let land = scenario.add_land_to_hand(P1, "Their Land").id();
    let mindbender = scenario
        .add_creature_to_hand_from_oracle(P0, "Distended Mindbender", 5, 5, DISTENDED_MINDBENDER)
        .with_mana_cost(mana_value(0))
        .id();
    Mindbender {
        runner: scenario.build(),
        mindbender,
        bolt,
        bear,
        ogre,
        titan,
        land,
    }
}

/// Casts Distended Mindbender and passes until its hand choice is offered.
fn cast_mindbender(board: &mut Mindbender) -> (Vec<ObjectId>, usize) {
    let card_id = board.runner.state().objects[&board.mindbender].card_id;
    act(
        &mut board.runner,
        GameAction::CastSpell {
            object_id: board.mindbender,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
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
                assert_eq!(player, P0, "you choose");
                assert!(!up_to, "the choice is mandatory");
                return (cards, count);
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => act(
                &mut board.runner,
                GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Player(P1)),
                },
            ),
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut board.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("no hand choice: {:?}", board.runner.state().waiting_for);
}

#[test]
fn distended_mindbender_discards_one_small_nonland_and_one_big_card() {
    let mut board = mindbender();
    let (offered, count) = cast_mindbender(&mut board);
    assert_eq!(offered.len(), 5, "the whole revealed hand");
    assert_eq!(count, 2);
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.bear, board.titan],
        },
    );
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.bear), Zone::Graveyard);
    assert_eq!(zone(&board.runner, board.titan), Zone::Graveyard);
    for kept in [board.bolt, board.ogre, board.land] {
        assert_eq!(zone(&board.runner, kept), Zone::Hand);
    }
}

/// Control: a land, two small cards, two big cards, or one card when two can
/// be chosen are each refused; the choice stays pending.
#[test]
fn distended_mindbender_refuses_cards_outside_the_two_descriptions() {
    let mut board = mindbender();
    cast_mindbender(&mut board);
    for bad in [
        vec![board.land, board.ogre],
        vec![board.bolt, board.bear],
        vec![board.ogre, board.titan],
        vec![board.bolt],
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
            cards: vec![board.ogre, board.bolt],
        },
    );
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.bolt), Zone::Graveyard);
    assert_eq!(zone(&board.runner, board.ogre), Zone::Graveyard);
    assert_eq!(zone(&board.runner, board.titan), Zone::Hand);
}

/// Queen Kayla bin-Kroog's activated ability, verbatim Scryfall Oracle text.
const QUEEN_KAYLA: &str = "{4}, {T}: Discard all the cards in your hand, then draw that many \
cards. You may choose an artifact or creature card with mana value 1 you discarded this way, \
then do the same for artifact or creature cards with mana values 2 and 3. Return those cards \
to the battlefield. Activate only as a sorcery.";

struct Kayla {
    runner: GameRunner,
    kayla: ObjectId,
    /// The hand: an artifact (1), creatures (2, 2, 3, 4), an instant (1).
    relic: ObjectId,
    bear: ObjectId,
    second_bear: ObjectId,
    ape: ObjectId,
    ogre: ObjectId,
    bolt: ObjectId,
}

fn kayla() -> Kayla {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 10]);
    }
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    let kayla = scenario
        .add_creature_from_oracle(P0, "Queen Kayla bin-Kroog", 4, 4, QUEEN_KAYLA)
        .id();
    let relic = scenario
        .add_artifact_to_hand_from_oracle(P0, "Hand Relic", "")
        .with_mana_cost(mana_value(1))
        .id();
    let mut creature = |name: &str, mv: u32| {
        scenario
            .add_creature_to_hand(P0, name, 2, 2)
            .with_mana_cost(mana_value(mv))
            .id()
    };
    let bear = creature("Hand Bear", 2);
    let second_bear = creature("Hand Bear Two", 2);
    let ape = creature("Hand Ape", 3);
    let ogre = creature("Hand Ogre", 4);
    let bolt = scenario
        .add_spell_to_hand(P0, "Hand Bolt", true)
        .with_mana_cost(mana_value(1))
        .id();
    Kayla {
        runner: scenario.build(),
        kayla,
        relic,
        bear,
        second_bear,
        ape,
        ogre,
        bolt,
    }
}

/// Activates Queen Kayla and passes until the discarded-card choice is offered.
fn activate_kayla(board: &mut Kayla) -> Vec<ObjectId> {
    act(
        &mut board.runner,
        GameAction::ActivateAbility {
            source_id: board.kayla,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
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
                assert_eq!(player, P0);
                assert!(up_to, "each pick is a may");
                assert_eq!(count, 3, "mana values 1, 2 and 3");
                return cards;
            }
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut board.runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut board.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!(
        "no discarded-card choice: {:?}",
        board.runner.state().waiting_for
    );
}

#[test]
fn queen_kayla_returns_one_discarded_card_of_each_mana_value() {
    let mut board = kayla();
    let offered = activate_kayla(&mut board);
    for id in [board.relic, board.bear, board.ape] {
        assert!(offered.contains(&id), "{id:?} was discarded this way");
    }
    assert_eq!(board.runner.state().players[0].hand.len(), 6, "drew six");
    act(
        &mut board.runner,
        GameAction::SelectCards {
            cards: vec![board.relic, board.bear, board.ape],
        },
    );
    board.runner.advance_until_stack_empty();
    for id in [board.relic, board.bear, board.ape] {
        assert_eq!(zone(&board.runner, id), Zone::Battlefield);
    }
    for id in [board.second_bear, board.ogre, board.bolt] {
        assert_eq!(zone(&board.runner, id), Zone::Graveyard);
    }
}

/// Control: two cards of one mana value, a mana value 4 creature and an
/// instant are each refused; choosing none returns nothing.
#[test]
fn queen_kayla_refuses_cards_outside_one_per_mana_value() {
    let mut board = kayla();
    activate_kayla(&mut board);
    for bad in [
        vec![board.bear, board.second_bear],
        vec![board.ogre],
        vec![board.bolt],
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
    act(&mut board.runner, GameAction::SelectCards { cards: vec![] });
    board.runner.advance_until_stack_empty();
    for id in [
        board.relic,
        board.bear,
        board.second_bear,
        board.ape,
        board.ogre,
        board.bolt,
    ] {
        assert_eq!(zone(&board.runner, id), Zone::Graveyard, "nothing returns");
    }
}

/// Control: declining the "may" (where the engine asks it) returns nothing.
#[test]
fn queen_kayla_declining_returns_nothing() {
    let mut board = kayla();
    act(
        &mut board.runner,
        GameAction::ActivateAbility {
            source_id: board.kayla,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = false;
    for _ in 0..12 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                asked = true;
                act(
                    &mut board.runner,
                    GameAction::DecideOptionalEffect { accept: false },
                )
            }
            WaitingFor::ChooseFromZoneChoice { .. } => {
                asked = true;
                act(&mut board.runner, GameAction::SelectCards { cards: vec![] })
            }
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                act(&mut board.runner, GameAction::PassPriority)
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(asked, "the player is asked");
    for id in [
        board.relic,
        board.bear,
        board.second_bear,
        board.ape,
        board.ogre,
        board.bolt,
    ] {
        assert_eq!(zone(&board.runner, id), Zone::Graveyard, "nothing returns");
    }
}

// ---------------------------------------------------------------------------
// Stick Together
// ---------------------------------------------------------------------------

/// Stick Together, verbatim.
const STICK_TOGETHER: &str = "Each player chooses a party from among creatures they control, then sacrifices the rest. (To choose a party, choose up to one each of Cleric, Rogue, Warrior, and Wizard.)";

struct Party {
    runner: GameRunner,
    /// P0: a Cleric Wizard, two Wizards, two Rogues and a Soldier.
    cleric_wizard: ObjectId,
    wizard: ObjectId,
    second_wizard: ObjectId,
    rogue: ObjectId,
    second_rogue: ObjectId,
    soldier: ObjectId,
    /// P1: a Warrior and an Elf.
    warrior: ObjectId,
    elf: ObjectId,
}

fn party_board() -> Party {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut creature = |player, name: &str, subtypes: Vec<&str>| {
        scenario
            .add_creature(player, name, 2, 2)
            .with_subtypes(subtypes)
            .id()
    };
    let cleric_wizard = creature(P0, "Cleric Wizard", vec!["Human", "Cleric", "Wizard"]);
    let wizard = creature(P0, "Wizard", vec!["Wizard"]);
    let second_wizard = creature(P0, "Second Wizard", vec!["Wizard"]);
    let rogue = creature(P0, "Rogue", vec!["Rogue"]);
    let second_rogue = creature(P0, "Second Rogue", vec!["Rogue"]);
    let soldier = creature(P0, "Soldier", vec!["Soldier"]);
    let warrior = creature(P1, "Warrior", vec!["Warrior"]);
    let elf = creature(P1, "Elf", vec!["Elf"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Stick Together", false, STICK_TOGETHER)
        .id();
    let mut runner = scenario.build();
    drop(runner.cast(spell).resolve());
    Party {
        runner,
        cleric_wizard,
        wizard,
        second_wizard,
        rogue,
        second_rogue,
        soldier,
        warrior,
        elf,
    }
}

/// The keep prompt's chooser, eligible creatures and bounds.
fn party_prompt(runner: &GameRunner) -> (engine::types::player::PlayerId, Vec<ObjectId>, usize) {
    match &runner.state().waiting_for {
        WaitingFor::KeepExactPermanentsChoice {
            player,
            eligible,
            required_count,
            minimum_count,
            keeper_slots,
            ..
        } => {
            assert_eq!(*minimum_count, Some(0), "every party slot is up to one");
            assert_eq!(keeper_slots.as_ref().map(Vec::len), Some(4));
            (*player, eligible.clone(), *required_count)
        }
        other => panic!("expected the party prompt, got {other:?}"),
    }
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 700.8d + CR 701.21a: each player, in turn order, keeps up to one
/// Cleric, Rogue, Warrior and Wizard, then every unchosen creature is
/// sacrificed. A creature with no party type can't be kept.
#[test]
fn stick_together_keeps_one_party_per_player_and_sacrifices_the_rest() {
    let mut b = party_board();
    let (player, eligible, max) = party_prompt(&b.runner);
    assert_eq!(player, P0);
    assert_eq!(max, 4);
    assert!(
        !eligible.contains(&b.soldier),
        "a Soldier fills no party slot"
    );
    assert_eq!(eligible.len(), 5);

    // CR 700.8b: the Cleric Wizard fills the Cleric slot, so a Wizard still fits.
    act(
        &mut b.runner,
        GameAction::ChooseKeptPermanents {
            kept: vec![b.cleric_wizard, b.wizard, b.rogue],
        },
    );
    let (player, eligible, _) = party_prompt(&b.runner);
    assert_eq!(player, P1);
    assert_eq!(eligible, vec![b.warrior]);
    act(
        &mut b.runner,
        GameAction::ChooseKeptPermanents {
            kept: vec![b.warrior],
        },
    );
    b.runner.advance_until_stack_empty();

    for kept in [b.cleric_wizard, b.wizard, b.rogue, b.warrior] {
        assert_eq!(zone_of(&b.runner, kept), Zone::Battlefield);
    }
    for gone in [b.second_wizard, b.second_rogue, b.soldier, b.elf] {
        assert_eq!(zone_of(&b.runner, gone), Zone::Graveyard);
    }
}

/// Control: two creatures can't fill one slot, a creature with two party types
/// fills only one of them (CR 700.8b), and a party may be empty.
#[test]
fn stick_together_refuses_a_party_with_two_creatures_in_one_slot() {
    let mut b = party_board();
    for kept in [
        vec![b.rogue, b.second_rogue],
        vec![b.cleric_wizard, b.wizard, b.second_wizard],
        vec![b.soldier],
        vec![b.rogue, b.rogue],
    ] {
        assert!(
            b.runner
                .act(GameAction::ChooseKeptPermanents { kept: kept.clone() })
                .is_err(),
            "{kept:?} is not a party"
        );
        assert_eq!(party_prompt(&b.runner).0, P0, "the prompt stays open");
    }
    act(
        &mut b.runner,
        GameAction::ChooseKeptPermanents { kept: vec![] },
    );
    act(
        &mut b.runner,
        GameAction::ChooseKeptPermanents { kept: vec![] },
    );
    b.runner.advance_until_stack_empty();
    for gone in [
        b.cleric_wizard,
        b.wizard,
        b.second_wizard,
        b.rogue,
        b.second_rogue,
        b.soldier,
        b.warrior,
        b.elf,
    ] {
        assert_eq!(zone_of(&b.runner, gone), Zone::Graveyard);
    }
}

/// Volcano Hellion {2}{R}{R} Creature — Hellion 6/5, verbatim Scryfall Oracle text.
const VOLCANO_HELLION: &str = "Echo {X}, where X is your life total. (At the beginning of your \
upkeep, if this came under your control since the beginning of your last upkeep, sacrifice it \
unless you pay its echo cost.)\nWhen this creature enters, it deals an amount of damage of your \
choice to you and target creature. The damage can't be prevented.";

struct Hellion {
    runner: GameRunner,
    hellion: ObjectId,
    ogre: ObjectId,
}

/// Casts Volcano Hellion at the opponent's 4/4 and answers the damage choice
/// with `amount`; you control `mountains` untapped Mountains.
fn hellion(amount: &str, mountains: usize) -> Hellion {
    use engine::types::ability::{ChoiceType, TargetRef};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P1, &["Their Card"; 6]);
    scenario.with_library_top(P0, &["Your Card"; 6]);
    let ogre = scenario.add_creature(P1, "Ogre", 4, 4).id();
    for _ in 0..mountains {
        scenario.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    }
    let hellion = {
        let mut card = scenario.add_creature_to_hand(P0, "Volcano Hellion", 6, 5);
        card.with_mana_cost(mana_value(0));
        card.from_oracle_text_with_keywords(&["echo"], VOLCANO_HELLION);
        card.id()
    };
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&hellion].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: hellion,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut chosen = false;
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => act(
                &mut runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(ogre)),
                },
            ),
            WaitingFor::NamedChoice {
                player,
                choice_type,
                ..
            } => {
                assert_eq!(player, P0, "you choose the amount");
                assert!(
                    matches!(
                        choice_type,
                        ChoiceType::NumberRange {
                            min: 0,
                            max: None,
                            ..
                        }
                    ),
                    "any number, zero included: {choice_type:?}"
                );
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: amount.to_string(),
                    },
                );
                chosen = true;
            }
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                if chosen && runner.state().stack.is_empty() {
                    break;
                }
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(chosen, "the damage amount was never asked");
    runner.advance_until_stack_empty();
    Hellion {
        runner,
        hellion,
        ogre,
    }
}

/// Moves to your next upkeep and returns the echo payment the trigger asks
/// for, as generic mana.
fn hellion_echo_prompt(board: &mut Hellion) -> u32 {
    use engine::types::ability::AbilityCost;
    let state = board.runner.state_mut();
    state.turn_number += 1;
    state.phase = Phase::Untap;
    state.active_player = P0;
    state.priority_player = P0;
    state.waiting_for = WaitingFor::Priority { player: P0 };
    board.runner.auto_advance_to_main_phase();
    board.runner.advance_until_stack_empty();
    let WaitingFor::UnlessPayment { cost, .. } = board.runner.state().waiting_for.clone() else {
        panic!(
            "expected the echo payment, got {:?}",
            board.runner.state().waiting_for
        );
    };
    match cost {
        AbilityCost::Mana {
            cost: ManaCost::Cost { shards, generic },
        } if shards.is_empty() => generic,
        other => panic!("expected a generic echo cost, got {other:?}"),
    }
}

/// You choose 3: you and the Ogre each take 3. At your next upkeep the echo
/// costs your life total, 17; declining sacrifices the Hellion.
#[test]
fn volcano_hellion_deals_the_chosen_amount_to_both_and_echo_costs_life_total() {
    let mut board = hellion("3", 0);
    assert_eq!(life(&board.runner), 17, "you take the chosen amount");
    assert_eq!(board.runner.state().objects[&board.ogre].damage_marked, 3);
    assert_eq!(zone(&board.runner, board.ogre), Zone::Battlefield);
    assert_eq!(hellion_echo_prompt(&mut board), 17, "X is your life total");
    act(&mut board.runner, GameAction::PayUnlessCost { pay: false });
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.hellion), Zone::Graveyard);
}

/// Choosing 4 kills the 4/4; with your life at 2 the echo costs {2}, and two
/// Mountains pay it, so the Hellion stays.
#[test]
fn volcano_hellion_lethal_choice_and_paid_echo_at_low_life() {
    let mut board = hellion("4", 2);
    assert_eq!(life(&board.runner), 16);
    assert_eq!(zone(&board.runner, board.ogre), Zone::Graveyard);
    board.runner.state_mut().players[0].life = 2;
    assert_eq!(
        hellion_echo_prompt(&mut board),
        2,
        "X follows the life total"
    );
    act(&mut board.runner, GameAction::PayUnlessCost { pay: true });
    for _ in 0..6 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::ManaPayment { .. } => act(&mut board.runner, GameAction::PassPriority),
            _ => break,
        }
    }
    board.runner.advance_until_stack_empty();
    assert_eq!(zone(&board.runner, board.hellion), Zone::Battlefield);
    let untapped_lands = board.runner.state().battlefield.iter().filter(|id| {
        let obj = &board.runner.state().objects[id];
        obj.controller == P0 && obj.name != "Volcano Hellion" && !obj.tapped
    });
    assert_eq!(untapped_lands.count(), 0, "both Mountains paid the echo");
}
