//! Cobertura 26/12, faixa A (jogadores e escolhas), bloco 24: cartas que
//! completam um precon. Cada teste joga a carta pelo motor com o texto Oracle
//! verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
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

fn free() -> ManaCost {
    ManaCost::Cost {
        generic: 0,
        shards: vec![],
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> Vec<GameEvent> {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    )
}

// ---------------------------------------------------------------------------
// Seize the Spotlight {2}{R} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SEIZE_THE_SPOTLIGHT: &str = "Each opponent chooses fame or fortune. For each player who \
chose fame, gain control of a creature that player controls until end of turn. Untap those \
creatures and they gain haste until end of turn. For each player who chose fortune, you draw a \
card and create a Treasure token.";

struct SpotlightBoard {
    runner: GameRunner,
    spell: ObjectId,
    /// P1's two creatures, both tapped.
    p1: [ObjectId; 2],
    /// P2's creature, tapped.
    p2: ObjectId,
}

fn spotlight_board() -> SpotlightBoard {
    let mut sc = GameScenario::new_n_player(3, 24);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Seize the Spotlight", false, SEIZE_THE_SPOTLIGHT)
        .with_mana_cost(free())
        .id();
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let vanguard = sc.add_creature(P2, "Elite Vanguard", 2, 1).id();
    for _ in 0..3 {
        sc.add_card_to_library_top(P0, "Island");
    }
    let mut runner = sc.build();
    for id in [bears, giant, vanguard] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    SpotlightBoard {
        runner,
        spell,
        p1: [bears, giant],
        p2: vanguard,
    }
}

/// Cast Seize the Spotlight and answer each opponent's ballot in turn order
/// (CR 701.38a); then answer each "a creature that player controls" choice
/// with the first of `picks` that is offered. Returns every event.
fn cast_seize(
    board: &mut SpotlightBoard,
    ballots: &[(PlayerId, &str)],
    picks: &[ObjectId],
) -> Vec<GameEvent> {
    let mut seen = cast(&mut board.runner, board.spell);
    let mut ballots = ballots.iter();
    for _ in 0..32 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { player, .. } => {
                let &(voter, choice) = ballots.next().expect("an unexpected ballot");
                assert_eq!(player, voter, "CR 701.38a: votes proceed in turn order");
                seen.extend(act(
                    &mut board.runner,
                    GameAction::ChooseOption {
                        choice: choice.to_string(),
                    },
                ));
            }
            // CR 608.2d: P0 chooses the creature while the control change is
            // applied, from the fame player's creatures only.
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the caster chooses the creature");
                let pick = *picks
                    .iter()
                    .find(|id| cards.contains(id))
                    .unwrap_or_else(|| panic!("no pick among {cards:?}"));
                let owner = board.runner.state().objects[&pick].controller;
                assert!(
                    cards
                        .iter()
                        .all(|id| board.runner.state().objects[id].controller == owner),
                    "only one fame player's creatures are offered"
                );
                seen.extend(act(
                    &mut board.runner,
                    GameAction::SelectCards { cards: vec![pick] },
                ));
            }
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => {
                assert!(ballots.next().is_none(), "every opponent votes");
                return seen;
            }
            WaitingFor::Priority { .. } => {
                seen.extend(act(&mut board.runner, GameAction::PassPriority))
            }
            other => panic!("unexpected prompt: {other:?} (picks {picks:?})"),
        }
    }
    panic!("the spell never resolved");
}

fn controller(runner: &GameRunner, id: ObjectId) -> PlayerId {
    runner.state().objects[&id].controller
}

fn treasures(runner: &GameRunner, player: PlayerId) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let object = &runner.state().objects[id];
            object.controller == player && object.name == "Treasure"
        })
        .count()
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn untapped_with_haste(runner: &GameRunner, id: ObjectId) -> bool {
    let object = &runner.state().objects[&id];
    !object.tapped && object.has_keyword(&Keyword::Haste)
}

#[test]
fn seize_the_spotlight_fame_takes_one_creature_fortune_draws_and_makes_treasure() {
    let mut board = spotlight_board();
    let [bears, giant] = board.p1;
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(&mut board, &[(P1, "fame"), (P2, "fortune")], &[giant]);
    let runner = &board.runner;
    // CR 608.2e: the fame seat loses exactly the one creature P0 chose, which
    // P0 untaps and gives haste.
    assert_eq!(controller(runner, giant), P0);
    assert!(untapped_with_haste(runner, giant));
    assert_eq!(
        controller(runner, bears),
        P1,
        "only one creature changes control"
    );
    assert!(runner.state().objects[&bears].tapped);
    assert_eq!(
        controller(runner, board.p2),
        P2,
        "the fortune seat keeps its creature"
    );
    assert!(runner.state().objects[&board.p2].tapped);
    // The fortune seat: P0 draws one card and creates one Treasure.
    assert_eq!(
        hand_size(runner, P0),
        hand_before + 1 - 1,
        "Seize left the hand, one card drawn"
    );
    assert_eq!(treasures(runner, P0), 1);
}

#[test]
fn seize_the_spotlight_two_fortunes_draw_two_and_take_nothing() {
    let mut board = spotlight_board();
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(&mut board, &[(P1, "fortune"), (P2, "fortune")], &[]);
    let runner = &board.runner;
    for id in board.p1.into_iter().chain([board.p2]) {
        assert_ne!(controller(runner, id), P0, "no fame, no control change");
        assert!(runner.state().objects[&id].tapped);
    }
    assert_eq!(hand_size(runner, P0), hand_before - 1 + 2);
    assert_eq!(treasures(runner, P0), 2);
}

#[test]
fn seize_the_spotlight_two_fames_take_one_creature_from_each() {
    let mut board = spotlight_board();
    let [bears, giant] = board.p1;
    let vanguard = board.p2;
    let hand_before = hand_size(&board.runner, P0);
    cast_seize(
        &mut board,
        &[(P1, "fame"), (P2, "fame")],
        &[bears, vanguard],
    );
    let runner = &board.runner;
    assert_eq!(controller(runner, bears), P0);
    assert_eq!(controller(runner, board.p2), P0);
    assert!(untapped_with_haste(runner, bears));
    assert!(untapped_with_haste(runner, board.p2));
    assert_eq!(controller(runner, giant), P1);
    assert!(runner.state().objects[&giant].tapped);
    assert_eq!(
        hand_size(runner, P0),
        hand_before - 1,
        "no fortune, no draw"
    );
    assert_eq!(treasures(runner, P0), 0);
}

// ---------------------------------------------------------------------------
// Conundrum Sphinx {2}{U}{U} Creature — Sphinx 4/4, verbatim Scryfall Oracle
// text.
// ---------------------------------------------------------------------------

const CONUNDRUM_SPHINX: &str = "Flying\nWhenever this creature attacks, each player chooses a \
card name. Then each player reveals the top card of their library. If the card a player \
revealed has the name they chose, that player puts it into their hand. If it doesn't, that \
player puts it on the bottom of their library.";

