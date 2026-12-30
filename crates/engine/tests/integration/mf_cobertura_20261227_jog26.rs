//! Cobertura 27/12, faixa A (jogadores e escolhas), bloco 26: cartas que
//! completam um precon. Cada teste joga a carta pelo motor com o texto Oracle
//! verbatim.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Pin the game's random stream so the next coin flips come out as
/// `outcomes` (true = won).
fn pin_flips(runner: &mut GameRunner, outcomes: &[bool]) {
    use engine::types::game_state::{GameRng, RandomDraw};
    use rand::Rng;
    let seed = (0..1_000_000)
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
    state.rng = engine::types::game_state::GameRng::seed_from_u64(seed);
}

// --- Yusri, Fortune's Flame ----------------------------------------------------

const YUSRI: &str = "Whenever Yusri attacks, choose a number between 1 and 5. Flip that many coins. For each flip you win, draw a card. For each flip you lose, Yusri deals 2 damage to you. If you won five flips this way, you may cast spells from your hand this turn without paying their mana costs.";

struct YusriRun {
    runner: GameRunner,
    /// Flip results in the order they happened (true = won).
    flips: Vec<bool>,
    /// Who was asked to choose the number.
    asked: Vec<PlayerId>,
    /// A {4}{U} instant in P0's hand: "Draw two cards."
    spell: ObjectId,
}

/// Three-player game: P0's Yusri attacks P1. When the trigger asks, P0
/// chooses `number`; the flips come out as `outcomes`.
fn yusri_attacks(number: u32, outcomes: &[bool]) -> YusriRun {
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let yusri = sc
        .add_creature_from_oracle(P0, "Yusri, Fortune's Flame", 2, 3, YUSRI)
        .with_keyword(Keyword::Flying)
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Costly Insight", true, "Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    for i in 0..10 {
        sc.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&yusri).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(yusri, AttackTarget::Player(P1))])
        .expect("DeclareAttackers should succeed");
    let mut flips = Vec::new();
    let mut asked = Vec::new();
    let mut pinned = false;
    let record = |events: Vec<GameEvent>, flips: &mut Vec<bool>| {
        for event in events {
            if let GameEvent::CoinFlipped { won, .. } = event {
                flips.push(won);
            }
        }
    };
    for _ in 0..40 {
        if !pinned && !runner.state().stack.is_empty() {
            pin_flips(&mut runner, outcomes);
            pinned = true;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                asked.push(player);
                let events = act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: number.to_string(),
                    },
                );
                record(events, &mut flips);
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() && pinned => break,
            WaitingFor::Priority { .. } => {
                let events = act(&mut runner, GameAction::PassPriority);
                record(events, &mut flips);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(pinned, "the attack trigger went on the stack");
    YusriRun {
        runner,
        flips,
        asked,
        spell,
    }
}

/// Try to cast the {4}{U} instant with no mana available.
fn cast_costly_insight(run: &mut YusriRun) -> bool {
    let card_id = run.runner.state().objects[&run.spell].card_id;
    let cast = run.runner.act(GameAction::CastSpell {
        object_id: run.spell,
        card_id,
        targets: vec![],
        payment_mode: engine::types::game_state::CastPaymentMode::Auto,
    });
    cast.is_ok() && run.runner.state().stack.iter().any(|e| e.id == run.spell)
}

#[test]
fn yusri_draws_for_each_won_flip_and_deals_two_for_each_lost_flip() {
    let mut run = yusri_attacks(3, &[true, false, false]);
    // CR 705.1: the controller chooses the number, then flips that many coins.
    assert_eq!(run.asked, vec![P0]);
    assert_eq!(run.flips, vec![true, false, false]);
    // One won flip: one card drawn (the instant stays in hand).
    assert_eq!(hand_size(&run.runner, P0), 2);
    // Two lost flips: 2 damage each to Yusri's controller, none to anyone else.
    assert_eq!(life(&run.runner, P0), 16);
    assert_eq!(life(&run.runner, P1), 20);
    assert_eq!(life(&run.runner, PlayerId(2)), 20);
    // Control: fewer than five wins grants no free casting.
    assert!(
        !cast_costly_insight(&mut run),
        "without five won flips the instant still costs {{4}}{{U}}"
    );
    assert_eq!(run.runner.state().objects[&run.spell].zone, Zone::Hand);
}

