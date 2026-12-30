//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 35: cartas da triagem
//! que pediam peça nova no motor. Cada teste joga a carta pelo motor com o
//! texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{DigRestOrder, Effect, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn tokens_named(state: &GameState, name: &str) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].is_token && state.objects[id].name == name)
        .collect()
}

// ---------------------------------------------------------------------------
// Night Soil: an exile cost paid from a single graveyard
// ---------------------------------------------------------------------------

const NIGHT_SOIL: &str = "{1}, Exile two creature cards from a single graveyard: Create a 1/1 green Saproling creature token.";

/// A three-player table where Night Soil's controller has one creature card in
/// their graveyard and each opponent has the given number, plus a land card.
fn night_soil_table(
    p1_creatures: usize,
    p2_creatures: usize,
) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 4111);
    sc.at_phase(Phase::PreCombatMain);
    let soil = sc
        .add_enchantment_from_oracle(P0, "Night Soil", NIGHT_SOIL)
        .id();
    let own = sc.add_creature_to_graveyard(P0, "Own Corpse", 2, 2).id();
    let p1 = (0..p1_creatures)
        .map(|i| {
            sc.add_creature_to_graveyard(P1, &format!("First Corpse {i}"), 2, 2)
                .id()
        })
        .collect();
    let p2 = (0..p2_creatures)
        .map(|i| {
            sc.add_creature_to_graveyard(P2, &format!("Second Corpse {i}"), 2, 2)
                .id()
        })
        .collect();
    sc.add_land_to_graveyard(P1, "Dead Land");
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    (sc.build(), soil, own, p1, p2)
}

fn activate_soil(runner: &mut GameRunner, soil: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: soil,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok()
}

fn exile_cost_choices(runner: &GameRunner) -> Vec<ObjectId> {
    match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, count, .. } => {
            assert_eq!(*count, 2, "the cost exiles two cards");
            let mut choices = choices.clone();
            choices.sort();
            choices
        }
        other => panic!("expected the exile cost choice, got {other:?}"),
    }
}

/// CR 118.3 + CR 400.3 + CR 404.1: "Exile two creature cards from a single
/// graveyard" is paid with two creature cards out of one player's graveyard,
/// any player's. Only a graveyard holding two creature cards can pay it, and
/// the two cards can't come from different graveyards.
#[test]
fn night_soil_exiles_two_creature_cards_from_one_graveyard() {
    // Control: no graveyard holds two creature cards, so the cost can't be paid.
    let (mut runner, soil, own, _, p2) = night_soil_table(1, 1);
    assert!(
        !activate_soil(&mut runner, soil),
        "one creature card in each graveyard doesn't pay the cost"
    );
    assert!(tokens_named(runner.state(), "Saproling").is_empty());
    assert_eq!(zone(&runner, own), Zone::Graveyard);
    assert_eq!(zone(&runner, p2[0]), Zone::Graveyard);

    // An opponent's graveyard with two creature cards pays it; the lone
    // creature cards in the other graveyards are never offered.
    let (mut runner, soil, own, mut p1, p2) = night_soil_table(2, 1);
    assert!(
        activate_soil(&mut runner, soil),
        "the opponent's graveyard can pay"
    );
    p1.sort();
    assert_eq!(
        exile_cost_choices(&runner),
        p1,
        "only that graveyard's creature cards"
    );
    act(&mut runner, GameAction::SelectCards { cards: p1.clone() });
    settle(&mut runner);
    assert!(p1.iter().all(|&card| zone(&runner, card) == Zone::Exile));
    assert_eq!(zone(&runner, own), Zone::Graveyard);
    assert_eq!(zone(&runner, p2[0]), Zone::Graveyard);
    assert_eq!(tokens_named(runner.state(), "Saproling").len(), 1);

    // Two graveyards that can each pay: a pair split across them is refused,
    // and a pair out of one of them pays.
    let (mut runner, soil, _, p1, p2) = night_soil_table(2, 2);
    assert!(activate_soil(&mut runner, soil), "either graveyard can pay");
    assert_eq!(exile_cost_choices(&runner).len(), 4);
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![p1[0], p2[0]],
            })
            .is_err(),
        "two cards from different graveyards don't pay the cost"
    );
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    assert!(p1
        .iter()
        .chain(&p2)
        .all(|&card| zone(&runner, card) == Zone::Graveyard));
    act(&mut runner, GameAction::SelectCards { cards: p2.clone() });
    settle(&mut runner);
    assert!(p2.iter().all(|&card| zone(&runner, card) == Zone::Exile));
    assert!(p1
        .iter()
        .all(|&card| zone(&runner, card) == Zone::Graveyard));
    assert_eq!(tokens_named(runner.state(), "Saproling").len(), 1);
}