/// P0 attacks P1 with Conundrum Sphinx. Each player's library is a filler
/// card under `tops[i]`; each player names `names[i]` when asked, in turn
/// order. Returns the runner and every player's top card.
fn sphinx_attacks(tops: [&str; 3], names: [&str; 3]) -> (GameRunner, [ObjectId; 3]) {
    let mut sc = GameScenario::new_n_player(3, 25);
    sc.at_phase(Phase::PreCombatMain);
    let sphinx = sc
        .add_creature_from_oracle(P0, "Conundrum Sphinx", 4, 4, CONUNDRUM_SPHINX)
        .id();
    let mut top_ids = [ObjectId(0); 3];
    for (i, player) in [P0, P1, P2].into_iter().enumerate() {
        sc.add_card_to_library_top(player, &format!("Filler {i}"));
        top_ids[i] = sc.add_card_to_library_top(player, tops[i]);
    }
    let mut runner = sc.build();
    runner.state_mut().all_card_names =
        std::sync::Arc::from(["Island", "Mountain", "Forest"].map(str::to_string));
    {
        let obj = runner.state_mut().objects.get_mut(&sphinx).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(sphinx, engine::game::combat::AttackTarget::Player(P1))])
        .expect("DeclareAttackers should succeed");
    let mut asked = Vec::new();
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                let seat = [P0, P1, P2].iter().position(|p| *p == player).unwrap();
                asked.push(player);
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: names[seat].to_string(),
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
    // CR 101.4: every player chooses, in turn order from the active player.
    assert_eq!(asked, vec![P0, P1, P2], "each player chooses a card name");
    (runner, top_ids)
}

fn library_bottom(runner: &GameRunner, player: PlayerId) -> ObjectId {
    let library = &runner.state().players[player.0 as usize].library;
    *library.last().expect("a library card")
}

#[test]
fn conundrum_sphinx_each_player_keeps_only_a_card_with_their_own_chosen_name() {
    // P0 names Mountain and reveals Island: bottom. P1 names Island and reveals
    // Mountain — the name P0 chose, not P1's own: bottom. P2 names Forest and
    // reveals Forest: hand.
    let (runner, tops) = sphinx_attacks(
        ["Island", "Mountain", "Forest"],
        ["Mountain", "Island", "Forest"],
    );
    let state = runner.state();
    assert_eq!(state.objects[&tops[0]].zone, Zone::Library);
    assert_eq!(library_bottom(&runner, P0), tops[0]);
    assert_eq!(state.objects[&tops[1]].zone, Zone::Library);
    assert_eq!(library_bottom(&runner, P1), tops[1]);
    assert_eq!(state.objects[&tops[2]].zone, Zone::Hand);
    assert!(state.players[2].hand.contains(&tops[2]));
}

#[test]
fn conundrum_sphinx_every_player_who_names_their_top_card_draws_it() {
    // Control: each player names exactly the card on top of their library.
    let (runner, tops) = sphinx_attacks(
        ["Island", "Mountain", "Forest"],
        ["Island", "Mountain", "Forest"],
    );
    let state = runner.state();
    for (i, player) in [P0, P1, P2].into_iter().enumerate() {
        assert_eq!(state.objects[&tops[i]].zone, Zone::Hand, "{player:?}");
        assert!(state.players[i].hand.contains(&tops[i]));
    }
}

// ---------------------------------------------------------------------------
// Breeches, Brazen Plunderer {2}{R} Legendary Creature — Goblin Pirate 3/3,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const BREECHES: &str = "Menace\nWhenever one or more Pirates you control deal damage to your \
opponents, exile the top card of each of those opponents' libraries. You may play those cards \
this turn, and you may spend mana as though it were mana of any color to cast those spells.\n\
Partner (You can have two commanders if both have partner.)";

struct BreechesCombat {
    runner: GameRunner,
    /// The top card of each opponent's library (P1, P2), both lands.
    tops: [ObjectId; 2],
}

/// P0's Breeches attacks P1; P0's second Pirate attacks `pirate_defender`.
/// Neither is blocked, so both deal combat damage in one batch (CR 510.2).
fn breeches_combat(pirate_defender: PlayerId) -> BreechesCombat {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::CoreType;
    let mut sc = GameScenario::new_n_player(3, 26);
    sc.at_phase(Phase::PreCombatMain);
    let breeches = sc
        .add_creature_from_oracle(P0, "Breeches, Brazen Plunderer", 3, 3, BREECHES)
        .with_subtypes(vec!["Goblin", "Pirate"])
        .id();
    let pirate = sc
        .add_creature(P0, "Deckhand", 1, 1)
        .with_subtypes(vec!["Human", "Pirate"])
        .id();
    let mut tops = [ObjectId(0); 2];
    for (i, player) in [P1, P2].into_iter().enumerate() {
        sc.add_card_to_library_top(player, &format!("Filler {i}"));
        tops[i] = sc.add_card_to_library_top(player, &format!("Plundered Land {i}"));
    }
    let mut runner = sc.build();
    for id in tops {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .card_types
            .core_types = vec![CoreType::Land];
    }
    for id in [breeches, pirate] {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (breeches, AttackTarget::Player(P1)),
            (pirate, AttackTarget::Player(pirate_defender)),
        ])
        .expect("DeclareAttackers should succeed");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. }
                if runner.state().stack.is_empty()
                    && runner.state().phase == Phase::PostCombatMain =>
            {
                break
            }
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            WaitingFor::DeclareBlockers { .. } => {
                act(
                    &mut runner,
                    GameAction::DeclareBlockers {
                        assignments: vec![],
                    },
                );
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    BreechesCombat { runner, tops }
}

fn plays_from_exile_with_any_color(runner: &GameRunner, card: ObjectId) -> bool {
    use engine::types::ability::{CastingPermission, Duration};
    runner.state().objects[&card]
        .casting_permissions
        .iter()
        .any(|permission| {
            matches!(
                permission,
                CastingPermission::PlayFromExile {
                    duration: Duration::UntilEndOfTurn,
                    granted_to,
                    mana_spend_permission: Some(_),
                    ..
                } if *granted_to == P0
            )
        })
}

#[test]
fn breeches_exiles_the_top_card_of_each_damaged_opponent_and_you_may_play_them() {
    // CR 603.2c: one trigger for the batch; both P1 and P2 were dealt damage
    // by Pirates, so the top card of each of their libraries is exiled.
    let BreechesCombat { mut runner, tops } = breeches_combat(P2);
    assert_eq!(runner.state().players[1].life, 17);
    assert_eq!(runner.state().players[2].life, 19);
    for card in tops {
        assert_eq!(runner.state().objects[&card].zone, Zone::Exile);
        assert!(
            plays_from_exile_with_any_color(&runner, card),
            "P0 may play {card:?} this turn"
        );
    }
    // "You may play those cards this turn": P0 plays P2's exiled land.
    let card_id = runner.state().objects[&tops[1]].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: tops[1],
            card_id,
        },
    );
    let land = &runner.state().objects[&tops[1]];
    assert_eq!(land.zone, Zone::Battlefield);
    assert_eq!(land.controller, P0);
}

#[test]
fn breeches_leaves_the_library_of_an_opponent_no_pirate_damaged() {
    // Control: both Pirates hit P1, so only P1's top card is exiled; P2 was
    // not dealt damage and keeps their library intact.
    let BreechesCombat { runner, tops } = breeches_combat(P1);
    assert_eq!(runner.state().players[1].life, 16);
    assert_eq!(runner.state().players[2].life, 20);
    assert_eq!(runner.state().objects[&tops[0]].zone, Zone::Exile);
    assert!(plays_from_exile_with_any_color(&runner, tops[0]));
    assert_eq!(runner.state().objects[&tops[1]].zone, Zone::Library);
    assert_eq!(runner.state().players[2].library.front(), Some(&tops[1]));
}