#[test]
fn yusri_two_won_flips_draw_two_and_deal_no_damage() {
    let mut run = yusri_attacks(2, &[true, true]);
    assert_eq!(run.flips, vec![true, true]);
    assert_eq!(hand_size(&run.runner, P0), 3);
    assert_eq!(life(&run.runner, P0), 20);
    assert!(!cast_costly_insight(&mut run));
}

#[test]
fn yusri_five_won_flips_let_you_cast_spells_from_hand_free_this_turn() {
    let mut run = yusri_attacks(5, &[true; 5]);
    assert_eq!(run.flips, vec![true; 5]);
    // Five cards drawn, no damage.
    assert_eq!(hand_size(&run.runner, P0), 6);
    assert_eq!(life(&run.runner, P0), 20);
    // CR 601.2b + CR 118.9: for the rest of the turn, spells from P0's hand
    // can be cast without paying their mana costs — the {4}{U} instant with
    // no mana at all, after the trigger has finished resolving.
    assert!(
        cast_costly_insight(&mut run),
        "five won flips must let the instant be cast for free"
    );
    act(&mut run.runner, GameAction::PassPriority);
    for _ in 0..4 {
        if run.runner.state().stack.is_empty() {
            break;
        }
        act(&mut run.runner, GameAction::PassPriority);
    }
    assert_eq!(run.runner.state().objects[&run.spell].zone, Zone::Graveyard);
    assert_eq!(hand_size(&run.runner, P0), 7, "the instant resolved: -1 +2");
}

#[test]
fn yusri_four_wins_out_of_five_grant_no_free_casting() {
    let mut run = yusri_attacks(5, &[true, true, true, true, false]);
    assert_eq!(hand_size(&run.runner, P0), 5);
    assert_eq!(life(&run.runner, P0), 18);
    assert!(
        !cast_costly_insight(&mut run),
        "four won flips are not five"
    );
}

// --- Guardian Archon -----------------------------------------------------------

const GUARDIAN_ARCHON: &str = "Flying\nAs this creature enters, secretly choose an opponent.\nReveal the player you chose: You and target permanent you control each gain protection from the chosen player until end of turn. Activate only once.";
const BOLT: &str = "This spell deals 2 damage to any target.";

fn free_cost() -> ManaCost {
    ManaCost::Cost {
        generic: 0,
        shards: vec![],
    }
}

struct ArchonBoard {
    runner: GameRunner,
    archon: ObjectId,
    bear: ObjectId,
    other_bear: ObjectId,
    chosen: PlayerId,
    other: PlayerId,
    /// One "deals 2 damage to any target" instant per opponent, by seat.
    bolts: [ObjectId; 2],
}

/// Three players: P0 casts Guardian Archon and chooses an opponent as it
/// enters; P0 also controls two bears; P1 and P2 each hold a damage instant.
fn archon_board() -> ArchonBoard {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let archon = sc
        .add_creature_to_hand_from_oracle(P0, "Guardian Archon", 5, 5, GUARDIAN_ARCHON)
        .with_mana_cost(free_cost())
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let other_bear = sc.add_creature(P0, "Other Bear", 2, 2).id();
    let bolts = [P1, PlayerId(2)].map(|seat| {
        sc.add_spell_to_hand_from_oracle(seat, "Bolt", true, BOLT)
            .with_mana_cost(free_cost())
            .id()
    });
    let mut runner = sc.build();
    let card_id = runner.state().objects[&archon].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: archon,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..30 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            act(&mut runner, GameAction::PassPriority);
            continue;
        }
        let action = engine::ai_support::legal_actions(runner.state())
            .first()
            .cloned()
            .expect("the entry choice offers an opponent");
        act(&mut runner, action);
    }
    let chosen = runner.state().objects[&archon]
        .chosen_player()
        .expect("the chosen opponent is kept on the Archon");
    assert_ne!(chosen, P0, "an opponent is chosen");
    let other = if chosen == P1 { PlayerId(2) } else { P1 };
    ArchonBoard {
        runner,
        archon,
        bear,
        other_bear,
        chosen,
        other,
        bolts,
    }
}

impl ArchonBoard {
    fn give_priority(&mut self, seat: PlayerId) {
        let state = self.runner.state_mut();
        state.priority_player = seat;
        state.waiting_for = WaitingFor::Priority { player: seat };
    }