// ---------------------------------------------------------------------------
// Calix, Destiny's Hand: exiled until a target enchantment leaves
// ---------------------------------------------------------------------------

const CALIX: &str = "+1: Look at the top four cards of your library. You may reveal an enchantment card from among them and put that card into your hand. Put the rest on the bottom of your library in a random order.\n−3: Exile target creature or enchantment you don't control until target enchantment you control leaves the battlefield.\n−7: Return all enchantment cards from your graveyard to the battlefield.";

const DESTROY_ENCHANTMENT: &str = "Destroy target enchantment.";
const DESTROY_PLANESWALKER: &str = "Destroy target planeswalker.";

struct CalixTable {
    runner: GameRunner,
    calix: ObjectId,
    host: ObjectId,
    other_rune: ObjectId,
    rival: ObjectId,
    bystander: ObjectId,
    own_bear: ObjectId,
    rival_rune: ObjectId,
    destroy_enchantments: Vec<ObjectId>,
    destroy_planeswalker: ObjectId,
}

/// A three-player table: Calix and two enchantments of P0's, a creature and an
/// enchantment of P1's, a creature of P2's, and free removal in P0's hand.
fn calix_table() -> CalixTable {
    let mut sc = GameScenario::new_n_player(3, 4112);
    sc.at_phase(Phase::PreCombatMain);
    let calix = sc
        .add_planeswalker_from_oracle(P0, "Calix, Destiny's Hand", "Calix", 4, CALIX)
        .id();
    let host = sc.add_enchantment_from_oracle(P0, "Guiding Rune", "").id();
    let other_rune = sc.add_enchantment_from_oracle(P0, "Other Rune", "").id();
    let own_bear = sc.add_creature(P0, "Own Bear", 2, 2).id();
    let rival = sc.add_creature(P1, "Rival Bear", 3, 3).id();
    let rival_rune = sc.add_enchantment_from_oracle(P1, "Rival Rune", "").id();
    let bystander = sc.add_creature(P2, "Bystander", 1, 1).id();
    let destroy_enchantments = (0..3)
        .map(|_| {
            sc.add_spell_to_hand_from_oracle(P0, "Shatter Rune", true, DESTROY_ENCHANTMENT)
                .with_mana_cost(ManaCost::generic(0))
                .id()
        })
        .collect();
    let destroy_planeswalker = sc
        .add_spell_to_hand_from_oracle(P0, "Topple", true, DESTROY_PLANESWALKER)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    CalixTable {
        runner: sc.build(),
        calix,
        host,
        other_rune,
        rival,
        bystander,
        own_bear,
        rival_rune,
        destroy_enchantments,
        destroy_planeswalker,
    }
}

/// Activates Calix's −3 by hand and returns the legal targets offered for each
/// of its two slots, choosing `victim` and then `host`.
fn activate_calix_minus_three(
    runner: &mut GameRunner,
    calix: ObjectId,
    victim: ObjectId,
    host: ObjectId,
) -> Vec<Vec<TargetRef>> {
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: calix,
            ability_index: 1,
            payment_mode: Default::default(),
        },
    );
    let mut offered = Vec::new();
    for choice in [victim, host] {
        let WaitingFor::TargetSelection {
            target_slots,
            selection,
            ..
        } = &runner.state().waiting_for
        else {
            panic!(
                "expected a target choice, got {:?}",
                runner.state().waiting_for
            );
        };
        offered.push(target_slots[selection.current_slot].legal_targets.clone());
        act(
            runner,
            GameAction::ChooseTarget {
                target: Some(TargetRef::Object(choice)),
            },
        );
    }
    offered
}

