//! MagicFinder coverage, lane C (mec59): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, PlayerManaAbilityRef};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

// ---------------------------------------------------------------------------
// Channel
// ---------------------------------------------------------------------------

const CHANNEL: &str = "Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.";

/// Three players, P0 active in its first main phase with Channel in hand and
/// two Forests.
fn channel_board() -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    s.add_basic_land(P0, ManaColor::Green);
    s.add_basic_land(P0, ManaColor::Green);
    let channel = s
        .add_spell_to_hand_from_oracle(P0, "Channel", false, CHANNEL)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 0,
        })
        .id();
    (s.build(), channel)
}

fn channel_resolved() -> GameRunner {
    let (mut runner, channel) = channel_board();
    runner.cast(channel).resolve();
    assert_eq!(
        runner.state().waiting_for,
        WaitingFor::Priority { player: P0 },
        "Channel resolved and P0 holds priority again"
    );
    runner
}

fn player_mana_offers(state: &GameState) -> Vec<PlayerManaAbilityRef> {
    legal_actions(state)
        .into_iter()
        .filter_map(|action| match action {
            GameAction::ActivatePlayerManaAbility { ability } => Some(ability),
            _ => None,
        })
        .collect()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn colorless(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize]
        .mana_pool
        .count_color(ManaType::Colorless)
}

#[test]
fn channel_lets_its_caster_pay_one_life_for_colorless_mana_any_number_of_times() {
    let mut runner = channel_resolved();
    let offers = player_mana_offers(runner.state());
    assert_eq!(
        offers.len(),
        1,
        "P0 has the granted mana ability: {offers:?}"
    );
    let ability = offers[0];

    for paid in 1..=3 {
        runner
            .act(GameAction::ActivatePlayerManaAbility { ability })
            .expect("P0 pays 1 life for {C}");
        assert_eq!(life(&runner, P0), 20 - paid);
        assert_eq!(colorless(&runner, P0), paid as usize);
        // CR 605.3b: the mana ability does not use the stack; P0 keeps priority.
        assert_eq!(
            runner.state().waiting_for,
            WaitingFor::Priority { player: P0 }
        );
        assert!(runner.state().stack.is_empty());
    }
    assert_eq!(life(&runner, P1), 20, "no other player pays");
    assert_eq!(life(&runner, P2), 20, "no other player pays");
}

#[test]
fn channel_mana_is_activated_while_paying_a_cost() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.enter_mana_payment(P0, None);
    assert!(
        player_mana_offers(runner.state()).contains(&ability),
        "CR 605.3a: offered in the mana payment window"
    );
    runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .expect("P0 activates it while paying");
    assert_eq!(life(&runner, P0), 19);
    assert_eq!(colorless(&runner, P0), 1);
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::ManaPayment { player, .. } if player == P0
        ),
        "the payment window stays open"
    );
}

#[test]
fn channel_grants_nothing_to_the_other_players() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    {
        let st = runner.state_mut();
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "control: P1 has no granted mana ability"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(life(&runner, P1), 20);
    assert_eq!(life(&runner, P0), 20);
    assert_eq!(colorless(&runner, P1), 0);
}

#[test]
fn channel_ends_at_end_of_turn() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.advance_to_end_step();
    if runner.state().waiting_for == (WaitingFor::Priority { player: P0 }) {
        assert!(
            !player_mana_offers(runner.state()).is_empty(),
            "still offered in P0's own end step"
        );
    }
    // Cross into the next player's turn.
    for _ in 0..30 {
        if runner.state().active_player != P0 {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass toward the next turn");
    }
    assert_ne!(runner.state().active_player, P0);
    {
        let st = runner.state_mut();
        st.priority_player = P0;
        st.waiting_for = WaitingFor::Priority { player: P0 };
    }
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "CR 514.2: the until-end-of-turn grant is gone"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(life(&runner, P0), 20);
}

#[test]
fn channel_cannot_be_paid_without_life() {
    let mut runner = channel_resolved();
    let ability = player_mana_offers(runner.state())[0];
    runner.state_mut().players[0].life = 0;
    assert!(
        player_mana_offers(runner.state()).is_empty(),
        "CR 119.4: 1 life can't be paid from 0 life"
    );
    assert!(runner
        .act(GameAction::ActivatePlayerManaAbility { ability })
        .is_err());
    assert_eq!(colorless(&runner, P0), 0);
}