// ---------------------------------------------------------------------------
// Augusta, Order Returned {2}{W} Legendary Creature — Spirit Advisor 1/3,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const AUGUSTA: &str = "Flying, vigilance\nWhenever Augusta attacks, each player exiles a card \
from their graveyard. When one or more nonland cards are exiled this way, put that many +1/+1 \
counters on target attacking creature.";

/// Graveyard contents for P0, P1 and P2: `true` is a nonland card.
/// Returns the runner, Augusta, the graveyard cards and the size of each
/// batch of +1/+1 counters put on Augusta.
fn augusta_attacks(
    graveyards: [Option<bool>; 3],
) -> (GameRunner, ObjectId, Vec<ObjectId>, Vec<u32>) {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 27);
    sc.at_phase(Phase::PreCombatMain);
    let augusta = sc
        .add_creature_from_oracle(P0, "Augusta, Order Returned", 1, 3, AUGUSTA)
        .id();
    let mut cards = Vec::new();
    for (i, player) in [P0, P1, P2].into_iter().enumerate() {
        match graveyards[i] {
            Some(true) => cards.push(
                sc.add_spell_to_graveyard(player, &format!("Spent {i}"), false)
                    .id(),
            ),
            Some(false) => cards.push(
                sc.add_land_to_graveyard(player, &format!("Old Land {i}"))
                    .id(),
            ),
            None => {}
        }
    }
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&augusta).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(augusta, AttackTarget::Player(P1))])
        .expect("DeclareAttackers should succeed");
    let mut events = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                // CR 603.12: the reflexive is put on the stack only after every
                // player has exiled a card.
                for card in &cards {
                    assert_eq!(runner.state().objects[card].zone, Zone::Exile);
                }
                events.extend(act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![engine::types::ability::TargetRef::Object(augusta)],
                    },
                ));
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let batches = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::CounterAdded {
                object_id, count, ..
            } if *object_id == augusta => Some(*count),
            _ => None,
        })
        .collect();
    (runner, augusta, cards, batches)
}

fn plus_one_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    use engine::types::counter::CounterType;
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn augusta_counts_every_players_nonland_card_exiled_in_one_reflexive_trigger() {
    // P0 exiles a sorcery, P1 a land, P2 a sorcery: one reflexive trigger
    // (CR 603.12) puts two +1/+1 counters on the attacking Augusta.
    let (runner, augusta, cards, batches) = augusta_attacks([Some(true), Some(false), Some(true)]);
    for card in &cards {
        assert_eq!(runner.state().objects[card].zone, Zone::Exile);
    }
    assert_eq!(batches, vec![2], "one reflexive trigger puts both counters");
    assert_eq!(plus_one_counters(&runner, augusta), 2);
}

#[test]
fn augusta_puts_no_counters_when_only_lands_are_exiled() {
    // Control: P0 has an empty graveyard; P1 and P2 exile lands. No nonland
    // card was exiled, so there is no reflexive trigger.
    let (runner, augusta, cards, batches) = augusta_attacks([None, Some(false), Some(false)]);
    for card in &cards {
        assert_eq!(runner.state().objects[card].zone, Zone::Exile);
    }
    assert!(batches.is_empty());
    assert_eq!(plus_one_counters(&runner, augusta), 0);
}

// ---------------------------------------------------------------------------
// Selective Obliteration {5}{B}{B} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const SELECTIVE_OBLITERATION: &str = "Each player chooses a color. Then exile each permanent \
unless it's colorless or it's only the color its controller chose.";

/// The permanents of one Selective Obliteration table.
struct ObliterationTable {
    white_p0: ObjectId,
    azorius_p0: ObjectId,
    red_p0: ObjectId,
    colorless_p0: ObjectId,
    red_p1: ObjectId,
    white_p1: ObjectId,
    land_p2: ObjectId,
    green_p2: ObjectId,
}

/// P0 casts Selective Obliteration; each player answers `colors[seat]`.
/// Returns the runner, the table and the players asked, in order.
fn obliterate(colors: [&str; 3]) -> (GameRunner, ObliterationTable, Vec<PlayerId>) {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 25);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Selective Obliteration", false, SELECTIVE_OBLITERATION)
        .with_mana_cost(free())
        .id();
    let mut creature = |sc: &mut GameScenario, player, name: &str, colors: Vec<ManaColor>| {
        sc.add_creature(player, name, 2, 2).with_color(colors).id()
    };
    let table = ObliterationTable {
        white_p0: creature(&mut sc, P0, "White Knight", vec![ManaColor::White]),
        azorius_p0: creature(
            &mut sc,
            P0,
            "Azorius Guard",
            vec![ManaColor::White, ManaColor::Blue],
        ),
        red_p0: creature(&mut sc, P0, "Red Brute", vec![ManaColor::Red]),
        colorless_p0: creature(&mut sc, P0, "Steel Golem", vec![]),
        red_p1: creature(&mut sc, P1, "Red Raider", vec![ManaColor::Red]),
        white_p1: creature(&mut sc, P1, "White Squire", vec![ManaColor::White]),
        land_p2: sc.add_basic_land(P2, ManaColor::Green),
        green_p2: creature(&mut sc, P2, "Green Bear", vec![ManaColor::Green]),
    };
    let mut runner = sc.build();
    cast(&mut runner, spell);
    let mut asked = Vec::new();
    for _ in 0..32 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                let seat = [P0, P1, P2].iter().position(|p| *p == player).unwrap();
                asked.push(player);
                act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: colors[seat].to_string(),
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
    (runner, table, asked)
}

#[test]
fn selective_obliteration_spares_only_colorless_and_each_controllers_own_color() {
    // P0 chooses white, P1 red, P2 blue. P1's white creature is the color P0
    // chose, not its own controller's: exiled. P2's green creature is not
    // the blue P2 chose: exiled. The two-color creature is not ONLY white.
    let (runner, t, asked) = obliterate(["White", "Red", "Blue"]);
    // CR 101.4: every player chooses, in turn order from the active player.
    assert_eq!(asked, vec![P0, P1, P2]);
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    for kept in [t.white_p0, t.colorless_p0, t.red_p1, t.land_p2] {
        assert_eq!(zone(kept), Zone::Battlefield, "{kept:?} stays");
    }
    for gone in [t.azorius_p0, t.red_p0, t.white_p1, t.green_p2] {
        assert_eq!(zone(gone), Zone::Exile, "{gone:?} is exiled");
    }
}

#[test]
fn selective_obliteration_keeps_every_permanent_of_its_controllers_color() {
    // Control: P2 now chooses green, so its green creature stays as well;
    // the rest of the table is unchanged.
    let (runner, t, _) = obliterate(["White", "Red", "Green"]);
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    for kept in [t.white_p0, t.colorless_p0, t.red_p1, t.land_p2, t.green_p2] {
        assert_eq!(zone(kept), Zone::Battlefield, "{kept:?} stays");
    }
    for gone in [t.azorius_p0, t.red_p0, t.white_p1] {
        assert_eq!(zone(gone), Zone::Exile, "{gone:?} is exiled");
    }
}

