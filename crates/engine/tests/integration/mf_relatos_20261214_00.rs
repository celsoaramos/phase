//! Relatos da mesa, rodada de 14/12/2026 00h.
//!
//! Gift of Perfection: "Each opponent reveals cards from the top of their
//! library until they reveal a creature card. Assimilate one of the creature
//! cards revealed this way. Then each opponent puts the other cards they
//! revealed this way on the bottom of their library in a random order."
//! The reveal went to the default "put it into your hand" route, so the
//! revealed creature landed in the OPPONENT's hand and "assimilate one of the
//! creature cards revealed this way" was unimplemented. Now the reveal leaves
//! the cards in the library (CR 701.20b), the caster chooses ONE creature card
//! among every opponent's reveal (CR 608.2d), it is assimilated, and every
//! other revealed card goes to the bottom of its owner's library (CR 400.3).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{Effect, RevealUntilDisposition, ZoneChoiceCandidateSource};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const GIFT: &str = "Each opponent reveals cards from the top of their library until they reveal a creature card. Assimilate one of the creature cards revealed this way. Then each opponent puts the other cards they revealed this way on the bottom of their library in a random order. (To assimilate a card, put it onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and loses all other creature types.)";

fn mana(colors: &[ManaType]) -> Vec<ManaUnit> {
    colors
        .iter()
        .map(|c| ManaUnit::new(*c, ObjectId(0), false, Vec::new()))
        .collect()
}

#[test]
fn gift_of_perfection_parses_reveal_only_choice_and_bottom() {
    let parsed = parse_oracle_text(
        GIFT,
        "Gift of Perfection",
        &[],
        &["Sorcery".to_string()],
        &[],
    );
    let root = &parsed.abilities[0];
    let mut effects = Vec::new();
    let mut node = Some(root);
    while let Some(d) = node {
        effects.push(&*d.effect);
        node = d.sub_ability.as_deref();
    }
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::Unimplemented { .. })),
        "{effects:?}"
    );
    assert!(matches!(
        effects[0],
        Effect::RevealUntil {
            matched_disposition: RevealUntilDisposition::RevealOnly,
            kept_destination: Zone::Library,
            ..
        }
    ));
    assert!(matches!(
        effects[1],
        Effect::ChooseFromZone {
            count: 1,
            candidate_source: ZoneChoiceCandidateSource::Tracked,
            ..
        }
    ));
    assert!(
        effects.iter().any(|e| matches!(
            e,
            Effect::ChangeZoneAll {
                destination: Zone::Library,
                random_order: true,
                ..
            }
        )),
        "{effects:?}"
    );
}

fn make_creature(runner: &mut GameRunner, id: ObjectId, subtype: &str) {
    let obj = runner.state_mut().objects.get_mut(&id).unwrap();
    obj.card_types.core_types.push(CoreType::Creature);
    obj.card_types.subtypes.push(subtype.to_string());
    obj.base_card_types = obj.card_types.clone();
    obj.power = Some(2);
    obj.toughness = Some(2);
    obj.base_power = Some(2);
    obj.base_toughness = Some(2);
    let types = &mut runner.state_mut().all_creature_types;
    for t in [subtype, "Borg"] {
        if !types.iter().any(|x| x == t) {
            types.push(t.to_string());
        }
    }
}

fn cast_gift(scenario: &mut GameScenario) -> ObjectId {
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_mana_pool(
        P0,
        mana(&[
            ManaType::Blue,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ]),
    );
    let mut b = scenario.add_spell_to_hand_from_oracle(P0, "Gift of Perfection", false, GIFT);
    b.with_mana_cost(ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 4,
    });
    b.id()
}

/// Resolve the spell, choosing `pick` when the controller is asked which
/// revealed creature card to assimilate. Returns the offered cards.
fn resolve(runner: &mut GameRunner, gift: ObjectId, pick: Option<ObjectId>) -> Vec<ObjectId> {
    let card_id = runner.state().objects[&gift].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: gift,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Gift of Perfection is castable");
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P0, "the caster chooses");
                offered = cards.clone();
                let chosen = pick.unwrap_or(cards[0]);
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![chosen],
                    })
                    .expect("choose the creature card");
            }
            other => panic!("unexpected state: {other:?}"),
        }
    }
    offered
}