    fn bolt_of(&self, seat: PlayerId) -> ObjectId {
        self.bolts[seat.0 as usize - 1]
    }

    /// Whether `seat` may choose `target` for its Bolt: the legal set of the
    /// Bolt's target slot as the engine offers it on cast (CR 601.2c). The
    /// cast is probed on a copy of the state and the state is restored.
    fn can_bolt(&mut self, seat: PlayerId, target: TargetRef) -> bool {
        let saved = self.runner.state().clone();
        self.give_priority(seat);
        let bolt = self.bolt_of(seat);
        let card_id = self.runner.state().objects[&bolt].card_id;
        act(
            &mut self.runner,
            GameAction::CastSpell {
                object_id: bolt,
                card_id,
                targets: vec![],
                payment_mode: Default::default(),
            },
        );
        let WaitingFor::TargetSelection { target_slots, .. } =
            self.runner.state().waiting_for.clone()
        else {
            panic!(
                "Bolt asks for its target, got {:?}",
                self.runner.state().waiting_for
            );
        };
        *self.runner.state_mut() = saved;
        target_slots[0].legal_targets.contains(&target)
    }
}

#[test]
fn guardian_archon_shields_you_and_the_target_from_the_chosen_player_only() {
    let mut board = archon_board();
    let (archon, bear, other_bear, chosen, other) = (
        board.archon,
        board.bear,
        board.other_bear,
        board.chosen,
        board.other,
    );
    board.give_priority(P0);
    board
        .runner
        .activate(archon, 0)
        .target_object(bear)
        .try_resolve()
        .expect("the reveal ability is activated");
    // CR 702.16b + CR 702.16k: the chosen player can't target you or the
    // target permanent with a spell they control.
    assert!(!board.can_bolt(chosen, TargetRef::Player(P0)));
    assert!(!board.can_bolt(chosen, TargetRef::Object(bear)));
    // Control: a permanent the ability did not target stays targetable.
    assert!(board.can_bolt(chosen, TargetRef::Object(other_bear)));
    // Control: the other opponent is not the chosen player.
    assert!(board.can_bolt(other, TargetRef::Player(P0)));
    // ... and its Bolt resolves against P0.
    board.give_priority(other);
    let bolt = board.bolt_of(other);
    board.runner.cast(bolt).target_player(P0).resolve();
    assert_eq!(life(&board.runner, P0), 18);
}