// ---------------------------------------------------------------------------
// Anrakyr the Traveller {4}{B} Legendary Artifact Creature — Necron 4/4,
// verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ANRAKYR: &str = "Lord of the Pyrrhian Legions — Whenever Anrakyr the Traveller attacks, \
you may cast an artifact spell from your hand or graveyard by paying life equal to its mana \
value rather than paying its mana cost.";

struct AnrakyrBoard {
    hand_relic: ObjectId,
    graveyard_relic: ObjectId,
    hand_creature: ObjectId,
    rival_relic: ObjectId,
}

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        generic: n,
        shards: vec![],
    }
}

/// Anrakyr attacks P1 in a three-player game. P0 holds a 3-mana artifact and a
/// creature card, has a 2-mana artifact in the graveyard; P2 has an artifact
/// in their graveyard. Returns the runner at the cast choice.
fn anrakyr_attacks() -> (GameRunner, AnrakyrBoard) {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let anrakyr = sc
        .add_creature_from_oracle(P0, "Anrakyr the Traveller", 4, 4, ANRAKYR)
        .id();
    let hand_relic = sc
        .add_artifact_to_hand_from_oracle(P0, "Hand Relic", "")
        .with_mana_cost(generic(3))
        .id();
    let hand_creature = sc
        .add_creature_to_hand(P0, "Hand Bear", 2, 2)
        .with_mana_cost(generic(2))
        .id();
    let graveyard_relic = sc
        .add_artifact_to_graveyard(P0, "Buried Relic")
        .with_mana_cost(generic(2))
        .id();
    let rival_relic = sc
        .add_artifact_to_graveyard(P2, "Rival Relic")
        .with_mana_cost(generic(1))
        .id();
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&anrakyr).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(anrakyr, AttackTarget::Player(P1))])
        .expect("DeclareAttackers should succeed");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { .. } => break,
            WaitingFor::OptionalEffectChoice { .. } => {
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                );
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt before the cast choice: {other:?}"),
        }
    }
    (
        runner,
        AnrakyrBoard {
            hand_relic,
            graveyard_relic,
            hand_creature,
            rival_relic,
        },
    )
}

fn offered_cards(runner: &GameRunner) -> Vec<ObjectId> {
    match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { cards, .. } => cards.clone(),
        other => panic!("expected the cast choice, got {other:?}"),
    }
}

fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt while resolving: {other:?}"),
        }
    }
}

#[test]
fn anrakyr_casts_an_artifact_from_the_graveyard_for_life_equal_to_its_mana_value() {
    let (mut runner, board) = anrakyr_attacks();
    let mut offered = offered_cards(&runner);
    offered.sort();
    let mut expected = vec![board.hand_relic, board.graveyard_relic];
    expected.sort();
    // CR 400.1: only P0's own artifacts, from their hand and their graveyard.
    assert_eq!(offered, expected);
    assert!(!offered.contains(&board.hand_creature));
    assert!(!offered.contains(&board.rival_relic));

    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![board.graveyard_relic],
        },
    );
    // CR 118.9 + CR 119.4: 2 life paid instead of {2}.
    assert_eq!(runner.state().players[0].life, 18);
    assert_eq!(
        runner.state().objects[&board.graveyard_relic].zone,
        Zone::Stack
    );
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&board.graveyard_relic].zone,
        Zone::Battlefield
    );
    assert_eq!(runner.state().objects[&board.hand_relic].zone, Zone::Hand);
}

#[test]
fn anrakyr_casts_an_artifact_from_hand_for_life_and_declining_casts_nothing() {
    let (mut runner, board) = anrakyr_attacks();
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![board.hand_relic],
        },
    );
    assert_eq!(runner.state().players[0].life, 17);
    resolve_stack(&mut runner);
    assert_eq!(
        runner.state().objects[&board.hand_relic].zone,
        Zone::Battlefield
    );
    assert_eq!(
        runner.state().objects[&board.graveyard_relic].zone,
        Zone::Graveyard
    );

    // Control: choosing nothing casts nothing and costs no life.
    let (mut runner, board) = anrakyr_attacks();
    act(&mut runner, GameAction::SelectCards { cards: vec![] });
    resolve_stack(&mut runner);
    assert_eq!(runner.state().players[0].life, 20);
    assert_eq!(runner.state().objects[&board.hand_relic].zone, Zone::Hand);
    assert_eq!(
        runner.state().objects[&board.graveyard_relic].zone,
        Zone::Graveyard
    );
}

// ---------------------------------------------------------------------------
// Mutalith Vortex Beast {4}{R} Creature — Mutant Beast 5/5, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const MUTALITH_VORTEX_BEAST: &str = "Trample\nWarp Vortex — When this creature enters, flip a \
coin for each opponent you have. For each flip you win, draw a card. For each flip you lose, \
this creature deals 3 damage to that player.";

const P3: PlayerId = PlayerId(3);