// ---------------------------------------------------------------------------
// Hinder
// ---------------------------------------------------------------------------

const HINDER: &str = "Counter target spell. If that spell is countered this way, put that card on your choice of the top or bottom of its owner's library instead of into that player's graveyard.";
const SPELL_CRUMPLE: &str = "Counter target spell. If that spell is countered this way, put it on the bottom of its owner's library instead of into that player's graveyard.";

/// P1's instant, put straight onto the stack under P1's control.
fn p1_spell_on_stack(runner: &mut GameRunner) -> ObjectId {
    use engine::types::card_type::CoreType;
    use engine::types::game_state::{CastingVariant, StackEntry, StackEntryKind};
    use engine::types::identifiers::CardId;
    use engine::types::zones::Zone;
    let spell = engine::game::zones::create_object(
        runner.state_mut(),
        CardId(5901),
        P1,
        "Shock".to_string(),
        Zone::Stack,
    );
    runner
        .state_mut()
        .objects
        .get_mut(&spell)
        .expect("created spell")
        .card_types
        .core_types = vec![CoreType::Instant];
    runner.state_mut().stack.push_back(StackEntry {
        id: spell,
        source_id: spell,
        controller: P1,
        kind: StackEntryKind::Spell {
            card_id: CardId(5901),
            ability: None,
            casting_variant: CastingVariant::Normal,
            actual_mana_spent: 0,
        },
    });
    spell
}

/// Three players; P0 holds the counterspell and two Islands; P1's library has
/// three cards so the top and bottom are told apart.
fn counter_board(name: &str, oracle: &str) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    s.add_basic_land(P0, ManaColor::Blue);
    s.add_basic_land(P0, ManaColor::Blue);
    s.with_library_top(P1, &["Library A", "Library B", "Library C"]);
    let counter = s
        .add_spell_to_hand_from_oracle(P0, name, true, oracle)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        })
        .id();
    let mut runner = s.build();
    let library = runner.state().library_of(P1).iter().copied().collect();
    let spell = p1_spell_on_stack(&mut runner);
    (runner, counter, spell, library)
}

/// Cast the counterspell at `spell` and pass priority until it needs an answer
/// or the stack is empty.
fn cast_counter(runner: &mut GameRunner, counter: ObjectId, spell: ObjectId) {
    runner.cast(counter).target_objects(&[spell]).commit();
    for _ in 0..16 {
        if runner.state().stack.is_empty()
            || matches!(
                runner.state().waiting_for,
                WaitingFor::TopOrBottomChoice { .. }
            )
        {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("pass priority to resolve the counterspell");
    }
}

fn p1_library(runner: &GameRunner) -> Vec<ObjectId> {
    runner.state().library_of(P1).iter().copied().collect()
}

fn finish_stack(runner: &mut GameRunner) {
    for _ in 0..16 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("finish the stack");
    }
}

#[test]
fn hinder_asks_its_caster_and_puts_the_card_on_top() {
    let (mut runner, hinder, spell, library) = counter_board("Hinder", HINDER);
    cast_counter(&mut runner, hinder, spell);
    match &runner.state().waiting_for {
        WaitingFor::TopOrBottomChoice {
            player, object_id, ..
        } => {
            assert_eq!(*player, P0, "\"your choice\": Hinder's controller chooses");
            assert_eq!(*object_id, spell);
        }
        other => panic!("expected the top-or-bottom choice, got {other:?}"),
    }
    // The choice comes before the counter: the spell is still on the stack.
    assert!(runner.state().stack.iter().any(|entry| entry.id == spell));
    runner
        .act(GameAction::ChooseTopOrBottom { top: true })
        .expect("P0 chooses the top");
    finish_stack(&mut runner);

    let mut expected = vec![spell];
    expected.extend(library);
    assert_eq!(
        p1_library(&runner),
        expected,
        "the countered card is on top"
    );
    assert!(runner.state().stack.is_empty());
    assert!(!runner.state().players[1].graveyard.contains(&spell));
    assert!(
        runner.state().players[0].graveyard.contains(&hinder),
        "Hinder itself finishes resolving into its owner's graveyard"
    );
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { .. }
    ));
}

