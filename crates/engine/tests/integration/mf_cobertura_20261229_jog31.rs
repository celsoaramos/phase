//! Cobertura 29/12, faixa A (jogadores e escolhas), bloco 31: cartas da triagem
//! dos decks pré-construídos. Cada teste joga a carta pelo motor com o texto
//! Oracle verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastOfferKind, CastPaymentMode, StackEntryKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use engine::types::CoreType;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

// ---------------------------------------------------------------------------
// Angel of Serenity
// ---------------------------------------------------------------------------

const ANGEL_OF_SERENITY: &str = "Flying\n\
When this creature enters, you may exile up to three other target creatures from the \
battlefield and/or creature cards from graveyards.\n\
When this creature leaves the battlefield, return the exiled cards to their owners' hands.";

const MURDER: &str = "Destroy target creature.";

/// CR 601.2c + CR 109.2a: Angel of Serenity — "up to three other target
/// creatures from the battlefield and/or creature cards from graveyards" draws
/// each target from either zone; a noncreature card in a graveyard is never a
/// legal target. When the Angel leaves, each exiled card returns to its
/// owner's hand.
#[test]
fn angel_of_serenity_exiles_from_battlefield_and_graveyards_then_returns_them() {
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let p1_creature = sc.add_creature(P1, "Urso de P1", 2, 2).id();
    let p2_card = sc.add_creature_to_graveyard(P2, "Morto de P2", 3, 3).id();
    let p0_card = sc.add_creature_to_graveyard(P0, "Morto de P0", 1, 1).id();
    let p2_spell = sc.add_spell_to_graveyard(P2, "Raio de P2", true).id();
    let angel = sc
        .add_creature_to_hand_from_oracle(P0, "Angel of Serenity", 5, 6, ANGEL_OF_SERENITY)
        .with_mana_cost(ManaCost::zero())
        .id();
    let murder = sc
        .add_spell_to_hand_from_oracle(P0, "Murder", true, MURDER)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(angel).commit();
    let wanted = [p1_creature, p2_card, p0_card];
    let mut offered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::TriggerTargetSelection { target_slots, .. }
            | WaitingFor::TargetSelection { target_slots, .. } => {
                let legal = &target_slots[0].legal_targets;
                for id in wanted {
                    assert!(legal.contains(&TargetRef::Object(id)), "{id:?} is legal");
                }
                assert!(
                    !legal.contains(&TargetRef::Object(p2_spell)),
                    "a noncreature card is not a legal target"
                );
                assert!(
                    !legal.contains(&TargetRef::Object(angel)),
                    "\"other\" excludes the Angel itself"
                );
                offered = true;
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: wanted.iter().map(|id| TargetRef::Object(*id)).collect(),
                    },
                );
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    assert!(offered, "the enter trigger asks for its targets");
    for id in wanted {
        assert_eq!(
            runner.state().objects[&id].zone,
            Zone::Exile,
            "{id:?} exiled"
        );
    }
    assert_eq!(runner.state().objects[&p2_spell].zone, Zone::Graveyard);

    // The Angel leaves: every exiled card returns to its owner's hand.
    runner.cast(murder).target_object(angel).commit();
    resolve_all(&mut runner);
    assert_eq!(runner.state().objects[&angel].zone, Zone::Graveyard);
    let owner_hand = |runner: &GameRunner, id: ObjectId, owner: PlayerId| {
        let object = &runner.state().objects[&id];
        assert_eq!(object.zone, Zone::Hand, "{id:?} back in a hand");
        assert_eq!(object.owner, owner, "{id:?} in its owner's hand");
    };
    owner_hand(&runner, p1_creature, P1);
    owner_hand(&runner, p2_card, P2);
    owner_hand(&runner, p0_card, P0);
}

fn resolve_all(runner: &mut GameRunner) {
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(runner, action);
            }
        }
    }
    panic!("the stack never emptied");
}

// ---------------------------------------------------------------------------
// Izzet Chemister
// ---------------------------------------------------------------------------

const IZZET_CHEMISTER: &str = "Haste\n\
{R}, {T}: Exile target instant or sorcery card from your graveyard.\n\
{1}{R}, {T}, Sacrifice this creature: Cast any number of cards exiled with this creature \
without paying their mana costs.";

const DIVINATION: &str = "Draw two cards.";

fn red_mana(count: usize) -> Vec<ManaUnit> {
    (0..count)
        .map(|_| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
        .collect()
}

/// Drives prompts until the stack empties, answering a free-cast window with
/// `pick` and target prompts with the first legal target.
fn drive(runner: &mut GameRunner, pick: &mut dyn FnMut(&[ObjectId]) -> Option<ObjectId>) {
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::CastOffer {
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => act(
                runner,
                GameAction::FreeCastWindowChoice {
                    selection: pick(&candidates),
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(runner, action);
            }
        }
    }
    panic!("the stack never emptied");
}

/// CR 607.2a + CR 406.6: Izzet Chemister — the sacrifice ability casts the cards
/// the first ability exiled, from the Chemister's own exile ledger, which
/// survives the Chemister being sacrificed as a cost. A card exiled by anything
/// else is not offered.
#[test]
fn izzet_chemister_casts_the_cards_it_exiled_after_being_sacrificed() {
    let mut sc = GameScenario::new_n_player(3, 32);
    sc.at_phase(Phase::PreCombatMain);
    let chemister = sc
        .add_creature_from_oracle(P0, "Izzet Chemister", 2, 2, IZZET_CHEMISTER)
        .id();
    let divination = sc
        .add_spell_to_graveyard(P0, "Divination", false)
        .from_oracle_text(DIVINATION)
        .id();
    let other_exile = sc
        .add_spell_to_exile(P0, "Exilada por outro", true)
        .from_oracle_text(DIVINATION)
        .id();
    sc.with_library_top(P0, &["L1", "L2", "L3"]);
    sc.with_mana_pool(P0, red_mana(3));
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&chemister)
        .unwrap()
        .summoning_sick = false;

    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: chemister,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &mut |_| None);
    assert_eq!(runner.state().objects[&divination].zone, Zone::Exile);

    runner
        .state_mut()
        .objects
        .get_mut(&chemister)
        .unwrap()
        .tapped = false;
    let hand_before = runner.state().players[0].hand.len();
    let mut offered = Vec::new();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: chemister,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &mut |candidates| {
        offered.push(candidates.to_vec());
        candidates.iter().copied().find(|id| *id == divination)
    });
    assert_eq!(runner.state().objects[&chemister].zone, Zone::Graveyard);
    let first = offered.first().expect("the cast window opens");
    assert!(first.contains(&divination), "the card it exiled is offered");
    assert!(
        !first.contains(&other_exile),
        "a card exiled by something else is not offered"
    );
    assert_eq!(
        runner.state().objects[&divination].zone,
        Zone::Graveyard,
        "Divination was cast and resolved"
    );
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 2);
    assert_eq!(runner.state().objects[&other_exile].zone, Zone::Exile);
}