/// Makes the next coin flips come out as `outcomes` (true = won).
fn pin_flips(runner: &mut GameRunner, outcomes: &[bool]) {
    use engine::types::game_state::{GameRng, RandomDraw};
    use rand::Rng;
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("a seed yields the requested flips");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// P0 casts Mutalith Vortex Beast in a four-player game; its enters trigger
/// resolves with the flips pinned to `outcomes`. Returns the runner and the
/// flip results in the order they happened.
fn mutalith_enters(outcomes: &[bool]) -> (GameRunner, Vec<(PlayerId, bool)>) {
    let mut sc = GameScenario::new_n_player(4, 41);
    sc.at_phase(Phase::PreCombatMain);
    let beast = sc
        .add_creature_to_hand_from_oracle(P0, "Mutalith Vortex Beast", 5, 5, MUTALITH_VORTEX_BEAST)
        .with_mana_cost(free())
        .id();
    for i in 0..5 {
        sc.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = sc.build();
    cast(&mut runner, beast);
    act(&mut runner, GameAction::PassPriority);
    let mut flips = Vec::new();
    let mut pinned = false;
    for _ in 0..40 {
        if !pinned
            && runner.state().stack.len() == 1
            && runner.state().objects[&beast].zone == Zone::Battlefield
        {
            pin_flips(&mut runner, outcomes);
            pinned = true;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                for event in act(&mut runner, GameAction::PassPriority) {
                    if let GameEvent::CoinFlipped { player_id, won } = event {
                        flips.push((player_id, won));
                    }
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(pinned, "the enters trigger went on the stack");
    (runner, flips)
}

#[test]
fn mutalith_vortex_beast_flips_once_per_opponent_and_damages_only_losers() {
    let (runner, flips) = mutalith_enters(&[true, false, false]);
    // CR 705.1: one coin per opponent, each flipped by Mutalith's controller.
    assert_eq!(flips, vec![(P0, true), (P0, false), (P0, false)]);
    let life = |p: PlayerId| runner.state().players[p.0 as usize].life;
    // Opponents in turn order from P0: the won flip was P1's coin, the lost
    // ones P2's and P3's — 3 damage to each of those players, none to P1.
    assert_eq!(life(P1), 20);
    assert_eq!(life(P2), 17);
    assert_eq!(life(P3), 17);
    assert_eq!(life(P0), 20);
    assert_eq!(hand_size(&runner, P0), 1);
}

#[test]
fn mutalith_vortex_beast_draws_for_every_won_flip_and_deals_no_damage() {
    let (runner, flips) = mutalith_enters(&[true, true, true]);
    assert_eq!(flips.len(), 3);
    let life = |p: PlayerId| runner.state().players[p.0 as usize].life;
    for p in [P1, P2, P3] {
        assert_eq!(life(p), 20);
    }
    assert_eq!(hand_size(&runner, P0), 3);
}

// --- Fortunate Few -----------------------------------------------------------

const FORTUNATE_FEW: &str = "Choose a nonland permanent you don't control, then each other player chooses a nonland permanent they don't control that hasn't been chosen this way. Destroy all other nonland permanents.";

struct FortunateBoard {
    runner: GameRunner,
    /// One creature per player, indexed by seat.
    creatures: [ObjectId; 4],
    /// One more creature per player, indexed by seat.
    extras: [ObjectId; 4],
    lands: [ObjectId; 4],
}

fn fortunate_board() -> FortunateBoard {
    let mut sc = GameScenario::new_n_player(4, 43);
    sc.at_phase(Phase::PreCombatMain);
    let seats = [P0, P1, P2, P3];
    // CR 115.10a: P1's creature has hexproof; a choice is not a target.
    let creatures = seats.map(|p| {
        let mut creature = sc.add_creature(p, &format!("Creature {}", p.0), 2, 2);
        if p == P1 {
            creature.with_keyword(Keyword::Hexproof);
        }
        creature.id()
    });
    let extras = seats.map(|p| sc.add_creature(p, &format!("Extra {}", p.0), 1, 1).id());
    let lands = seats.map(|p| sc.add_land(p, &format!("Land {}", p.0)).id());
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Fortunate Few", false, FORTUNATE_FEW)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    cast(&mut runner, spell);
    FortunateBoard {
        runner,
        creatures,
        extras,
        lands,
    }
}

/// Resolve Fortunate Few, answering each player's choice with `picks` in the
/// order the prompts come. Returns every prompt as (chooser, eligible objects).
fn resolve_fortunate(
    runner: &mut GameRunner,
    picks: &[ObjectId],
) -> Vec<(PlayerId, Vec<ObjectId>)> {
    let mut prompts = Vec::new();
    let mut picks = picks.iter();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                let eligible: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                prompts.push((player, eligible));
                let pick = *picks.next().expect("a pick for every prompt");
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    },
                );
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    prompts
}

#[test]
fn fortunate_few_spares_one_permanent_per_player_and_destroys_the_rest() {
    let FortunateBoard {
        mut runner,
        creatures,
        extras,
        lands,
    } = fortunate_board();
    // P0 picks P1's hexproof creature; P1 picks P2's; P2 picks P3's; P3 picks P0's.
    let picks = [creatures[1], creatures[2], creatures[3], creatures[0]];
    let prompts = resolve_fortunate(&mut runner, &picks);

    // CR 101.4: the caster chooses first, then the other players in turn order.
    let choosers: Vec<PlayerId> = prompts.iter().map(|(p, _)| *p).collect();
    assert_eq!(choosers, vec![P0, P1, P2, P3]);
    // Each player chooses only among permanents they don't control.
    for (chooser, eligible) in &prompts {
        let seat = chooser.0 as usize;
        assert!(!eligible.contains(&creatures[seat]));
        assert!(!eligible.contains(&extras[seat]));
        assert!(eligible.iter().all(|id| !lands.contains(id)));
    }
    // CR 101.4b: a permanent already chosen this way is not offered again —
    // P2 sees neither P0's pick (P1's creature) nor P1's pick, and P3 sees none
    // of the three earlier picks, though each still sees those players' other
    // creatures.
    assert!(!prompts[2].1.contains(&creatures[1]));
    assert!(prompts[2].1.contains(&extras[1]));
    for id in [creatures[1], creatures[2]] {
        assert!(!prompts[3].1.contains(&id));
    }
    assert!(prompts[3].1.contains(&extras[1]));
    assert!(prompts[3].1.contains(&extras[2]));

    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    for id in creatures {
        assert_eq!(zone(id), Zone::Battlefield, "chosen permanents survive");
    }
    for id in extras {
        assert_eq!(
            zone(id),
            Zone::Graveyard,
            "every other nonland permanent is destroyed"
        );
    }
    for id in lands {
        assert_eq!(zone(id), Zone::Battlefield, "lands are untouched");
    }
}

#[test]
fn fortunate_few_rejects_a_permanent_already_chosen_this_way() {
    let FortunateBoard {
        mut runner,
        creatures,
        ..
    } = fortunate_board();
    // P0 picks P2's creature.
    for _ in 0..10 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::ChooseObjectsSelection { .. }
        ) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(creatures[2])],
        },
    );
    // P1 may not choose the creature P0 already chose.
    let WaitingFor::ChooseObjectsSelection { player, .. } = runner.state().waiting_for.clone()
    else {
        panic!("P1 chooses next");
    };
    assert_eq!(player, P1);
    assert!(runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(creatures[2])],
        })
        .is_err());
}

// --- Alexander, Ship's Fool -------------------------------------------------

const ALEXANDER_SHIPS_FOOL: &str = "Vigilance, haste\n{T}: Each player reveals the top card of their library, then draws a card. Alexander deals X damage to a random opponent, where X is the greatest mana value among cards revealed this way.";

fn mana_value(generic: u32) -> ManaCost {
    ManaCost::Cost {
        generic,
        shards: vec![],
    }
}

/// Four players; each library's top card has the given mana value. P0
/// activates Alexander. Returns the runner and each player's top card.
fn alexander_activates(seed: u64, top_values: [u32; 4]) -> (GameRunner, [ObjectId; 4]) {
    let mut sc = GameScenario::new_n_player(4, seed);
    sc.at_phase(Phase::PreCombatMain);
    let alexander = sc
        .add_creature_from_oracle(P0, "Alexander, Ship's Fool", 3, 3, ALEXANDER_SHIPS_FOOL)
        .id();
    let seats = [P0, P1, P2, P3];
    for p in seats {
        sc.add_card_to_library_top(p, &format!("Bottom {}", p.0));
    }
    let tops = [0, 1, 2, 3].map(|i| {
        sc.add_creature_to_library_top(seats[i], &format!("Top {i}"), 1, 1)
            .with_mana_cost(mana_value(top_values[i]))
            .id()
    });
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: alexander,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (runner, tops)
}

#[test]
fn alexander_each_player_draws_and_one_random_opponent_takes_the_greatest_mana_value() {
    let (runner, tops) = alexander_activates(47, [2, 5, 1, 3]);
    // Each player drew the card they revealed.
    for (i, top) in tops.iter().enumerate() {
        assert_eq!(
            runner.state().objects[top].zone,
            Zone::Hand,
            "player {i} drew"
        );
    }
    let life = |p: PlayerId| runner.state().players[p.0 as usize].life;
    assert_eq!(life(P0), 20, "Alexander never hits its controller");
    let damaged: Vec<i32> = [P1, P2, P3]
        .map(life)
        .into_iter()
        .filter(|l| *l != 20)
        .collect();
    // CR 120.3: one opponent takes X = 5, the greatest revealed mana value
    // (P1's card), once.
    assert_eq!(damaged, vec![15]);
}