fn cast_destroy(runner: &mut GameRunner, spell: ObjectId, victim: ObjectId) {
    runner.cast(spell).target_object(victim).resolve();
    settle(runner);
}

/// CR 610.3 + CR 610.3c + CR 601.2c: Calix's −3 exiles a creature or enchantment
/// its controller doesn't control until an enchantment they control leaves the
/// battlefield; both are targets. Another enchantment leaving, or Calix
/// leaving, returns nothing; the host leaving returns the card to the
/// battlefield under its owner's control.
#[test]
fn calix_exiles_until_the_target_enchantment_leaves() {
    let CalixTable {
        mut runner,
        calix,
        host,
        other_rune,
        rival,
        bystander,
        own_bear,
        rival_rune,
        destroy_enchantments,
        destroy_planeswalker,
    } = calix_table();

    let offered = activate_calix_minus_three(&mut runner, calix, rival, host);
    let object = |id| TargetRef::Object(id);
    // The exiled object is one P0 doesn't control.
    assert!(offered[0].contains(&object(rival)));
    assert!(offered[0].contains(&object(rival_rune)));
    assert!(offered[0].contains(&object(bystander)));
    assert!(!offered[0].contains(&object(own_bear)));
    assert!(!offered[0].contains(&object(host)));
    // The host is an enchantment P0 controls.
    assert!(offered[1].contains(&object(host)));
    assert!(offered[1].contains(&object(other_rune)));
    assert!(!offered[1].contains(&object(rival_rune)));
    assert!(!offered[1].contains(&object(rival)));
    settle(&mut runner);
    assert_eq!(zone(&runner, rival), Zone::Exile);
    assert_eq!(zone(&runner, bystander), Zone::Battlefield);
    assert_eq!(zone(&runner, host), Zone::Battlefield);

    // Control: another enchantment leaving returns nothing.
    cast_destroy(&mut runner, destroy_enchantments[0], other_rune);
    assert_eq!(zone(&runner, other_rune), Zone::Graveyard);
    assert_eq!(zone(&runner, rival), Zone::Exile);

    // Control: Calix itself leaving returns nothing; Calix is not the host.
    cast_destroy(&mut runner, destroy_planeswalker, calix);
    assert_eq!(zone(&runner, calix), Zone::Graveyard);
    assert_eq!(zone(&runner, rival), Zone::Exile);

    // The host leaving returns the card under its owner's control.
    cast_destroy(&mut runner, destroy_enchantments[1], host);
    assert_eq!(zone(&runner, host), Zone::Graveyard);
    assert_eq!(zone(&runner, rival), Zone::Battlefield);
    assert_eq!(runner.state().objects[&rival].controller, P1);
}

/// CR 610.3a: when the target enchantment leaves the battlefield after the
/// ability is activated but before it resolves, the creature isn't exiled.
#[test]
fn calix_exiles_nothing_once_the_host_already_left() {
    let CalixTable {
        mut runner,
        calix,
        host,
        rival,
        destroy_enchantments,
        ..
    } = calix_table();
    activate_calix_minus_three(&mut runner, calix, rival, host);
    assert_eq!(runner.state().stack.len(), 1, "the −3 waits on the stack");
    cast_destroy(&mut runner, destroy_enchantments[0], host);
    assert!(runner.state().stack.is_empty());
    assert_eq!(zone(&runner, host), Zone::Graveyard);
    assert_eq!(zone(&runner, rival), Zone::Battlefield);
}

