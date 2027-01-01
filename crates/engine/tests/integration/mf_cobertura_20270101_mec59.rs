//! MagicFinder coverage, lane C (mec59): cards played through the engine with
//! their real Oracle text, each beside a control case, on a three-player
//! table.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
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