#[test]
fn guardian_archon_activates_only_once() {
    let mut board = archon_board();
    let (archon, bear) = (board.archon, board.bear);
    board.give_priority(P0);
    board
        .runner
        .activate(archon, 0)
        .target_object(bear)
        .try_resolve()
        .expect("first activation");
    board.give_priority(P0);
    assert!(
        board
            .runner
            .act(GameAction::ActivateAbility {
                source_id: archon,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .is_err(),
        "CR 602.5b: \"Activate only once\" refuses a second activation"
    );
}

// --- Emissary of Grudges -------------------------------------------------------

const EMISSARY_OF_GRUDGES: &str = "Flying, haste\nAs this creature enters, secretly choose an opponent.\nReveal the player you chose: Choose new targets for target spell or ability if it's controlled by the chosen player and if it targets you or a permanent you control. Activate only once.";

/// P0 casts Emissary of Grudges (choosing an opponent as it enters); then
/// `caster` casts its Bolt at `bolt_target` and P0 answers with the Emissary,
/// targeting that Bolt. On a retarget prompt P0 moves the Bolt to `caster`.
/// Returns the board and whether P0 was offered new targets.
fn emissary_answers_bolt(
    caster_is_chosen: bool,
    bolt_target_is_p0: bool,
) -> (ArchonBoard, bool, PlayerId) {
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let emissary = sc
        .add_creature_to_hand_from_oracle(P0, "Emissary of Grudges", 6, 5, EMISSARY_OF_GRUDGES)
        .with_mana_cost(free_cost())
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let other_bear = sc.add_creature(P0, "Other Bear", 2, 2).id();
    let bolts = [P1, PlayerId(2)].map(|seat| {
        sc.add_spell_to_hand_from_oracle(seat, "Bolt", true, BOLT)
            .with_mana_cost(free_cost())
            .id()
    });
    let mut runner = sc.build();
    let card_id = runner.state().objects[&emissary].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: emissary,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..30 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            act(&mut runner, GameAction::PassPriority);
            continue;
        }
        let action = engine::ai_support::legal_actions(runner.state())
            .first()
            .cloned()
            .expect("the entry choice offers an opponent");
        act(&mut runner, action);
    }
    let chosen = runner.state().objects[&emissary]
        .chosen_player()
        .expect("the chosen opponent is kept on the Emissary");
    let other = if chosen == P1 { PlayerId(2) } else { P1 };
    let mut board = ArchonBoard {
        runner,
        archon: emissary,
        bear,
        other_bear,
        chosen,
        other,
        bolts,
    };
    let caster = if caster_is_chosen { chosen } else { other };
    let bolt_target = if bolt_target_is_p0 {
        TargetRef::Player(P0)
    } else {
        TargetRef::Player(if caster == P1 { PlayerId(2) } else { P1 })
    };
    board.give_priority(caster);
    let bolt = board.bolt_of(caster);
    let card_id = board.runner.state().objects[&bolt].card_id;
    act(
        &mut board.runner,
        GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    if matches!(
        board.runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        act(
            &mut board.runner,
            GameAction::ChooseTarget {
                target: Some(bolt_target),
            },
        );
    }
    board.give_priority(P0);
    let source_id = emissary;
    act(
        &mut board.runner,
        GameAction::ActivateAbility {
            source_id,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    if matches!(
        board.runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        let bolt_on_stack = TargetRef::Object(bolt);
        act(
            &mut board.runner,
            GameAction::ChooseTarget {
                target: Some(bolt_on_stack),
            },
        );
    }
    let mut offered = false;
    for _ in 0..30 {
        match board.runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut board.runner, GameAction::PassPriority);
            }
            WaitingFor::RetargetChoice { .. } => {
                offered = true;
                act(
                    &mut board.runner,
                    GameAction::RetargetSpell {
                        new_targets: vec![Some(TargetRef::Player(caster))],
                    },
                );
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (board, offered, caster)
}

#[test]
fn emissary_of_grudges_redirects_the_chosen_players_spell_aimed_at_you() {
    let (board, offered, caster) = emissary_answers_bolt(true, true);
    // CR 115.7d + CR 608.2c: both conditions hold, so P0 chooses new targets;
    // the Bolt now hits its own caster.
    assert!(offered, "the chosen player's Bolt at P0 can be retargeted");
    assert_eq!(life(&board.runner, P0), 20);
    assert_eq!(life(&board.runner, caster), 18);
}

#[test]
fn emissary_of_grudges_leaves_other_spells_alone() {
    // Control: the other opponent's Bolt at P0 — not the chosen player's.
    let (board, offered, _) = emissary_answers_bolt(false, true);
    assert!(
        !offered,
        "a spell the chosen player doesn't control is not retargeted"
    );
    assert_eq!(life(&board.runner, P0), 18);
    // Control: the chosen player's Bolt at the other opponent — it targets
    // neither P0 nor a permanent P0 controls.
    let (board, offered, caster) = emissary_answers_bolt(true, false);
    assert!(
        !offered,
        "a spell that doesn't target P0 or P0's permanents is not retargeted"
    );
    assert_eq!(life(&board.runner, P0), 20);
    let victim = if caster == P1 { PlayerId(2) } else { P1 };
    assert_eq!(life(&board.runner, victim), 18);
}

// --- Leonin Arbiter ------------------------------------------------------------

const LEONIN_ARBITER: &str = "Players can't search libraries. Any player may pay {2} for that player to ignore this effect until end of turn.";
const SYLVAN_SCRYING: &str =
    "Search your library for a land card, reveal it, put it into your hand, then shuffle.";

struct ArbiterBoard {
    runner: GameRunner,
    arbiter: ObjectId,
    /// Each opponent's Sylvan Scrying, by seat (P1, P2).
    scryings: [ObjectId; 2],
    /// The land card in each opponent's library, by seat (P1, P2).
    library_lands: [ObjectId; 2],
}

/// Three players: P0 controls Leonin Arbiter. P1 and P2 each have two Plains,
/// a free Sylvan Scrying in hand and one land card in their library.
fn arbiter_board(arbiters: usize) -> ArbiterBoard {
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let mut arbiter = None;
    for _ in 0..arbiters {
        arbiter.get_or_insert(
            sc.add_creature_from_oracle(P0, "Leonin Arbiter", 2, 2, LEONIN_ARBITER)
                .id(),
        );
    }
    let mut scryings = [ObjectId(0); 2];
    let mut library_lands = [ObjectId(0); 2];
    for (index, seat) in [P1, PlayerId(2)].into_iter().enumerate() {
        sc.add_basic_land(seat, ManaColor::White);
        sc.add_basic_land(seat, ManaColor::White);
        scryings[index] = sc
            .add_spell_to_hand_from_oracle(seat, "Sylvan Scrying", false, SYLVAN_SCRYING)
            .with_mana_cost(free_cost())
            .id();
        library_lands[index] = sc.add_land_to_library_top(seat, "Library Land").id();
    }
    ArbiterBoard {
        runner: sc.build(),
        arbiter: arbiter.expect("an Arbiter"),
        scryings,
        library_lands,
    }
}

impl ArbiterBoard {
    fn give_priority(&mut self, seat: PlayerId) {
        let state = self.runner.state_mut();
        state.active_player = seat;
        state.priority_player = seat;
        state.waiting_for = WaitingFor::Priority { player: seat };
    }

    /// `seat` casts its Sylvan Scrying; a search prompt is answered by finding
    /// the land (it only opens when the search is allowed).
    fn cast_scrying(&mut self, seat: PlayerId) {
        self.give_priority(seat);
        let scrying = self.scryings[seat.0 as usize - 1];
        let card_id = self.runner.state().objects[&scrying].card_id;
        act(
            &mut self.runner,
            GameAction::CastSpell {
                object_id: scrying,
                card_id,
                targets: vec![],
                payment_mode: Default::default(),
            },
        );
        for _ in 0..30 {
            if matches!(self.runner.state().waiting_for, WaitingFor::Priority { .. }) {
                if self.runner.state().stack.is_empty() {
                    break;
                }
                act(&mut self.runner, GameAction::PassPriority);
                continue;
            }
            // Prefer the answer that finds a card.
            let actions = engine::ai_support::legal_actions(self.runner.state());
            let action = actions
                .iter()
                .max_by_key(|action| match action {
                    GameAction::SelectCards { cards } => cards.len(),
                    _ => 0,
                })
                .cloned()
                .expect("a legal answer");
            act(&mut self.runner, action);
        }
    }

    fn land_zone(&self, seat: PlayerId) -> Zone {
        self.runner.state().objects[&self.library_lands[seat.0 as usize - 1]].zone
    }

    /// The pay-to-ignore offers the engine makes to `seat` at priority.
    fn ignore_offers(&mut self, seat: PlayerId) -> Vec<GameAction> {
        self.give_priority(seat);
        engine::ai_support::legal_actions(self.runner.state())
            .into_iter()
            .filter(|action| matches!(action, GameAction::IgnoreStaticEffect { .. }))
            .collect()
    }

    fn pay_to_ignore(&mut self, seat: PlayerId, arbiter: ObjectId) {
        let offer = self
            .ignore_offers(seat)
            .into_iter()
            .find(|action| {
                matches!(action, GameAction::IgnoreStaticEffect { source, .. } if *source == arbiter)
            })
            .expect("the Arbiter's pay-to-ignore offer");
        act(&mut self.runner, offer);
    }
}

#[test]
fn leonin_arbiter_stops_every_search_until_a_player_pays_two() {
    let mut board = arbiter_board(1);
    let arbiter = board.arbiter;
    // CR 116.2d: any player may pay {2}, for themselves, as a special action.
    let offers = board.ignore_offers(P1);
    assert_eq!(offers.len(), 1, "{offers:?}");
    assert!(matches!(
        &offers[0],
        GameAction::IgnoreStaticEffect { source, cost, .. }
            if *source == arbiter && *cost == ManaCost::generic(2)
    ));
    board.pay_to_ignore(P1, arbiter);
    let untapped_lands = board
        .runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &board.runner.state().objects[*id];
            obj.controller == P1 && !obj.tapped
        })
        .count();
    assert_eq!(untapped_lands, 0, "P1 paid {{2}} with both Plains");
    assert!(
        board.ignore_offers(P1).is_empty(),
        "a player already ignoring the effect is not offered a second payment"
    );

    // Control: the payment is P1's alone — P2's search does nothing
    // (CR 701.23 + CR 609.3).
    board.cast_scrying(PlayerId(2));
    assert_eq!(board.land_zone(PlayerId(2)), Zone::Library);

    board.cast_scrying(P1);
    assert_eq!(board.land_zone(P1), Zone::Hand, "P1 now searches");
}

#[test]
fn leonin_arbiter_ignore_ends_at_end_of_turn() {
    let mut board = arbiter_board(1);
    let arbiter = board.arbiter;
    board.pay_to_ignore(P1, arbiter);
    assert_eq!(
        board
            .runner
            .state()
            .static_effect_ignores
            .as_deref()
            .map(Vec::len),
        Some(1)
    );
    // CR 514.2: "until end of turn" ends in the cleanup step. P1's turn (no
    // creatures, so no attack prompt) runs to P2's upkeep.
    board.give_priority(P1);
    board.runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(board.runner.state().active_player, PlayerId(2));
    assert!(board.runner.state().static_effect_ignores.is_none());
    board.runner.advance_to_phase(Phase::PreCombatMain);
    board.cast_scrying(P1);
    assert_eq!(
        board.land_zone(P1),
        Zone::Library,
        "the next turn the Arbiter stops P1 again"
    );
}

#[test]
fn two_leonin_arbiters_need_a_payment_each() {
    let mut board = arbiter_board(2);
    let first = board.arbiter;
    let offers = board.ignore_offers(P1);
    assert_eq!(offers.len(), 2, "one offer per Arbiter: {offers:?}");
    board.pay_to_ignore(P1, first);
    // Only {2} was available, so the second Arbiter's effect still applies.
    board.cast_scrying(P1);
    assert_eq!(board.land_zone(P1), Zone::Library);
}

// --- Extract Brain / hand-owner choice of the cards shown -----------------------

const EXTRACT_BRAIN: &str = "Target opponent chooses X cards from their hand. Look at those cards. You may cast a spell from among them without paying its mana cost.";
const BLACKMAIL: &str = "Target player reveals three cards from their hand and you choose one of them. That player discards that card.";
const DIVINATION: &str = "Draw two cards.";
const SHOCK: &str = "Shock deals 2 damage to any target.";

/// What each prompt of a hand-choice resolution offered, in order.
#[derive(Default, Debug)]
struct HandChoiceLog {
    /// `(player, cards offered, cards to pick)` of each owner's choice of which
    /// cards are shown.
    owner_picks: Vec<(PlayerId, Vec<ObjectId>, u32)>,
    /// Cards offered to the controller afterwards (the cast pick or the
    /// "you choose one of them" pick).
    controller_offers: Vec<Vec<ObjectId>>,
}

/// Casts `spell` (P0) at `target_player`, answering each prompt: X, the
/// target, the owner's pick (`owner_shows`), and the controller's pick
/// (`controller_takes`, accepting a "may").
fn resolve_hand_choice(
    runner: &mut GameRunner,
    spell: ObjectId,
    x: u32,
    target_player: PlayerId,
    owner_shows: &[ObjectId],
    controller_takes: ObjectId,
) -> HandChoiceLog {
    use engine::types::game_state::RevealChoiceRole;
    let mut log = HandChoiceLog::default();
    {
        let pool = &mut runner.state_mut().players[0].mana_pool;
        for _ in 0..x {
            pool.add(engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ));
        }
    }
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
    for _ in 0..40 {
        let state = runner.state();
        if state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(target_player)),
            },
            WaitingFor::RevealChoice {
                player,
                cards,
                cardinality,
                role: RevealChoiceRole::ShowSelection { .. },
                ..
            } => {
                let engine::types::ability::ObjectSelectionCardinality::Exactly { count } =
                    cardinality
                else {
                    panic!("an exact owner pick: {cardinality:?}")
                };
                log.owner_picks.push((*player, cards.clone(), *count));
                GameAction::SelectCards {
                    cards: owner_shows.to_vec(),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => {
                let actions = engine::ai_support::legal_actions(state);
                let offered: Vec<ObjectId> = actions
                    .iter()
                    .filter_map(|action| match action {
                        GameAction::SelectCards { cards } if cards.len() == 1 => Some(cards[0]),
                        _ => None,
                    })
                    .collect();
                if !offered.is_empty() {
                    log.controller_offers.push(offered);
                    GameAction::SelectCards {
                        cards: vec![controller_takes],
                    }
                } else {
                    actions
                        .iter()
                        .find(|action| {
                            matches!(action, GameAction::DecideOptionalEffect { accept: true })
                        })
                        .or_else(|| actions.first())
                        .cloned()
                        .unwrap_or_else(|| panic!("no answer at {:?}", state.waiting_for))
                }
            }
        };
        act(runner, action);
    }
    log
}

