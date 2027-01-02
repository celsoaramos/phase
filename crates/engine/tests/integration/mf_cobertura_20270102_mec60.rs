//! Cobertura (faixa C, mec60): Draugr Necromancer — the exile-with-ice
//! replacement, the cast permission over the opponents' iced cards, and the
//! snow-mana concession that pays those spells.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const DRAUGR: &str = "If a nontoken creature an opponent controls would die, exile that card with an ice counter on it instead.\nYou may cast spells from among cards in exile your opponents own with ice counters on them, and you may spend mana from snow sources as though it were mana of any color to cast those spells.";

fn cost(shards: Vec<ManaCostShard>, generic: u32) -> ManaCost {
    ManaCost::Cost { shards, generic }
}

fn ice() -> CounterType {
    CounterType::Generic("ice".into())
}

/// CR 205.4g: make a battlefield land a snow permanent.
fn make_snow(runner: &mut GameRunner, land: ObjectId) {
    let obj = runner.state_mut().objects.get_mut(&land).unwrap();
    obj.card_types.supertypes.push(Supertype::Snow);
    obj.base_card_types = obj.card_types.clone();
}

/// How the test board's two Islands are set up.
#[derive(Clone, Copy)]
enum Islands {
    Snow,
    Ordinary,
}

/// Three players, P0 in its first main phase with Draugr Necromancer, two
/// Islands and, if `hand` names a color, a {1}{that color} creature card in
/// hand. `owner` owns a {1}{R} creature card in exile with `ice_counters` ice
/// counters on it. Returns the runner, the exiled card and the hand card.
fn draugr_board_with_hand(
    islands: Islands,
    ice_counters: u32,
    owner: PlayerId,
    hand: Option<ManaCostShard>,
) -> (GameRunner, ObjectId, Option<ObjectId>) {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Draugr Necromancer", 4, 4, DRAUGR);
    let iced = s
        .add_creature_to_exile(owner, "Red Bear", 2, 2)
        .with_mana_cost(cost(vec![ManaCostShard::Red], 1))
        .id();
    if ice_counters > 0 {
        s.with_counter(iced, ice(), ice_counters);
    }
    let in_hand = hand.map(|shard| {
        s.add_creature_to_hand(P0, "Hand Creature", 2, 2)
            .with_mana_cost(cost(vec![shard], 1))
            .id()
    });
    let lands = [
        s.add_basic_land(P0, ManaColor::Blue),
        s.add_basic_land(P0, ManaColor::Blue),
    ];
    let mut runner = s.build();
    if matches!(islands, Islands::Snow) {
        for land in lands {
            make_snow(&mut runner, land);
        }
    }
    (runner, iced, in_hand)
}

fn draugr_board(islands: Islands, ice_counters: u32, owner: PlayerId) -> (GameRunner, ObjectId) {
    let (runner, iced, _) = draugr_board_with_hand(islands, ice_counters, owner, None);
    (runner, iced)
}

fn offers_cast(runner: &GameRunner, card: ObjectId) -> bool {
    legal_actions(runner.state()).iter().any(
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == card),
    )
}

/// Cast `card` with automatic payment; true when it reached the stack.
fn cast(runner: &mut GameRunner, card: ObjectId) -> bool {
    let card_id = runner.state().objects[&card].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: card,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
        && runner.state().stack.iter().any(|entry| entry.id == card)
}

/// CR 601.2a + CR 609.4b + CR 107.4h: an opponent's iced card is cast from
/// exile, and mana from snow Islands pays its {R}.
#[test]
fn draugr_casts_an_opponents_iced_card_with_snow_mana() {
    let (mut runner, iced) = draugr_board(Islands::Snow, 1, P1);
    assert!(offers_cast(&runner, iced));
    assert!(cast(&mut runner, iced));
    runner.resolve_top();
    assert!(runner.state().battlefield.contains(&iced));
    assert_eq!(runner.state().objects[&iced].controller, P0);
}

/// CR 609.4b: the concession names mana from snow sources; ordinary blue mana
/// still cannot pay the {R}.
#[test]
fn draugr_ordinary_mana_does_not_pay_the_wrong_color() {
    let (mut runner, iced) = draugr_board(Islands::Ordinary, 1, P2);
    assert!(!cast(&mut runner, iced));
    assert!(runner.state().battlefield.iter().all(|id| {
        let obj = &runner.state().objects[id];
        !obj.tapped
    }));
}

/// CR 122.1: without an ice counter the exiled card is outside the pool.
#[test]
fn draugr_ignores_exiled_cards_without_ice() {
    let (runner, iced) = draugr_board(Islands::Snow, 0, P1);
    assert!(!offers_cast(&runner, iced));
}

/// CR 108.3: the pool is cards the opponents own; P0's own iced card is not in it.
#[test]
fn draugr_ignores_iced_cards_you_own() {
    let (runner, iced) = draugr_board(Islands::Snow, 1, P0);
    assert!(!offers_cast(&runner, iced));
}

/// CR 609.4b: the snow concession applies only to "those spells" — a red
/// spell from P0's hand is still unpayable with blue snow mana.
#[test]
fn draugr_snow_mana_pays_only_the_exiled_spells() {
    let (mut runner, _, hand) =
        draugr_board_with_hand(Islands::Snow, 1, P1, Some(ManaCostShard::Red));
    assert!(!cast(&mut runner, hand.unwrap()));
}

/// CR 106.1 + CR 107.4h: Draugr leaves ordinary payment alone — snow Islands
/// still pay a blue spell from hand the usual way.
#[test]
fn draugr_leaves_auto_tap_for_ordinary_cards_unchanged() {
    let (mut runner, _, hand) =
        draugr_board_with_hand(Islands::Snow, 1, P1, Some(ManaCostShard::Blue));
    assert!(cast(&mut runner, hand.unwrap()));
}

/// CR 614.1a + CR 122.1: an opponent's nontoken creature that would die is
/// exiled with an ice counter instead; P0's own creature still dies.
#[test]
fn draugr_exiles_opponents_dying_creatures_with_ice() {
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Draugr Necromancer", 4, 4, DRAUGR);
    let theirs = s.add_creature(P2, "Their Bear", 2, 2).id();
    let mine = s.add_creature(P0, "My Bear", 2, 2).id();
    let bolt = s
        .add_spell_to_hand_from_oracle(P0, "Twin Bolt", false, "Destroy two target creatures.")
        .with_mana_cost(cost(Vec::new(), 0))
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&bolt].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast Twin Bolt");
    runner
        .act(GameAction::SelectTargets {
            targets: vec![
                engine::types::ability::TargetRef::Object(theirs),
                engine::types::ability::TargetRef::Object(mine),
            ],
        })
        .expect("targets are accepted");
    runner.resolve_top();
    let state = runner.state();
    assert!(state.exile.contains(&theirs));
    assert_eq!(state.objects[&theirs].counters.get(&ice()), Some(&1));
    assert!(state.players[0].graveyard.contains(&mine));
}