/// Calix with its owner's library staged top first: `library_top` names, each
/// an enchantment card when its flag is set; another enchantment card and a
/// creature card sit in P0's graveyard and an enchantment card in P1's.
fn calix_with_library(
    library_top: &[(&str, bool)],
) -> (GameRunner, ObjectId, Vec<ObjectId>, [ObjectId; 3]) {
    let mut sc = GameScenario::new_n_player(3, 4113);
    sc.at_phase(Phase::PreCombatMain);
    let calix = sc
        .add_planeswalker_from_oracle(P0, "Calix, Destiny's Hand", "Calix", 7, CALIX)
        .id();
    let mut library = Vec::new();
    for (name, enchantment) in library_top.iter().rev() {
        let mut card = sc.add_spell_to_library_top(P0, name, false);
        if *enchantment {
            card.as_enchantment();
        }
        library.push(card.id());
    }
    library.reverse();
    let mut grave_rune = sc.add_spell_to_graveyard(P0, "Buried Rune", false);
    grave_rune.as_enchantment();
    let grave_rune = grave_rune.id();
    let grave_bear = sc.add_creature_to_graveyard(P0, "Buried Bear", 2, 2).id();
    let mut rival_rune = sc.add_spell_to_graveyard(P1, "Rival Buried Rune", false);
    rival_rune.as_enchantment();
    let rival_rune = rival_rune.id();
    (
        sc.build(),
        calix,
        library,
        [grave_rune, grave_bear, rival_rune],
    )
}