#[test]
fn hinder_can_put_the_card_on_the_bottom() {
    let (mut runner, hinder, spell, library) = counter_board("Hinder", HINDER);
    cast_counter(&mut runner, hinder, spell);
    runner
        .act(GameAction::ChooseTopOrBottom { top: false })
        .expect("P0 chooses the bottom");
    finish_stack(&mut runner);

    let mut expected = library;
    expected.push(spell);
    assert_eq!(
        p1_library(&runner),
        expected,
        "the countered card is on the bottom"
    );
    assert!(!runner.state().players[1].graveyard.contains(&spell));
    assert!(!runner.state().players[2].library.contains(&spell));
}

/// Control: an uncounterable spell is not countered, so nothing is asked and
/// the spell stays on the stack.
#[test]
fn hinder_asks_nothing_when_the_spell_cannot_be_countered() {
    use engine::types::ability::StaticDefinition;
    use engine::types::statics::StaticMode;
    let (mut runner, hinder, spell, library) = counter_board("Hinder", HINDER);
    runner
        .state_mut()
        .objects
        .get_mut(&spell)
        .expect("spell")
        .static_definitions
        .push(StaticDefinition::new(StaticMode::CantBeCountered));
    runner.cast(hinder).target_objects(&[spell]).commit();
    for _ in 0..16 {
        assert!(
            !matches!(
                runner.state().waiting_for,
                WaitingFor::TopOrBottomChoice { .. }
            ),
            "an uncounterable spell raises no top-or-bottom choice"
        );
        if !runner.state().stack.iter().any(|entry| entry.id == hinder) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    assert!(
        runner.state().stack.iter().any(|entry| entry.id == spell),
        "the spell is still on the stack"
    );
    assert_eq!(p1_library(&runner), library);
}

/// Control: a fixed-end redirect (Spell Crumple) still moves the card without
/// asking anyone.
#[test]
fn fixed_end_counter_redirect_asks_nothing() {
    let (mut runner, crumple, spell, library) = counter_board("Spell Crumple", SPELL_CRUMPLE);
    cast_counter(&mut runner, crumple, spell);
    assert!(!matches!(
        runner.state().waiting_for,
        WaitingFor::TopOrBottomChoice { .. }
    ));
    finish_stack(&mut runner);
    let mut expected = library;
    expected.push(spell);
    assert_eq!(p1_library(&runner), expected);
}

// ---------------------------------------------------------------------------
// Cultivator Drone
// ---------------------------------------------------------------------------

const CULTIVATOR_DRONE: &str = "Devoid (This card has no color.)\n{T}: Add {C}. Spend this mana only to cast a colorless spell, activate an ability of a colorless permanent, or pay a cost that contains {C}.";

fn cost(shards: Vec<ManaCostShard>, generic: u32) -> ManaCost {
    ManaCost::Cost { shards, generic }
}

/// Three players, P0 active in its first main phase with `drones` Cultivator
/// Drones (each a {2}{U} Devoid creature) and no other mana.
fn drone_board(drones: usize) -> (GameScenario, Vec<ObjectId>) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    let ids = (0..drones)
        .map(|_| {
            s.add_creature_from_oracle(P0, "Cultivator Drone", 2, 3, CULTIVATOR_DRONE)
                .with_mana_cost(cost(vec![ManaCostShard::Blue], 2))
                .id()
        })
        .collect();
    (s, ids)
}

fn is_colorless(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].color.is_empty()
}

fn on_battlefield(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().battlefield.contains(&id)
}

#[test]
fn cultivator_drone_mana_casts_a_colorless_spell() {
    let (mut s, drones) = drone_board(2);
    let relic = s
        .add_artifact_to_hand_from_oracle(P0, "Bone Relic", "{T}: You gain 1 life.")
        .with_mana_cost(cost(Vec::new(), 2))
        .id();
    let mut runner = s.build();
    assert!(
        is_colorless(&runner, drones[0]),
        "Devoid: the Drone has no color"
    );
    runner
        .cast(relic)
        .try_resolve()
        .expect("two Drone mana pay for a colorless artifact spell");
    assert!(on_battlefield(&runner, relic));
}

