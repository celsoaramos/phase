//! Coverage block jog23 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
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

/// Cast `spell` and resolve the stack, answering every target prompt with
/// `targets`.
fn cast_and_settle(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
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
    settle(runner, targets);
}

fn settle(runner: &mut GameRunner, targets: &[TargetRef]) {
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: targets.to_vec(),
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                act(runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("stack never settled");
}

// ---------------------------------------------------------------------------
// Assimilation Assessor {4}{B} Artifact Creature — Borg 5/5, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ASSIMILATION_ASSESSOR: &str = "When this creature enters, exile target opponent's \
graveyard.\nWhenever this creature attacks, assimilate a creature card exiled with it. (Put it \
onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and \
loses all other creature types.)";

/// Three players, each with a creature card and a sorcery in the graveyard.
/// P0 casts Assimilation Assessor targeting P1. Returns the runner, the
/// Assessor, and the graveyard cards of (P0, P1, P2).
fn assessor_enters() -> (GameRunner, ObjectId, [[ObjectId; 2]; 3]) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let assessor = sc
        .add_creature_to_hand_from_oracle(P0, "Assimilation Assessor", 5, 5, ASSIMILATION_ASSESSOR)
        .with_mana_cost(ManaCost::Cost {
            generic: 5,
            shards: vec![],
        })
        .id();
    let mut cards = [[ObjectId(0); 2]; 3];
    for (i, player) in [P0, P1, P2].into_iter().enumerate() {
        cards[i] = [
            sc.add_creature_to_graveyard(player, &format!("Dead Bear {i}"), 2, 2)
                .id(),
            sc.add_spell_to_graveyard(player, &format!("Spent Sorcery {i}"), false)
                .id(),
        ];
    }
    let mut runner = sc.build();
    cast_and_settle(&mut runner, assessor, &[TargetRef::Player(P1)]);
    (runner, assessor, cards)
}

#[test]
fn assimilation_assessor_exiles_only_the_target_opponents_graveyard() {
    // CR 115.1 + CR 400.12: one opponent is targeted and only that player's
    // graveyard is exiled; the other opponent's and the controller's stay.
    let (runner, _, cards) = assessor_enters();
    let zones = cards.map(|pair| pair.map(|id| runner.state().objects[&id].zone));
    assert_eq!(
        zones,
        [
            [Zone::Graveyard, Zone::Graveyard],
            [Zone::Exile, Zone::Exile],
            [Zone::Graveyard, Zone::Graveyard],
        ]
    );
}

/// After the enter trigger, the Assessor attacks P1 (`attack`) or stays home.
/// Returns P1's dead bear's (zone, controller, +1/+1 counters, core types,
/// subtypes) and the zone of P1's exiled sorcery.
fn assessor_attacks(
    attack: bool,
) -> (
    (
        Zone,
        PlayerId,
        u32,
        Vec<engine::types::card_type::CoreType>,
        Vec<String>,
    ),
    Zone,
) {
    use engine::types::counter::CounterType;
    let (mut runner, assessor, cards) = assessor_enters();
    {
        // The Assessor has been under P0's control since its last turn.
        let obj = runner.state_mut().objects.get_mut(&assessor).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    if attack {
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(assessor, engine::game::combat::AttackTarget::Player(P1))])
            .expect("DeclareAttackers should succeed");
        for _ in 0..24 {
            match runner.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
                WaitingFor::Priority { .. } => {
                    act(&mut runner, GameAction::PassPriority);
                }
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
    }
    let state = runner.state();
    let bear = &state.objects[&cards[1][0]];
    (
        (
            bear.zone,
            bear.controller,
            bear.counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0),
            bear.card_types.core_types.clone(),
            bear.card_types.subtypes.clone(),
        ),
        state.objects[&cards[1][1]].zone,
    )
}

#[test]
fn assimilation_assessor_assimilates_the_exiled_creature_card_when_it_attacks() {
    use engine::types::card_type::CoreType;
    // CR 508.1m + CR 122.1: the only creature card exiled with it enters under
    // P0's control with a +1/+1 counter as a Borg artifact creature; the
    // exiled sorcery is not a creature card and stays.
    let ((zone, controller, counters, mut types, subtypes), sorcery) = assessor_attacks(true);
    types.sort_by_key(|t| format!("{t:?}"));
    assert_eq!(
        (zone, controller, counters, types, subtypes, sorcery),
        (
            Zone::Battlefield,
            P0,
            1,
            vec![CoreType::Artifact, CoreType::Creature],
            vec!["Borg".to_string()],
            Zone::Exile
        )
    );
}

#[test]
fn assimilation_assessor_assimilates_nothing_without_attacking() {
    let ((zone, controller, counters, _, _), sorcery) = assessor_attacks(false);
    assert_eq!(
        (zone, controller, counters, sorcery),
        (Zone::Exile, P1, 0, Zone::Exile)
    );
}

// Disciple of Perdition's second mode reads the same phrase and then names
// the targeted opponent ("That player loses 1 life"); verbatim Scryfall text.
const DISCIPLE_OF_PERDITION: &str = "When this creature dies, choose one. If you have exactly 13 \
life, you may choose both instead.\n\u{2022} You draw a card and you lose 1 life.\n\u{2022} \
Exile target opponent's graveyard. That player loses 1 life.";

/// Three players, each opponent with a graveyard card. Disciple dies and its
/// second mode targets P2. Returns the zones of (P1's card, P2's card) and the
/// life totals.
fn disciple_targets_p2() -> ([Zone; 2], [i32; 3]) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let disciple = sc
        .add_creature_from_oracle(P0, "Disciple of Perdition", 1, 1, DISCIPLE_OF_PERDITION)
        .id();
    let p1_card = sc.add_creature_to_graveyard(P1, "P1 Bear", 2, 2).id();
    let p2_card = sc.add_creature_to_graveyard(P2, "P2 Bear", 2, 2).id();
    let mut runner = sc.build();
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), disciple, Zone::Graveyard, &mut events);
    engine::game::triggers::process_triggers(runner.state_mut(), &events);
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::AbilityModeChoice { .. } => {
                act(&mut runner, GameAction::SelectModes { indices: vec![1] });
            }
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P2)),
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
    let s = runner.state();
    (
        [s.objects[&p1_card].zone, s.objects[&p2_card].zone],
        [s.players[0].life, s.players[1].life, s.players[2].life],
    )
}

#[test]
fn disciple_of_perdition_exiles_and_drains_only_the_targeted_opponent() {
    // CR 115.1 + CR 608.2c: P2's graveyard is exiled and "that player" is P2;
    // P1, the other opponent, keeps its graveyard and life.
    assert_eq!(
        disciple_targets_p2(),
        ([Zone::Graveyard, Zone::Exile], [20, 20, 19])
    );
}