#[test]
fn alexander_reads_every_players_revealed_card_and_picks_the_opponent_at_random() {
    let mut victims = std::collections::BTreeSet::new();
    for seed in 1..=12 {
        // The controller's own card has the greatest mana value.
        let (runner, _) = alexander_activates(seed, [7, 1, 2, 3]);
        let life = |p: PlayerId| runner.state().players[p.0 as usize].life;
        assert_eq!(life(P0), 20);
        let hit: Vec<PlayerId> = [P1, P2, P3]
            .into_iter()
            .filter(|p| life(*p) != 20)
            .collect();
        assert_eq!(hit.len(), 1, "exactly one opponent is dealt damage");
        assert_eq!(life(hit[0]), 13, "X is 7, the controller's revealed card");
        victims.insert(hit[0].0);
    }
    // CR 701.9b (analogous): the game picks the opponent, not a fixed seat.
    assert!(
        victims.len() > 1,
        "different opponents across games: {victims:?}"
    );
}

// --- Collision of Realms ---------------------------------------------------

const COLLISION_OF_REALMS: &str = "Each player shuffles all creatures they own into their library. Each player who shuffled a nontoken creature into their library this way reveals cards from the top of their library until they reveal a creature card, then puts that card onto the battlefield and the rest on the bottom of their library in a random order.";

fn battlefield_creatures(runner: &GameRunner, p: PlayerId) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let obj = &runner.state().objects[id];
            obj.controller == p
                && obj
                    .card_types
                    .core_types
                    .contains(&engine::types::card_type::CoreType::Creature)
        })
        .collect()
}

fn library_size(runner: &GameRunner, p: PlayerId) -> usize {
    runner.state().players[p.0 as usize].library.len()
}

#[test]
fn collision_of_realms_only_players_who_shuffled_a_nontoken_creature_reveal() {
    let mut sc = GameScenario::new_n_player(4, 53);
    sc.at_phase(Phase::PreCombatMain);
    // P0: two nontoken creatures.
    sc.add_creature(P0, "Own Bear", 2, 2);
    sc.add_creature(P0, "Own Wolf", 2, 2);
    // P1: only a token creature.
    let token = sc.add_creature(P1, "Spirit Token", 1, 1).id();
    // P2 owns a creature P3 controls; P3 owns none.
    let borrowed = sc.add_creature(P3, "Borrowed Giant", 3, 3).id();
    for p in [P0, P1, P2, P3] {
        for i in 0..3 {
            sc.add_card_to_library_top(p, &format!("Filler {} {i}", p.0));
        }
        sc.add_creature_to_library_top(p, &format!("Library Beast {}", p.0), 4, 4);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Collision of Realms", false, COLLISION_OF_REALMS)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    runner.state_mut().objects.get_mut(&borrowed).unwrap().owner = P2;
    assert_eq!(runner.state().objects[&borrowed].controller, P3);
    let library_before = [P0, P1, P2, P3].map(|p| library_size(&runner, p));
    cast(&mut runner, spell);
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    // P0 shuffled two nontoken creatures and put exactly one creature onto
    // the battlefield from the reveal.
    assert_eq!(battlefield_creatures(&runner, P0).len(), 1);
    assert_eq!(library_size(&runner, P0), library_before[0] + 2 - 1);
    // P1 shuffled only a token (it ceased to exist): no reveal.
    assert!(battlefield_creatures(&runner, P1).is_empty());
    assert!(
        !runner.state().objects.contains_key(&token)
            || runner.state().objects[&token].zone != Zone::Battlefield
    );
    assert_eq!(library_size(&runner, P1), library_before[1]);
    // CR 400.3: the creature P3 controlled went to its owner P2's library, so P2
    // reveals and gets a creature; P3 owned no creature and reveals nothing.
    assert_eq!(battlefield_creatures(&runner, P2).len(), 1);
    assert_eq!(library_size(&runner, P2), library_before[2] + 1 - 1);
    assert!(battlefield_creatures(&runner, P3).is_empty());
    assert_eq!(library_size(&runner, P3), library_before[3]);
}

// --- Guff Rewrites History -------------------------------------------------

const GUFF_REWRITES_HISTORY: &str = "For each player, choose target nonenchantment, nonland permanent that player controls. Those permanents' owners shuffle them into their libraries. Each player who controlled one of those permanents exiles cards from the top of their library until they exile a nonland card, then puts the rest on the bottom of their library in a random order. Each player may cast the nonland card they exiled without paying its mana cost.";

fn make_land(runner: &mut GameRunner, id: ObjectId) {
    let obj = runner.state_mut().objects.get_mut(&id).unwrap();
    obj.card_types.core_types = vec![engine::types::card_type::CoreType::Land];
    obj.base_card_types.core_types = vec![engine::types::card_type::CoreType::Land];
}

/// Guff Rewrites History (CR 608.2c + CR 608.2g + CR 400.3): each target's
/// owner shuffles it into their own library; each player who controlled one
/// exiles from THEIR library until a nonland card, the rest goes to the bottom,
/// and each player may cast the nonland card they exiled for free. A player
/// who found no nonland card is not offered a cast (control), a declined card
/// stays in exile, and a borrowed target goes to its owner's library while
/// its controller digs their own.
#[test]
fn guff_rewrites_history_each_controller_digs_their_own_library_and_may_cast() {
    let mut sc = GameScenario::new_n_player(4, 59);
    sc.at_phase(Phase::PreCombatMain);
    let p0_bear = sc.add_creature(P0, "Caster Bear", 2, 2).id();
    let p1_wolf = sc.add_creature(P1, "Wolf", 3, 3).id();
    // P1 owns the Giant; P2 controls it.
    let giant = sc.add_creature(P2, "Borrowed Giant", 4, 4).id();
    // P1 also owns the Relic; P3 controls it, and P3's library holds only lands.
    let relic = sc.add_creature(P3, "Lent Relic", 0, 1).id();
    let mut lands = Vec::new();
    for p in [P0, P1, P3] {
        for i in 0..2 {
            lands.push(sc.add_card_to_library_top(p, &format!("Land {} {i}", p.0)));
        }
    }
    // P2's library, top first: Land, Seer Spirit, Land.
    lands.push(sc.add_card_to_library_top(P2, "Land 2 bottom"));
    let spirit = sc.add_creature_to_library_top(P2, "Seer Spirit", 1, 1).id();
    lands.push(sc.add_card_to_library_top(P2, "Land 2 top"));
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Guff Rewrites History", true, GUFF_REWRITES_HISTORY)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    for id in lands {
        make_land(&mut runner, id);
    }
    for id in [giant, relic] {
        runner.state_mut().objects.get_mut(&id).unwrap().owner = P1;
    }
    assert_eq!(runner.state().objects[&giant].controller, P2);
    assert_eq!(runner.state().objects[&relic].controller, P3);
    let mut p3_library_before = runner.state().players[3].library.clone();
    p3_library_before.sort();

    runner
        .cast(spell)
        .target_objects(&[p0_bear, p1_wolf, giant, relic])
        .commit();
    let mut offered = Vec::new();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                offered.push(player);
                // P1 declines; everyone else casts.
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect {
                        accept: player != P1,
                    },
                );
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let name = |id: &ObjectId| state.objects[id].name.clone();
    let library_names =
        |seat: usize| -> Vec<String> { state.players[seat].library.iter().map(name).collect() };

    // Only players who exiled a nonland card are offered the cast, in turn order.
    assert_eq!(offered, vec![P0, P1, P2]);
    // P0 dug up and cast its own Bear; the lands exiled first are on the bottom.
    assert_eq!(state.objects[&p0_bear].zone, Zone::Battlefield);
    assert_eq!(state.objects[&p0_bear].controller, P0);
    assert_eq!(library_names(0).len(), 2);
    assert!(library_names(0).iter().all(|n| n.starts_with("Land 0")));
    // P1 owns the Wolf, the Giant and the Relic: all three were shuffled into
    // P1's library, P1 exiled exactly one of them, declined, and it stays in
    // exile.
    let p1_creatures = [p1_wolf, giant, relic];
    let in_exile = p1_creatures
        .iter()
        .filter(|id| state.objects[*id].zone == Zone::Exile)
        .count();
    let in_library = p1_creatures
        .iter()
        .filter(|id| state.players[1].library.contains(*id))
        .count();
    assert_eq!((in_exile, in_library), (1, 2));
    assert_eq!(state.players[1].library.len(), 4);
    // P2 controlled the Giant: P2 dug ITS OWN library, cast Seer Spirit, and
    // the land exiled above it went to the bottom.
    assert_eq!(state.objects[&spirit].zone, Zone::Battlefield);
    assert_eq!(state.objects[&spirit].controller, P2);
    assert!(library_names(2).iter().all(|n| n.starts_with("Land 2")));
    assert_eq!(library_names(2).len(), 2);
    // P3 controlled the Relic but its own library held only lands: it exiled
    // them all, found no nonland card, put them back on the bottom, and was
    // not offered a cast.
    let mut p3_library = state.players[3].library.clone();
    p3_library.sort();
    assert_eq!(p3_library, p3_library_before);
    // No land is left in exile: every "rest" went to a library bottom.
    assert!(state.exile.iter().all(|id| !name(id).starts_with("Land")));
}