/// Control: the same mana can't pay the generic part of a colored spell with no
/// {C} in its cost, while a Wastes' unrestricted {C} can.
#[test]
fn cultivator_drone_mana_cannot_pay_a_colored_spell_without_colorless_symbol() {
    let build = |wastes: bool| {
        let (mut s, _) = drone_board(if wastes { 0 } else { 1 });
        if wastes {
            s.add_land_from_oracle(P0, "Wastes", "{T}: Add {C}.");
        }
        s.add_basic_land(P0, ManaColor::Green);
        let bears = s
            .add_creature_to_hand_from_oracle(P0, "Grove Bears", 2, 2, "")
            .with_mana_cost(cost(vec![ManaCostShard::Green], 1))
            .id();
        (s.build(), bears)
    };
    let (mut runner, bears) = build(false);
    assert!(
        runner.cast(bears).try_resolve().is_err(),
        "Drone mana can't pay the {{1}} of a green spell"
    );
    assert!(!on_battlefield(&runner, bears));

    let (mut runner, bears) = build(true);
    runner
        .cast(bears)
        .try_resolve()
        .expect("unrestricted colorless mana pays the {1}");
    assert!(on_battlefield(&runner, bears));
}

/// CR 107.4c: a colored spell whose cost contains {C} may be paid with Drone
/// mana in every part of that cost, its generic symbol included; the same spell
/// costing {2}{U} may not.
#[test]
fn cultivator_drone_mana_pays_every_part_of_a_cost_that_contains_colorless() {
    let build = |shards: Vec<ManaCostShard>, generic: u32| {
        let (mut s, _) = drone_board(2);
        s.add_basic_land(P0, ManaColor::Blue);
        let seer = s
            .add_creature_to_hand_from_oracle(P0, "Void Seer", 3, 3, "")
            .with_mana_cost(cost(shards, generic))
            .id();
        (s.build(), seer)
    };
    let (mut runner, seer) = build(vec![ManaCostShard::Colorless, ManaCostShard::Blue], 1);
    assert!(!is_colorless(&runner, seer), "the spell is blue");
    runner
        .cast(seer)
        .try_resolve()
        .expect("Drone mana pays {1}{C} of a {1}{C}{U} spell");
    assert!(on_battlefield(&runner, seer));

    let (mut runner, seer) = build(vec![ManaCostShard::Blue], 2);
    assert!(
        runner.cast(seer).try_resolve().is_err(),
        "a {{2}}{{U}} spell has no {{C}}: Drone mana can't pay it"
    );
    assert!(!on_battlefield(&runner, seer));
}