struct HandBoard {
    runner: GameRunner,
    spell: ObjectId,
    divination: ObjectId,
    shock: ObjectId,
    bear: ObjectId,
    plains: ObjectId,
}

/// Three players. P1 holds Divination, Shock, a creature card and a land.
fn hand_board(spell_name: &str, oracle: &str, x_cost: bool) -> HandBoard {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, spell_name, false, oracle)
        .with_mana_cost(if x_cost {
            ManaCost::Cost {
                shards: vec![ManaCostShard::X],
                generic: 0,
            }
        } else {
            free_cost()
        })
        .id();
    let divination = sc
        .add_spell_to_hand_from_oracle(P1, "Divination", false, DIVINATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    let bear = sc.add_creature_to_hand(P1, "Grizzly Bears", 2, 2).id();
    let plains = sc.add_land_to_hand(P1, "Plains").id();
    for _ in 0..4 {
        sc.add_card_to_library_top(P0, "Library Card");
    }
    HandBoard {
        runner: sc.build(),
        spell,
        divination,
        shock,
        bear,
        plains,
    }
}

#[test]
fn extract_brain_casts_only_from_the_cards_the_opponent_chose() {
    let mut board = hand_board("Extract Brain", EXTRACT_BRAIN, true);
    let p0_hand = hand_size(&board.runner, P0);
    let log = resolve_hand_choice(
        &mut board.runner,
        board.spell,
        2,
        P1,
        &[board.divination, board.plains],
        board.divination,
    );
    // CR 701.20a: the opponent chooses which two of their four cards.
    assert_eq!(log.owner_picks.len(), 1, "{log:?}");
    let (picker, offered, count) = &log.owner_picks[0];
    assert_eq!((*picker, offered.len(), *count), (P1, 4, 2));
    let state = board.runner.state();
    // Control: Shock and the creature card were not chosen, and a land is not
    // a spell — only Divination may be cast.
    assert_eq!(log.controller_offers, vec![vec![board.divination]]);
    // CR 608.2g: P0 casts it free; it draws P0 two cards and goes to its
    // owner's graveyard.
    assert_eq!(hand_size(&board.runner, P0), p0_hand - 1 + 2);
    assert_eq!(state.objects[&board.divination].zone, Zone::Graveyard);
    assert_eq!(state.objects[&board.divination].owner, P1);
    for card in [board.shock, board.bear, board.plains] {
        assert_eq!(state.objects[&card].zone, Zone::Hand);
    }
}