fn assert_assimilated(runner: &mut GameRunner, id: ObjectId, subtype: &str) {
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&id];
    assert_eq!(obj.zone, Zone::Battlefield, "assimilated");
    assert_eq!(obj.controller, P0);
    assert!(obj.card_types.subtypes.iter().any(|s| s == "Borg"));
    assert!(!obj.card_types.subtypes.iter().any(|s| s == subtype));
    assert!(obj.card_types.core_types.contains(&CoreType::Artifact));
    assert_eq!(obj.counters.get(&CounterType::Plus1Plus1).copied(), Some(1));
}

fn bottom(runner: &GameRunner, player: PlayerId, n: usize) -> Vec<ObjectId> {
    let lib = &runner.state().players[player.0 as usize].library;
    lib.iter().rev().take(n).copied().collect()
}

#[test]
fn gift_of_perfection_assimilates_the_revealed_creature_one_opponent() {
    let mut scenario = GameScenario::new();
    let gift = cast_gift(&mut scenario);
    scenario.add_card_to_library_top(P1, "Bottom Filler");
    let found = scenario.add_card_to_library_top(P1, "Elf Scout");
    let top_b = scenario.add_card_to_library_top(P1, "Top Filler B");
    let top_a = scenario.add_card_to_library_top(P1, "Top Filler A");
    let mut runner = scenario.build();
    make_creature(&mut runner, found, "Elf");
    let hand_before = runner.state().players[1].hand.len();

    resolve(&mut runner, gift, None);

    assert_assimilated(&mut runner, found, "Elf");
    assert_eq!(
        runner.state().players[1].hand.len(),
        hand_before,
        "nothing goes to the opponent's hand"
    );
    let bottom_two = bottom(&runner, P1, 2);
    assert!(
        bottom_two.contains(&top_a) && bottom_two.contains(&top_b),
        "the other revealed cards are on the bottom: {bottom_two:?}"
    );
}

/// With two opponents, ONE creature card is assimilated among both reveals;
/// the other opponent's creature card goes to the bottom of its owner's library.
#[test]
fn gift_of_perfection_assimilates_one_among_every_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    let gift = cast_gift(&mut scenario);
    let p2 = PlayerId(2);
    scenario.add_card_to_library_top(P1, "P1 Bottom");
    let p1_found = scenario.add_card_to_library_top(P1, "P1 Elf");
    let p1_miss = scenario.add_card_to_library_top(P1, "P1 Miss");
    scenario.add_card_to_library_top(p2, "P2 Bottom");
    let p2_found = scenario.add_card_to_library_top(p2, "P2 Goblin");
    let mut runner = scenario.build();
    make_creature(&mut runner, p1_found, "Elf");
    make_creature(&mut runner, p2_found, "Goblin");

    let offered = resolve(&mut runner, gift, Some(p2_found));

    assert!(
        offered.contains(&p1_found) && offered.contains(&p2_found),
        "one choice among both opponents' creature cards: {offered:?}"
    );
    assert_eq!(offered.len(), 2, "only creature cards are offered");
    assert_assimilated(&mut runner, p2_found, "Goblin");
    let state = runner.state();
    assert!(
        !state.objects[&p1_found]
            .card_types
            .subtypes
            .iter()
            .any(|s| s == "Borg"),
        "the unchosen creature card is not retyped"
    );
    assert_eq!(state.objects[&p1_found].zone, Zone::Library);
    assert_eq!(state.objects[&p1_found].owner, P1);
    let p1_bottom = bottom(&runner, P1, 2);
    assert!(
        p1_bottom.contains(&p1_found) && p1_bottom.contains(&p1_miss),
        "P1's revealed cards go to the bottom of P1's library: {p1_bottom:?}"
    );
}