/// CR 602.2b: Drone mana pays an ability of a colorless permanent, not an
/// ability of a colored one.
#[test]
fn cultivator_drone_mana_activates_abilities_of_colorless_permanents_only() {
    let build = |colorless: bool| {
        let (mut s, _) = drone_board(2);
        let source = if colorless {
            s.add_artifact_from_oracle(P0, "Prayer Idol", "{2}: You gain 1 life.")
                .id()
        } else {
            s.add_enchantment_from_oracle(P0, "Prayer Garden", "{2}: You gain 1 life.")
                .with_color(vec![ManaColor::Green])
                .id()
        };
        (s.build(), source)
    };
    let (mut runner, idol) = build(true);
    let before = life(&runner, P0);
    runner
        .activate(idol, 0)
        .try_resolve()
        .expect("Drone mana pays the ability of a colorless artifact");
    assert_eq!(life(&runner, P0), before + 1);
    assert_eq!(life(&runner, P1), 20);
    assert_eq!(life(&runner, P2), 20);

    let (mut runner, garden) = build(false);
    let before = life(&runner, P0);
    assert!(
        runner
            .act(GameAction::ActivateAbility {
                source_id: garden,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err(),
        "Drone mana can't pay the ability of a green enchantment"
    );
    assert_eq!(life(&runner, P0), before);
    assert!(runner.state().stack.is_empty());
}

/// CR 106.6 + CR 107.4c: the Drone's mana carries one restriction that reads a
/// cost paid while something resolves by its symbols: payable when it contains
/// {C} (the card's ruling: "you may pay {1}{C}"), and not otherwise.
#[test]
fn cultivator_drone_mana_pays_an_effect_cost_only_when_it_contains_colorless() {
    use engine::types::mana::{CostSymbols, PaymentContext};
    let (s, drones) = drone_board(1);
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: drones[0],
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Drone's mana ability is activated");
    let units: Vec<_> = runner.state().players[0].mana_pool.units().collect();
    assert_eq!(units.len(), 1, "one {{C}} in the pool");
    assert_eq!(
        units[0].restrictions.len(),
        1,
        "{:?}",
        units[0].restrictions
    );
    let restriction = &units[0].restrictions[0];
    let with_c = CostSymbols::of(&cost(vec![ManaCostShard::Colorless], 1));
    let without_c = CostSymbols::of(&cost(Vec::new(), 2));
    assert!(restriction.allows(&PaymentContext::Effect(with_c)));
    assert!(!restriction.allows(&PaymentContext::Effect(without_c)));
}

const POTENTIAL_HORIZON: &str = "If you were the starting player, this land enters tapped.\n{T}, Sacrifice this land: Search your library for a land card with a basic land type, put it onto the battlefield, then shuffle.";

/// Plays Potential Horizon for P0 with `starting` as the game's starting player
/// and reports whether it entered tapped.
fn horizon_enters_tapped(starting: PlayerId) -> bool {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    let land = s
        .add_land_to_hand(P0, "Potential Horizon")
        .from_oracle_text(POTENTIAL_HORIZON)
        .id();
    let mut runner = s.build();
    runner.state_mut().current_starting_player = starting;
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is played");
    assert!(on_battlefield(&runner, land));
    runner.state().objects[&land].tapped
}

/// CR 614.1d + CR 103.1: "If you were the starting player, this land enters
/// tapped" taps it only for the starting player; another player's land enters
/// untapped.
#[test]
fn starting_player_land_enters_tapped_only_for_the_starting_player() {
    assert!(
        horizon_enters_tapped(P0),
        "the starting player's land enters tapped"
    );
    assert!(
        !horizon_enters_tapped(P1),
        "a player who didn't start plays it untapped"
    );
    assert!(!horizon_enters_tapped(P2));
}

// ---------------------------------------------------------------------------
// Fasting
// ---------------------------------------------------------------------------

const FASTING: &str = "At the beginning of your upkeep, put a hunger counter on this enchantment. Then destroy this enchantment if it has five or more hunger counters on it.\nIf you would begin your draw step, you may skip that step instead. If you do, you gain 2 life.\nWhen you draw a card, destroy this enchantment.";

/// Three players; P0 in its upkeep with Fasting on the battlefield and cards in
/// its library. P0 passes priority around the table, which moves the turn
/// toward its draw step. `answer` is P0's reply to the skip, if one is asked.
/// Returns the runner and Fasting's id.
fn fasting_reaches_draw_step(answer: Option<usize>) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::Upkeep);
    for _ in 0..3 {
        s.add_card_to_library_top(P0, "Island");
    }
    let fasting = s.add_enchantment_from_oracle(P0, "Fasting", FASTING).id();
    let mut runner = s.build();
    for _ in 0..3 {
        if !matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            || runner.state().phase != Phase::Upkeep
        {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    if let Some(index) = answer {
        let WaitingFor::ReplacementChoice { player, .. } = &runner.state().waiting_for else {
            panic!(
                "the draw step's skip must be offered, got {:?}",
                runner.state().waiting_for
            );
        };
        assert_eq!(*player, P0, "the skip is P0's choice");
        runner
            .act(GameAction::ChooseReplacement { index })
            .expect("the skip answer is accepted");
    }
    (runner, fasting)
}

/// CR 614.1b + CR 614.10 + CR 500.11: accepting Fasting's skip passes over the
/// draw step — no card drawn, so Fasting isn't destroyed — and "if you do" gains
/// 2 life; the turn goes on to the main phase.
#[test]
fn fasting_skips_the_draw_step_and_gains_two_life() {
    let (runner, fasting) = fasting_reaches_draw_step(Some(0));
    let state = runner.state();
    assert_eq!(state.players[0].life, 22, "if you do, you gain 2 life");
    assert_eq!(state.players[0].hand.len(), 0, "the draw step never began");
    assert_eq!(state.players[0].library.len(), 3);
    assert_eq!(state.phase, Phase::PreCombatMain);
    assert!(
        on_battlefield(&runner, fasting),
        "no draw, so Fasting stays"
    );
}

/// Control: declining keeps the draw step — P0 draws, gains nothing, and
/// Fasting's "When you draw a card" trigger destroys it.
#[test]
fn fasting_declined_draws_and_destroys_fasting() {
    let (mut runner, fasting) = fasting_reaches_draw_step(Some(1));
    assert_eq!(runner.state().players[0].life, 20);
    assert_eq!(runner.state().players[0].hand.len(), 1, "the draw happened");
    runner.resolve_top();
    assert!(
        !on_battlefield(&runner, fasting),
        "drawing destroys Fasting"
    );
}

/// Control: the skip is only for its controller's draw step — on P1's turn, P1
/// draws with no prompt.
#[test]
fn fasting_does_not_offer_an_opponents_draw_step() {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::Upkeep);
    s.add_card_to_library_top(P1, "Island");
    s.add_enchantment_from_oracle(P0, "Fasting", FASTING);
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    for _ in 0..3 {
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::ReplacementChoice { .. }
        ),
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().players[1].hand.len(), 1, "P1 drew");
    assert_eq!(runner.state().players[0].life, 20);
}