#[test]
fn extract_brain_with_x_at_least_the_hand_shows_the_whole_hand() {
    let mut board = hand_board("Extract Brain", EXTRACT_BRAIN, true);
    let log = resolve_hand_choice(&mut board.runner, board.spell, 5, P1, &[], board.shock);
    // CR 609.3: with fewer cards than X, all of them are chosen — no prompt.
    assert!(log.owner_picks.is_empty(), "{log:?}");
    let mut offered = log.controller_offers.concat();
    offered.sort();
    // Every spell card of the hand (the creature card too); never the land.
    let mut spells = vec![board.divination, board.shock, board.bear];
    spells.sort();
    assert_eq!(offered, spells);
}

#[test]
fn blackmail_lets_the_revealing_player_choose_the_three_cards() {
    let mut board = hand_board("Blackmail", BLACKMAIL, false);
    let log = resolve_hand_choice(
        &mut board.runner,
        board.spell,
        0,
        P1,
        &[board.divination, board.bear, board.plains],
        board.bear,
    );
    // CR 701.20a: P1 chooses which three of four cards to reveal.
    assert_eq!(log.owner_picks.len(), 1, "{log:?}");
    assert_eq!((log.owner_picks[0].0, log.owner_picks[0].2), (P1, 3));
    // P0 then chooses among exactly the revealed cards — never Shock.
    let mut offered = log.controller_offers.concat();
    offered.sort();
    let mut revealed = vec![board.divination, board.bear, board.plains];
    revealed.sort();
    assert_eq!(offered, revealed);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.bear].zone, Zone::Graveyard);
    assert_eq!(state.objects[&board.shock].zone, Zone::Hand);
}