// --- The Wedding of River Song ---------------------------------------------

const THE_WEDDING_OF_RIVER_SONG: &str = "Draw two cards, then you may exile a nonland card from your hand with a number of time counters on it equal to its mana value. Then target opponent does the same. Cards exiled this way that don't have suspend gain suspend.\nTime travel. (For each suspended card you own and each permanent you control with a time counter on it, you may add or remove a time counter.)";

struct WeddingIds {
    runner: GameRunner,
    mine: ObjectId,
    theirs: ObjectId,
}

/// P0 holds a three-mana sorcery; P1 holds a two-mana sorcery with printed
/// Suspend 4—{U}. P0 and P1 each have two cards to draw; P2 has nothing.
fn wedding_scenario() -> WeddingIds {
    use engine::types::mana::ManaCostShard;
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        for i in 0..2 {
            sc.add_card_to_library_top(p, &format!("Draw {} {i}", p.0));
        }
    }
    let mine = sc
        .add_spell_to_hand_from_oracle(P0, "Fire Sorcery", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let mut theirs = sc.add_spell_to_hand_from_oracle(P1, "Kin Sorcery", false, "Draw a card.");
    theirs.with_keyword(Keyword::Suspend {
        count: 4,
        cost: ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        },
    });
    let theirs = theirs.with_mana_cost(ManaCost::generic(2)).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "The Wedding of River Song",
            false,
            THE_WEDDING_OF_RIVER_SONG,
        )
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_players(&[P1]).commit();
    WeddingIds {
        runner,
        mine,
        theirs,
    }
}

/// Answers every prompt: each player in `accepting` exiles its staged card.
/// Returns the players offered the optional exile, in order.
fn resolve_wedding(ids: &mut WeddingIds, accepting: &[PlayerId]) -> Vec<PlayerId> {
    let mut offered = Vec::new();
    for _ in 0..60 {
        match ids.runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if ids.runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                act(&mut ids.runner, GameAction::PassPriority);
            }
            WaitingFor::OptionalEffectChoice { player, .. } => {
                offered.push(player);
                act(
                    &mut ids.runner,
                    GameAction::DecideOptionalEffect {
                        accept: accepting.contains(&player),
                    },
                );
            }
            WaitingFor::EffectZoneChoice { player, cards, .. } => {
                let staged = if player == P0 { ids.mine } else { ids.theirs };
                assert!(cards.contains(&staged), "{player:?} may exile {cards:?}");
                act(
                    &mut ids.runner,
                    GameAction::SelectCards {
                        cards: vec![staged],
                    },
                );
            }
            // Time travel: only the caster's own suspended card is eligible;
            // leave its counters as they are.
            WaitingFor::TimeTravelChoice {
                player, eligible, ..
            } => {
                assert_eq!(player, P0);
                assert_eq!(eligible, vec![TargetRef::Object(ids.mine)]);
                act(
                    &mut ids.runner,
                    GameAction::SelectTargets {
                        targets: Vec::new(),
                    },
                );
            }
            other => {
                let actions = engine::ai_support::legal_actions(ids.runner.state());
                panic!("unexpected prompt: {other:?} / {actions:?}");
            }
        }
    }
    panic!("Wedding did not finish resolving");
}