// ---------------------------------------------------------------------------
// Desert Cenote
// ---------------------------------------------------------------------------

const DESERT_CENOTE: &str = "If you were the starting player, this land enters tapped.\nAs this land enters, choose up to two colors from among cards in your hand.\n{T}: Add {C}.\n{T}: Add one mana of a chosen color.";

/// Three players, P1 the starting player. P0, in its first main phase, holds
/// Desert Cenote, a white creature, a red creature and a white-and-blue
/// creature, and plays the land; it stops at the as-enters color choice.
fn cenote_played(starting: PlayerId) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    let land = s
        .add_land_to_hand(P0, "Desert Cenote")
        .from_oracle_text(DESERT_CENOTE)
        .id();
    s.add_creature_to_hand(P0, "White Bear", 2, 2)
        .with_color(vec![ManaColor::White]);
    s.add_creature_to_hand(P0, "Red Bear", 2, 2)
        .with_mana_cost(cost(vec![ManaCostShard::Red], 0));
    s.add_creature_to_hand(P0, "Azorius Bear", 2, 2)
        .with_color(vec![ManaColor::White, ManaColor::Blue]);
    // A green card in another player's hand is not among P0's cards.
    s.add_creature_to_hand(P1, "Green Bear", 2, 2)
        .with_color(vec![ManaColor::Green]);
    let mut runner = s.build();
    runner.state_mut().current_starting_player = starting;
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is played");
    (runner, land)
}

