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

// ---------------------------------------------------------------------------
// Rankle, Master of Pranks
// ---------------------------------------------------------------------------

const RANKLE: &str = "Flying, haste\n\
Whenever Rankle deals combat damage to a player, choose any number —\n\
• Each player discards a card.\n\
• Each player loses 1 life and draws a card.\n\
• Each player sacrifices a creature of their choice.";

/// Three players; Rankle (3/3) hits P1 and P0 chooses `modes`. Returns each
/// player's life, hand size and creature count, plus whether a mode prompt
/// that allowed no mode was offered.
fn rankle(modes: &[usize]) -> ([i32; 3], [usize; 3], [usize; 3], bool) {
    let mut sc = GameScenario::new_n_player(3, 33);
    sc.at_phase(Phase::PreCombatMain);
    let rankle = sc
        .add_creature_from_oracle(P0, "Rankle, Master of Pranks", 3, 3, RANKLE)
        .as_legendary()
        .id();
    for player in [P0, P1, P2] {
        sc.add_creature(player, "Urso", 2, 2);
        sc.add_card_to_hand(player, "Carta A");
        sc.add_card_to_hand(player, "Carta B");
        sc.with_library_top(player, &["Topo 1", "Topo 2"]);
    }
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&rankle)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(rankle, AttackTarget::Player(P1))])
        .expect("Rankle attacks P1");
    let mut zero_allowed = false;
    for _ in 0..80 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
                continue;
            }
            WaitingFor::ModeChoice { modal, .. } | WaitingFor::AbilityModeChoice { modal, .. } => {
                zero_allowed = modal.min_choices == 0;
                GameAction::SelectModes {
                    indices: modes.to_vec(),
                }
            }
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("rankle: {other:?}")),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    let creatures = |player: PlayerId| {
        state
            .battlefield
            .iter()
            .filter(|id| {
                let object = &state.objects[*id];
                object.controller == player
                    && object.card_types.core_types.contains(&CoreType::Creature)
            })
            .count()
    };
    (
        [0, 1, 2].map(|i| state.players[i].life),
        [0, 1, 2].map(|i| state.players[i].hand.len()),
        [P0, P1, P2].map(creatures),
        zero_allowed,
    )
}

/// CR 700.2b: "choose any number" allows choosing no mode; the ability then
/// does nothing (Rankle ruling 2019-10-04).
#[test]
fn rankle_may_choose_no_mode() {
    let (life, hands, creatures, zero_allowed) = rankle(&[]);
    assert!(zero_allowed, "the mode prompt allows choosing none");
    assert_eq!(life, [20, 17, 20], "only Rankle's combat damage");
    assert_eq!(hands, [2, 2, 2]);
    assert_eq!(creatures, [2, 1, 1]);
}

/// CR 700.2d + CR 608.2c: each chosen mode applies to every player, in the
/// printed order; an unchosen mode does nothing.
#[test]
fn rankle_applies_each_chosen_mode_to_every_player() {
    let (life, hands, creatures, _) = rankle(&[0, 1]);
    assert_eq!(life, [19, 16, 19], "each player loses 1 life");
    assert_eq!(hands, [2, 2, 2], "each discards one, then draws one");
    assert_eq!(creatures, [2, 1, 1], "the sacrifice mode was not chosen");

    let (_, _, creatures, _) = rankle(&[2]);
    assert_eq!(creatures, [1, 0, 0], "each player sacrifices a creature");
}