/// CR 608.2c + CR 702.62a + CR 611.2c: the caster draws two and may exile a
/// card with time counters equal to its mana value; then the target opponent
/// does the same; only the exiled card without suspend gains it (the printed
/// Suspend 4—{U} survives), and an untargeted opponent does nothing.
#[test]
fn wedding_of_river_song_caster_then_target_opponent_draw_and_exile_with_time_counters() {
    use engine::game::keywords::{effective_suspend_cost, object_has_effective_keyword_kind};
    use engine::types::counter::CounterType;
    use engine::types::keywords::KeywordKind;
    use engine::types::mana::ManaCostShard;

    let mut ids = wedding_scenario();
    let hand_before = |r: &GameRunner, seat: usize| r.state().players[seat].hand.len();
    let (h0, h1, h2) = (
        hand_before(&ids.runner, 0),
        hand_before(&ids.runner, 1),
        hand_before(&ids.runner, 2),
    );
    let offered = resolve_wedding(&mut ids, &[P0, P1]);
    let state = ids.runner.state();

    assert_eq!(
        offered,
        vec![P0, P1],
        "the caster decides first, then the target"
    );
    // Each of the two drew two cards and exiled one; P2 is untouched.
    assert_eq!(state.players[0].hand.len(), h0 + 2 - 1);
    assert_eq!(state.players[1].hand.len(), h1 + 2 - 1);
    assert_eq!(state.players[2].hand.len(), h2);
    assert_eq!(state.players[2].library.len(), 2);
    for (id, mv) in [(ids.mine, 3), (ids.theirs, 2)] {
        assert_eq!(state.objects[&id].zone, Zone::Exile);
        assert_eq!(
            state.objects[&id].counters.get(&CounterType::Time).copied(),
            Some(mv),
            "time counters equal to its mana value"
        );
        assert!(object_has_effective_keyword_kind(
            state,
            id,
            KeywordKind::Suspend
        ));
    }
    // The card that already had suspend keeps its printed Suspend 4—{U}.
    assert_eq!(
        effective_suspend_cost(state, ids.theirs),
        Some(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
    );
}

/// CR 608.2d: the target opponent's exile is their own choice — declining
/// leaves the card in hand, after they still drew two.
#[test]
fn wedding_of_river_song_target_opponent_may_decline_the_exile() {
    let mut ids = wedding_scenario();
    let h1 = ids.runner.state().players[1].hand.len();
    let offered = resolve_wedding(&mut ids, &[P0]);
    let state = ids.runner.state();
    assert_eq!(offered, vec![P0, P1]);
    assert_eq!(state.objects[&ids.mine].zone, Zone::Exile);
    assert_eq!(state.objects[&ids.theirs].zone, Zone::Hand);
    assert_eq!(state.players[1].hand.len(), h1 + 2);
}

// --- Danse Macabre -----------------------------------------------------------
const DANSE_MACABRE: &str = "Each player sacrifices a nontoken creature of their choice. Roll a d20 and add the toughness of the creature you sacrificed this way.\n1—14 | Return a creature card put into a graveyard this way to the battlefield under your control.\n15+ | Return up to two creature cards put into graveyards this way to the battlefield under your control.";

struct DanseRun {
    runner: GameRunner,
    roll: Option<(u8, Option<u8>)>,
    offered: Vec<ObjectId>,
}

/// Each player's creatures (name, toughness, token?) for one table; returns the
/// ids per player in order. Every player sacrifices the first nontoken one when
/// asked; the caster takes `take` of the offered cards.
fn run_danse(
    seed: u64,
    boards: [&[(&str, i32, bool)]; 3],
    take: usize,
) -> (DanseRun, Vec<Vec<ObjectId>>) {
    run_danse_owned(seed, boards, take, &[])
}

/// As [`run_danse`], with `(seat, index, owner)` ownership overrides.
fn run_danse_owned(
    seed: u64,
    boards: [&[(&str, i32, bool)]; 3],
    take: usize,
    owners: &[(usize, usize, PlayerId)],
) -> (DanseRun, Vec<Vec<ObjectId>>) {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let mut ids = Vec::new();
    for (seat, board) in boards.iter().enumerate() {
        let player = PlayerId(seat as u8);
        ids.push(
            board
                .iter()
                .map(|(name, toughness, _)| sc.add_creature(player, name, 1, *toughness).id())
                .collect::<Vec<_>>(),
        );
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Danse Macabre", false, DANSE_MACABRE)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    for (seat, board) in boards.iter().enumerate() {
        for (i, (_, _, token)) in board.iter().enumerate() {
            if *token {
                runner
                    .state_mut()
                    .objects
                    .get_mut(&ids[seat][i])
                    .unwrap()
                    .is_token = true;
            }
        }
    }
    for (seat, index, owner) in owners {
        runner
            .state_mut()
            .objects
            .get_mut(&ids[*seat][*index])
            .unwrap()
            .owner = *owner;
    }
    let mut roll = None;
    let mut offered = Vec::new();
    let mut events = cast(&mut runner, spell);
    for _ in 0..40 {
        for event in &events {
            if let GameEvent::DieRolled {
                sides: 20,
                result,
                natural,
                ..
            } = event
            {
                roll = Some((result.unwrap_or_default(), *natural));
            }
        }
        events = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the caster chooses what returns");
                offered = cards.clone();
                let mut pick = cards.clone();
                pick.sort();
                pick.truncate(take);
                act(&mut runner, GameAction::SelectCards { cards: pick })
            }
            WaitingFor::EffectZoneChoice { player, cards, .. } if roll.is_none() => {
                let seat = player.0 as usize;
                let pick = ids[seat]
                    .iter()
                    .copied()
                    .find(|id| cards.contains(id))
                    .expect("the player's nontoken creature is offered");
                assert!(
                    cards.iter().all(|id| !runner.state().objects[id].is_token),
                    "a token is never offered for the sacrifice"
                );
                act(&mut runner, GameAction::SelectCards { cards: vec![pick] })
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
    }
    (
        DanseRun {
            runner,
            roll,
            offered,
        },
        ids,
    )
}

/// CR 701.21a + CR 706.2 + CR 608.2c: everyone sacrifices; the roll adds only
/// the caster's own creature's toughness (14 makes the total 15+), and the
/// caster returns up to two of the creature cards from any graveyard.
#[test]
fn danse_macabre_returns_up_to_two_sacrificed_creatures_when_the_total_is_fifteen_or_more() {
    let (run, ids) = run_danse(
        3,
        [
            &[("Tall Wall", 14, false)],
            &[("Wolf", 2, false), ("Wolf Token", 2, true)],
            &[("Bear", 3, false)],
        ],
        2,
    );
    let state = run.runner.state();
    let (total, natural) = run.roll.expect("the d20 was rolled");
    let natural = natural.expect("natural face recorded");
    assert_eq!(
        total,
        natural + 14,
        "only the caster's sacrificed toughness is added"
    );
    let wall = ids[0][0];
    let wolf = ids[1][0];
    let token = ids[1][1];
    let bear = ids[2][0];
    let mut offered = run.offered.clone();
    offered.sort();
    let mut expected = vec![wall, wolf, bear];
    expected.sort();
    assert_eq!(
        offered, expected,
        "every creature card put into a graveyard this way"
    );
    assert_eq!(
        state.objects[&token].zone,
        Zone::Battlefield,
        "the token stays"
    );
    let returned: Vec<_> = expected
        .iter()
        .filter(|id| state.objects[*id].zone == Zone::Battlefield)
        .copied()
        .collect();
    assert_eq!(returned.len(), 2);
    for id in &returned {
        assert_eq!(state.objects[id].controller, P0);
    }
}

/// CR 706.2: a low total returns exactly one card; opponents' toughness is not
/// added (their 14s would push any roll past 14).
#[test]
fn danse_macabre_low_total_returns_one_and_ignores_opponents_toughness() {
    for seed in 0..40 {
        let (run, ids) = run_danse(
            seed,
            [
                &[("Small Bat", 1, false)],
                &[("Tall Wall A", 14, false)],
                &[("Tall Wall B", 14, false)],
            ],
            1,
        );
        let (total, natural) = run.roll.expect("the d20 was rolled");
        let natural = natural.expect("natural face recorded");
        assert_eq!(total, natural + 1);
        if total > 14 {
            continue;
        }
        let state = run.runner.state();
        let mut offered = run.offered.clone();
        offered.sort();
        let mut expected = vec![ids[0][0], ids[1][0], ids[2][0]];
        expected.sort();
        assert_eq!(offered, expected);
        let returned: Vec<_> = expected
            .iter()
            .filter(|id| state.objects[*id].zone == Zone::Battlefield)
            .collect();
        assert_eq!(returned.len(), 1);
        assert_eq!(state.objects[returned[0]].controller, P0);
        return;
    }
    panic!("no seed rolled a total of 14 or less");
}

/// CR 701.21a: "the creature you sacrificed" is the one you controlled, even
/// when another player owns it and it went to that player's graveyard.
#[test]
fn danse_macabre_adds_the_toughness_of_a_borrowed_creature_the_caster_sacrificed() {
    let (run, ids) = run_danse_owned(
        3,
        [
            &[("Borrowed Wall", 14, false)],
            &[("Wolf", 2, false)],
            &[("Bear", 3, false)],
        ],
        0,
        &[(0, 0, P1)],
    );
    let state = run.runner.state();
    // The caster returns nothing ("up to two"), so the borrowed card stays in
    // its owner's graveyard.
    assert!(state.players[1].graveyard.contains(&ids[0][0]));
    assert!(state.players[1].graveyard.contains(&ids[1][0]));
    assert!(state.players[2].graveyard.contains(&ids[2][0]));
    let (total, natural) = run.roll.expect("the d20 was rolled");
    assert_eq!(total, natural.expect("natural face recorded") + 14);
}