/// Activates one of Calix's loyalty abilities and drives it to resolution,
/// answering a look-at-the-top choice with `keep`. Returns the cards the
/// choice offered (empty when it never asked).
fn activate_calix(
    runner: &mut GameRunner,
    calix: ObjectId,
    index: usize,
    keep: &[ObjectId],
) -> Vec<ObjectId> {
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: calix,
            ability_index: index,
            payment_mode: Default::default(),
        },
    );
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                offered = selectable_cards.clone();
                act(
                    runner,
                    GameAction::SelectCards {
                        cards: keep.to_vec(),
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    offered
}

/// CR 701.20a + CR 401.4: Calix's +1 looks at the top four cards; only the
/// enchantment cards among them are offered, the chosen one goes to the hand,
/// and the other three go to the bottom of the library in a random order, so
/// the fifth card is now on top.
#[test]
fn calix_plus_one_takes_an_enchantment_and_bottoms_the_rest() {
    let (mut runner, calix, library, _) = calix_with_library(&[
        ("Top Rune", true),
        ("Top Bear", false),
        ("Top Land", false),
        ("Fourth Rune", true),
        ("Fifth Card", false),
    ]);
    let rest_order = runner.state().objects[&calix]
        .abilities
        .iter()
        .find_map(|ability| match &*ability.effect {
            Effect::Dig { rest_order, .. } => Some(*rest_order),
            _ => None,
        });
    assert_eq!(
        rest_order,
        Some(DigRestOrder::Random),
        "\"in a random order\" is read"
    );
    let offered = activate_calix(&mut runner, calix, 0, &[library[3]]);
    assert_eq!(
        {
            let mut o = offered.clone();
            o.sort();
            o
        },
        {
            let mut e = vec![library[0], library[3]];
            e.sort();
            e
        },
        "only the two enchantment cards among the top four are offered"
    );
    let state = runner.state();
    assert_eq!(state.objects[&library[3]].zone, Zone::Hand);
    let deck = &state.players[0].library;
    assert_eq!(deck.len(), 4);
    assert_eq!(deck[0], library[4], "the fifth card is now on top");
    let mut bottom: Vec<_> = deck.iter().skip(1).copied().collect();
    bottom.sort();
    let mut rest = vec![library[0], library[1], library[2]];
    rest.sort();
    assert_eq!(
        bottom, rest,
        "the other three looked-at cards are on the bottom"
    );
    assert_eq!(state.objects[&calix].loyalty, Some(8));
}

/// Control: with no enchantment card among the top four, nothing goes to the
/// hand and all four go to the bottom.
#[test]
fn calix_plus_one_without_an_enchantment_bottoms_all_four() {
    let (mut runner, calix, library, _) = calix_with_library(&[
        ("Top Bear", false),
        ("Top Land", false),
        ("Top Bolt", false),
        ("Fourth Bear", false),
        ("Fifth Rune", true),
    ]);
    let hand_before = runner.state().players[0].hand.len();
    let offered = activate_calix(&mut runner, calix, 0, &[]);
    assert!(offered.is_empty(), "no card is offered: {offered:?}");
    let state = runner.state();
    assert_eq!(state.players[0].hand.len(), hand_before);
    assert_eq!(state.players[0].library[0], library[4]);
}

/// CR 400.7 + CR 110.2a: Calix's −7 returns every enchantment card from its
/// controller's graveyard to the battlefield; a creature card there and an
/// enchantment card in another player's graveyard stay.
#[test]
fn calix_minus_seven_returns_only_your_enchantment_cards() {
    let (mut runner, calix, _, [grave_rune, grave_bear, rival_rune]) =
        calix_with_library(&[("Top Card", false)]);
    activate_calix(&mut runner, calix, 2, &[]);
    let state = runner.state();
    assert_eq!(state.objects[&grave_rune].zone, Zone::Battlefield);
    assert_eq!(state.objects[&grave_rune].controller, P0);
    assert_eq!(state.objects[&grave_bear].zone, Zone::Graveyard);
    assert_eq!(state.objects[&rival_rune].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Sinister Waltz
// ---------------------------------------------------------------------------

const SINISTER_WALTZ: &str = "Choose three target creature cards in your graveyard. Return two of them at random to the battlefield and put the other on the bottom of your library.";

/// CR 115.1 + CR 608.2d + CR 110.2a: Sinister Waltz targets three creature
/// cards in its caster's graveyard; two of them, chosen at random, return to
/// the battlefield under the caster's control and the third goes to the
/// bottom of the library. Another player's creature card and a noncreature
/// card are not legal targets.
#[test]
fn sinister_waltz_returns_two_of_three_at_random_and_bottoms_the_other() {
    let mut sc = GameScenario::new_n_player(3, 4120);
    sc.at_phase(Phase::PreCombatMain);
    let corpses: Vec<ObjectId> = (0..3)
        .map(|i| {
            sc.add_creature_to_graveyard(P0, &format!("Waltz Corpse {i}"), 2, 2)
                .id()
        })
        .collect();
    let rival_corpse = sc.add_creature_to_graveyard(P1, "Rival Corpse", 2, 2).id();
    let land = sc.add_land_to_graveyard(P0, "Buried Land").id();
    sc.with_library_top(P0, &["Library Top"]);
    let waltz = sc
        .add_spell_to_hand_from_oracle(P0, "Sinister Waltz", false, SINISTER_WALTZ)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();

    // Control: another player's creature card and a land card are not targets.
    let card_id = runner.state().objects[&waltz].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: waltz,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        },
    );
    let WaitingFor::TargetSelection { target_slots, .. } = &runner.state().waiting_for else {
        panic!("expected targets, got {:?}", runner.state().waiting_for);
    };
    for slot in target_slots {
        for corpse in &corpses {
            assert!(slot.legal_targets.contains(&TargetRef::Object(*corpse)));
        }
        assert!(!slot
            .legal_targets
            .contains(&TargetRef::Object(rival_corpse)));
        assert!(!slot.legal_targets.contains(&TargetRef::Object(land)));
    }
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: corpses.iter().map(|id| TargetRef::Object(*id)).collect(),
        },
    );
    settle(&mut runner);
    let state = runner.state();
    let returned: Vec<_> = corpses
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Battlefield)
        .collect();
    assert_eq!(returned.len(), 2, "two of the three return");
    assert!(returned.iter().all(|id| state.objects[id].controller == P0));
    let other = corpses
        .iter()
        .find(|id| state.objects[id].zone != Zone::Battlefield)
        .expect("the third card");
    assert_eq!(state.objects[other].zone, Zone::Library);
    assert_eq!(
        state.players[0].library.last(),
        Some(other),
        "the third card is on the bottom"
    );
    assert_eq!(state.objects[&rival_corpse].zone, Zone::Graveyard);
}