fn cenote_options(runner: &GameRunner) -> Vec<String> {
    let WaitingFor::NamedChoice {
        player, options, ..
    } = &runner.state().waiting_for
    else {
        panic!(
            "the as-enters color choice must be asked, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(*player, P0, "the land's controller chooses");
    options.clone()
}

fn cenote_choose(runner: &mut GameRunner, choice: &str) {
    runner
        .act(GameAction::ChooseOption {
            choice: choice.to_string(),
        })
        .expect("the color choice is accepted");
}

/// The mana types P0 may tap Desert Cenote's second ability for.
fn cenote_chosen_color_offers(runner: &GameRunner, land: ObjectId) -> Vec<ManaType> {
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    let mut types: Vec<ManaType> = grouped
        .get(&land)
        .into_iter()
        .flatten()
        .filter_map(|action| match action {
            GameAction::TapLandForMana { selection }
            | GameAction::ActivateManaSource { selection }
                if selection.ability_index == Some(1) =>
            {
                Some(selection.mana_type)
            }
            _ => None,
        })
        .collect();
    types.sort_by_key(|t| format!("{t:?}"));
    types.dedup();
    types
}

fn pool_of(runner: &GameRunner, color: ManaType) -> usize {
    runner.state().players[0].mana_pool.count_color(color)
}

/// CR 105.2 + CR 608.2d: "choose up to two colors from among cards in your
/// hand" offers every set of at most two of the colors of P0's own hand —
/// white, blue and red here, never another player's green — the empty set
/// included.
#[test]
fn desert_cenote_offers_up_to_two_colors_among_its_controllers_hand() {
    let (runner, _) = cenote_played(P1);
    let mut options = cenote_options(&runner);
    options.sort();
    let mut expected = vec![
        "No color",
        "White",
        "Blue",
        "Red",
        "White, Blue",
        "White, Red",
        "Blue, Red",
    ];
    expected.sort();
    assert_eq!(options, expected);
}

/// CR 106.1: with white and red chosen, "one mana of a chosen color" makes
/// either — and only those; P0 taps it for red.
#[test]
fn desert_cenote_taps_for_either_chosen_color() {
    let (mut runner, land) = cenote_played(P1);
    cenote_choose(&mut runner, "White, Red");
    assert!(on_battlefield(&runner, land));
    assert!(
        !runner.state().objects[&land].tapped,
        "a player who didn't start plays it untapped"
    );
    assert_eq!(
        cenote_chosen_color_offers(&runner, land),
        vec![ManaType::Red, ManaType::White]
    );
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    let action = grouped
        .get(&land)
        .into_iter()
        .flatten()
        .find(|action| match action {
            GameAction::TapLandForMana { selection }
            | GameAction::ActivateManaSource { selection } => {
                selection.ability_index == Some(1) && selection.mana_type == ManaType::Red
            }
            _ => false,
        })
        .cloned()
        .expect("the red row is offered");
    runner.act(action).expect("tap for red");
    if let WaitingFor::ChooseManaColor { .. } = runner.state().waiting_for {
        runner
            .act(GameAction::ChooseManaColor {
                choice: engine::types::game_state::ManaChoice::SingleColor(ManaType::Red),
                count: 1,
            })
            .expect("answer red");
    }
    assert_eq!(pool_of(&runner, ManaType::Red), 1);
    assert_eq!(pool_of(&runner, ManaType::White), 0);
    assert!(runner.state().objects[&land].tapped);
}

/// CR 106.1 + CR 601.2g: paying a spell's cost, the auto-tap uses Cenote for a
/// chosen color — red pays Red Bear's {R} — and not for one that wasn't
/// chosen.
#[test]
fn desert_cenote_pays_a_spell_of_a_chosen_color_only() {
    for (choice, payable) in [("White, Red", true), ("White, Blue", false)] {
        let (mut runner, land) = cenote_played(P1);
        cenote_choose(&mut runner, choice);
        let bear = runner.state().players[0]
            .hand
            .iter()
            .copied()
            .find(|id| runner.state().objects[id].name == "Red Bear")
            .expect("Red Bear in hand");
        let card_id = runner.state().objects[&bear].card_id;
        let cast = runner
            .act(GameAction::CastSpell {
                object_id: bear,
                card_id,
                targets: Vec::new(),
                payment_mode: Default::default(),
            })
            .is_ok()
            && runner.state().stack.iter().any(|entry| entry.id == bear);
        assert_eq!(cast, payable, "{choice}");
        assert_eq!(runner.state().objects[&land].tapped, payable, "{choice}");
    }
}

/// CR 106.1: one chosen color taps for that color alone.
#[test]
fn desert_cenote_with_one_chosen_color_makes_that_color() {
    let (mut runner, land) = cenote_played(P1);
    cenote_choose(&mut runner, "Blue");
    assert_eq!(
        cenote_chosen_color_offers(&runner, land),
        vec![ManaType::Blue]
    );
}

/// CR 106.5: choosing no color leaves "one mana of a chosen color" with no
/// type to make, so only {C} is offered.
#[test]
fn desert_cenote_with_no_chosen_color_makes_only_colorless() {
    let (mut runner, land) = cenote_played(P1);
    cenote_choose(&mut runner, "No color");
    assert!(on_battlefield(&runner, land));
    assert!(cenote_chosen_color_offers(&runner, land).is_empty());
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    assert!(
        grouped
            .get(&land)
            .into_iter()
            .flatten()
            .any(|action| matches!(
                action,
                GameAction::TapLandForMana { selection }
                    | GameAction::ActivateManaSource { selection }
                    if selection.mana_type == ManaType::Colorless
            )),
        "the {{C}} ability still works"
    );
}

/// CR 614.1d + CR 103.1: the starting player's Cenote enters tapped; the
/// choice is still made.
#[test]
fn desert_cenote_enters_tapped_for_the_starting_player() {
    let (mut runner, land) = cenote_played(P0);
    cenote_choose(&mut runner, "White, Blue");
    assert!(on_battlefield(&runner, land));
    assert!(runner.state().objects[&land].tapped);
}

// ---------------------------------------------------------------------------
// Primal Prayers
// ---------------------------------------------------------------------------

const PRIMAL_PRAYERS: &str = "When this enchantment enters, you get {E}{E} (two energy counters).\nYou may cast creature spells with mana value 3 or less by paying {E} rather than paying their mana costs. If you cast a spell this way, you may cast it as though it had flash.";

/// Three players; P0 in its upkeep, with no mana, `energy` energy, Primal
/// Prayers on the battlefield and a creature spell of mana value `mana_value`
/// in hand. Reports whether P0 can cast it now, and P0's energy afterwards.
fn prayers_upkeep_cast(energy: u32, mana_value: u32) -> (bool, u32) {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::Upkeep);
    s.add_enchantment_from_oracle(P0, "Primal Prayers", PRIMAL_PRAYERS);
    let spell = s
        .add_creature_to_hand(P0, "Green Beast", 2, 2)
        .with_mana_cost(cost(vec![ManaCostShard::Green], mana_value - 1))
        .id();
    let mut runner = s.build();
    runner.state_mut().players[0].energy = energy;
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
        && runner.state().stack.iter().any(|entry| entry.id == spell);
    (cast, runner.state().players[0].energy)
}

/// CR 118.9 + CR 601.3b: paying {E} instead of the mana cost casts a creature
/// spell of mana value 3 or less in the upkeep, as though it had flash.
#[test]
fn primal_prayers_casts_a_small_creature_at_instant_speed_for_energy() {
    assert_eq!(prayers_upkeep_cast(2, 2), (true, 1));
    assert_eq!(prayers_upkeep_cast(1, 3), (true, 0));
}

/// Control: a creature of mana value 4 isn't covered, and with no energy the
/// cost can't be paid — neither gets flash.
#[test]
fn primal_prayers_needs_energy_and_mana_value_three_or_less() {
    assert_eq!(prayers_upkeep_cast(2, 4), (false, 2));
    assert_eq!(prayers_upkeep_cast(0, 2), (false, 0));
}

/// CR 603.2: entering gives its controller two energy, and no one else.
#[test]
fn primal_prayers_entering_gives_two_energy() {
    let mut s = GameScenario::new_n_player(3, 59);
    s.at_phase(Phase::PreCombatMain);
    let prayers = s
        .add_enchantment_to_hand_from_oracle(P0, "Primal Prayers", PRIMAL_PRAYERS)
        .with_mana_cost(cost(vec![ManaCostShard::Green], 0))
        .id();
    s.with_mana_pool(
        P0,
        vec![engine::types::mana::ManaUnit::new(
            ManaType::Green,
            ObjectId(9_900),
            false,
            vec![],
        )],
    );
    let mut runner = s.build();
    let card_id = runner.state().objects[&prayers].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: prayers,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast Primal Prayers");
    runner.advance_until_stack_empty();
    assert!(on_battlefield(&runner, prayers));
    assert_eq!(runner.state().players[0].energy, 2);
    assert_eq!(runner.state().players[1].energy, 0);
    assert_eq!(runner.state().players[2].energy, 0);
}
