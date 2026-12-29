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

// ---------------------------------------------------------------------------
// Abstruse Archaic
// ---------------------------------------------------------------------------

const ABSTRUSE_ARCHAIC: &str = "Vigilance\n\
{1}, {T}: Copy target activated or triggered ability you control from a colorless source. \
You may choose new targets for the copy. (Mana abilities can't be targeted.)";

/// CR 113.7 + CR 115.1 + CR 707.10: Abstruse Archaic copies only an ability
/// whose source is colorless; an ability of a colored source on the stack is
/// not a legal target.
#[test]
fn abstruse_archaic_copies_only_abilities_from_colorless_sources() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 34);
    sc.at_phase(Phase::PreCombatMain);
    let archaic = sc
        .add_creature_from_oracle(P0, "Abstruse Archaic", 3, 3, ABSTRUSE_ARCHAIC)
        .id();
    let relic = sc
        .add_artifact_from_oracle(P0, "Relíquia", "{T}: You gain 1 life.")
        .id();
    let elf = sc
        .add_creature_from_oracle(P0, "Elfo", 1, 1, "{T}: You gain 2 life.")
        .with_color(vec![ManaColor::Green])
        .id();
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = sc.build();
    for id in [archaic, elf] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    for source_id in [relic, elf] {
        act(
            &mut runner,
            GameAction::ActivateAbility {
                source_id,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            },
        );
    }
    assert_eq!(runner.state().stack.len(), 2);
    let entry_of = |runner: &GameRunner, source: ObjectId| {
        runner
            .state()
            .stack
            .iter()
            .find(|entry| entry.source_id == source)
            .map(|entry| entry.id)
            .expect("the ability is on the stack")
    };
    let relic_entry = entry_of(&runner, relic);
    let elf_entry = entry_of(&runner, elf);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: archaic,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    // CR 115.1: the relic's ability is the only legal target, so the engine
    // declares it without a prompt; a prompt would have to exclude the elf's.
    if let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone() {
        let legal = &target_slots[0].legal_targets;
        assert!(
            legal.contains(&TargetRef::Object(relic_entry)),
            "the colorless artifact's ability is a legal target: {legal:?}"
        );
        assert!(
            !legal.contains(&TargetRef::Object(elf_entry)),
            "the green creature's ability is not"
        );
        act(
            &mut runner,
            GameAction::SelectTargets {
                targets: vec![TargetRef::Object(relic_entry)],
            },
        );
    }
    let copy_targets = runner
        .state()
        .stack
        .iter()
        .find_map(|entry| match &entry.kind {
            StackEntryKind::ActivatedAbility { source_id, ability } if *source_id == archaic => {
                Some(ability.targets.clone())
            }
            _ => None,
        })
        .expect("Abstruse Archaic's ability is on the stack");
    assert_eq!(copy_targets, vec![TargetRef::Object(relic_entry)]);
    resolve_all(&mut runner);
    assert_eq!(
        runner.state().players[0].life,
        20 + 1 + 1 + 2,
        "the relic's ability resolved twice, the elf's once"
    );
}

// ---------------------------------------------------------------------------
// Azure Fleet Admiral
// ---------------------------------------------------------------------------

const AZURE_FLEET_ADMIRAL: &str = "When this creature enters, you become the monarch.\n\
This creature can't be blocked by creatures the monarch controls.";

/// CR 725.1: the enter trigger makes its controller the monarch.
#[test]
fn azure_fleet_admiral_makes_you_the_monarch() {
    let mut sc = GameScenario::new_n_player(3, 35);
    sc.at_phase(Phase::PreCombatMain);
    let admiral = sc
        .add_creature_to_hand_from_oracle(P0, "Azure Fleet Admiral", 3, 1, AZURE_FLEET_ADMIRAL)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.state_mut().monarch = Some(P2);
    runner.cast(admiral).commit();
    resolve_all(&mut runner);
    assert_eq!(runner.state().monarch, Some(P0));
}

/// Three players; the Admiral attacks P1 while `monarch` holds the
/// designation. Returns whether P1's creature may block it.
fn azure_fleet_admiral_block(monarch: PlayerId) -> bool {
    let mut sc = GameScenario::new_n_player(3, 36);
    sc.at_phase(Phase::PreCombatMain);
    let admiral = sc
        .add_creature_from_oracle(P0, "Azure Fleet Admiral", 3, 1, AZURE_FLEET_ADMIRAL)
        .id();
    let wall = sc.add_creature(P1, "Muralha de P1", 0, 4).id();
    let mut runner = sc.build();
    runner.state_mut().monarch = Some(monarch);
    runner
        .state_mut()
        .objects
        .get_mut(&admiral)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(admiral, AttackTarget::Player(P1))])
        .expect("the Admiral attacks P1");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => act(&mut runner, GameAction::PassPriority),
        }
    }
    runner.declare_blockers(&[(wall, admiral)]).is_ok()
}

/// CR 509.1b + CR 725.1: a creature the monarch controls can't block the
/// Admiral; once another player is the monarch, it can.
#[test]
fn azure_fleet_admiral_cant_be_blocked_by_the_monarchs_creatures() {
    assert!(
        !azure_fleet_admiral_block(P1),
        "the defending monarch's creature can't block"
    );
    assert!(
        azure_fleet_admiral_block(P2),
        "with P2 the monarch, P1's creature blocks"
    );
}

// ---------------------------------------------------------------------------
// Loot, Exuberant Explorer
// ---------------------------------------------------------------------------

const LOOT: &str = "You may play an additional land on each of your turns.\n\
{4}{G}{G}, {T}: Look at the top six cards of your library. You may reveal a creature card with \
mana value less than or equal to the number of lands you control from among them and put it onto \
the battlefield. Put the rest on the bottom in a random order.";

/// CR 401.4 + CR 701.20e: Loot puts the chosen creature onto the battlefield
/// and the other five on the bottom of its library in a random order; a
/// creature whose mana value exceeds the lands you control is not offered.
#[test]
fn loot_puts_a_creature_onto_the_battlefield_and_randomizes_the_rest() {
    use engine::types::ability::{DigRestOrder, Effect};
    let mut sc = GameScenario::new_n_player(3, 37);
    sc.at_phase(Phase::PreCombatMain);
    let loot = sc
        .add_creature_from_oracle(P0, "Loot, Exuberant Explorer", 1, 4, LOOT)
        .id();
    sc.add_land(P0, "Forest");
    sc.add_land(P0, "Forest");
    sc.with_library_top(P0, &["Fundo A", "Fundo B"]);
    for name in ["Outra 1", "Outra 2", "Outra 3"] {
        sc.add_card_to_library_top(P0, name);
    }
    let big = sc
        .add_creature_to_library_top(P0, "Grande", 5, 5)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let small = sc
        .add_creature_to_library_top(P0, "Pequena", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    sc.add_card_to_library_top(P0, "Topo");
    let mut pool = vec![
        ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]),
        ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]),
    ];
    pool.extend((0..4).map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![])));
    sc.with_mana_pool(P0, pool);
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&loot)
        .unwrap()
        .summoning_sick = false;

    let dig = runner.state().objects[&loot]
        .abilities
        .iter()
        .find_map(|ability| match &*ability.effect {
            Effect::Dig { rest_order, .. } => Some(*rest_order),
            _ => None,
        });
    assert_eq!(
        dig,
        Some(DigRestOrder::Random),
        "\"in a random order\" is read"
    );

    let library_len = runner.state().players[0].library.len();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: loot,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::DigChoice {
                selectable_cards, ..
            } => {
                offered = Some(selectable_cards.clone());
                act(&mut runner, GameAction::SelectCards { cards: vec![small] });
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
    let offered = offered.expect("the dig choice is offered");
    assert!(offered.contains(&small));
    assert!(!offered.contains(&big), "mana value 3 exceeds two lands");
    let state = runner.state();
    assert_eq!(state.objects[&small].zone, Zone::Battlefield);
    let library = &state.players[0].library;
    assert_eq!(library.len(), library_len - 1);
    assert!(
        library
            .iter()
            .take(2)
            .all(|id| state.objects[id].name.starts_with("Fundo")),
        "the cards below the six stay on top: {:?}",
        library
            .iter()
            .map(|id| &state.objects[id].name)
            .collect::<Vec<_>>()
    );
    assert!(
        library.iter().skip(2).any(|id| *id == big),
        "the rest went to the bottom"
    );
}

// ---------------------------------------------------------------------------
// Quandrix Cultivator
// ---------------------------------------------------------------------------

const QUANDRIX_CULTIVATOR: &str = "When this creature enters, you may search your library for a \
basic Forest or Island card, put it onto the battlefield, then shuffle.";

/// CR 205.4a + CR 701.23a: "a basic Forest or Island card" — "basic" applies to
/// both subtypes, so a nonbasic Island is not a legal find.
#[test]
fn quandrix_cultivator_finds_only_basic_forests_and_islands() {
    use engine::types::Supertype;
    let mut sc = GameScenario::new_n_player(3, 38);
    sc.at_phase(Phase::PreCombatMain);
    let lands: Vec<(ObjectId, bool)> = [
        ("Ilha Básica", "Island", true),
        ("Ilha Não Básica", "Island", false),
        ("Floresta Básica", "Forest", true),
        ("Floresta Não Básica", "Forest", false),
    ]
    .into_iter()
    .map(|(name, subtype, basic)| {
        let id = sc
            .add_land_to_library_top(P0, name)
            .with_subtypes(vec![subtype])
            .id();
        (id, basic)
    })
    .collect();
    let cultivator = sc
        .add_creature_to_hand_from_oracle(P0, "Quandrix Cultivator", 3, 4, QUANDRIX_CULTIVATOR)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    for (id, basic) in &lands {
        if *basic {
            let object = runner.state_mut().objects.get_mut(id).unwrap();
            object.card_types.supertypes.push(Supertype::Basic);
            object.base_card_types = object.card_types.clone();
        }
    }
    runner.cast(cultivator).commit();
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::SearchChoice { cards, .. } => {
                offered = Some(cards.clone());
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: vec![lands[0].0],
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
    let offered = offered.expect("the search is offered");
    for (id, basic) in &lands {
        assert_eq!(offered.contains(id), *basic, "{id:?} basic={basic}");
    }
    assert_eq!(runner.state().objects[&lands[0].0].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Don Andres, the Renegade
// ---------------------------------------------------------------------------

const DON_ANDRES: &str = "Each creature you control but don't own gets +2/+2, has menace and \
deathtouch, and is a Pirate in addition to its other types.\n\
Whenever you cast a noncreature spell you don't own, create two tapped Treasure tokens.";

fn grant_cast_from_exile(runner: &mut GameRunner, card: ObjectId, player: PlayerId) {
    let permission = serde_json::from_value(serde_json::json!({
        "type": "PlayFromExile",
        "duration": "UntilEndOfTurn",
        "granted_to": player.0,
    }))
    .expect("a play-from-exile permission");
    runner
        .state_mut()
        .objects
        .get_mut(&card)
        .unwrap()
        .casting_permissions
        .push(permission);
}

fn treasures(runner: &GameRunner, player: PlayerId) -> Vec<bool> {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|object| object.controller == player && object.name == "Treasure")
        .map(|object| object.tapped)
        .collect()
}

/// CR 108.3 + CR 205.2a: Don Andres triggers on a noncreature spell its
/// controller casts but does not own — not on a creature spell they don't own,
/// and not on a noncreature spell they own.
fn don_andres(owner: PlayerId, creature: bool) -> Vec<bool> {
    let mut sc = GameScenario::new_n_player(3, 39);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Don Andres, the Renegade", 3, 3, DON_ANDRES);
    let spell = if creature {
        sc.add_creature_to_exile(owner, "Criatura Alheia", 2, 2)
            .with_mana_cost(ManaCost::zero())
            .id()
    } else {
        sc.add_spell_to_exile(owner, "Feitiço", false)
            .from_oracle_text("You gain 1 life.")
            .with_mana_cost(ManaCost::zero())
            .id()
    };
    let mut runner = sc.build();
    grant_cast_from_exile(&mut runner, spell, P0);
    runner.cast(spell).commit();
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    treasures(&runner, P0)
}

#[test]
fn don_andres_makes_two_tapped_treasures_for_a_noncreature_spell_you_dont_own() {
    assert_eq!(don_andres(P1, false), vec![true, true]);
    assert_eq!(don_andres(P2, false), vec![true, true]);
}

#[test]
fn don_andres_ignores_creature_spells_and_spells_you_own() {
    assert_eq!(don_andres(P1, true), Vec::<bool>::new());
    assert_eq!(don_andres(P0, false), Vec::<bool>::new());
}

// ---------------------------------------------------------------------------
// Midnight Arsonist
// ---------------------------------------------------------------------------

const MIDNIGHT_ARSONIST: &str = "When this creature enters, destroy up to X target artifacts \
without mana abilities, where X is the number of Vampires you control.";

/// CR 605.1a + CR 601.2c: Midnight Arsonist destroys up to X artifacts without
/// mana abilities (X = Vampires you control); an artifact with a mana ability
/// is not a legal target.
#[test]
fn midnight_arsonist_destroys_only_artifacts_without_mana_abilities() {
    let mut sc = GameScenario::new_n_player(3, 40);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Vampiro", 1, 1)
        .with_subtypes(vec!["Vampire"]);
    let rock = sc
        .add_artifact_from_oracle(P1, "Pedra de Mana", "{T}: Add {C}.")
        .id();
    let relic = sc
        .add_artifact_from_oracle(P1, "Relíquia", "{T}: You gain 1 life.")
        .id();
    let idol = sc
        .add_artifact_from_oracle(P2, "Ídolo", "{1}: Scry 1.")
        .id();
    let arsonist = sc
        .add_creature_to_hand_from_oracle(P0, "Midnight Arsonist", 3, 2, MIDNIGHT_ARSONIST)
        .with_subtypes(vec!["Vampire"])
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(arsonist).commit();
    let mut legal = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TriggerTargetSelection { target_slots, .. }
            | WaitingFor::TargetSelection { target_slots, .. } => {
                legal = Some(target_slots[0].legal_targets.clone());
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(relic), TargetRef::Object(idol)],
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
    let legal = legal.expect("the trigger asks for targets");
    assert!(legal.contains(&TargetRef::Object(relic)));
    assert!(legal.contains(&TargetRef::Object(idol)));
    assert!(
        !legal.contains(&TargetRef::Object(rock)),
        "an artifact with a mana ability is not a legal target"
    );
    let state = runner.state();
    assert_eq!(state.objects[&relic].zone, Zone::Graveyard);
    assert_eq!(state.objects[&idol].zone, Zone::Graveyard);
    assert_eq!(state.objects[&rock].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Void Winnower
// ---------------------------------------------------------------------------

const VOID_WINNOWER: &str = "Your opponents can't cast spells with even mana values. (Zero is \
even.)\nYour opponents can't block with creatures with even mana values.";

/// P0 attacks P1; reports whether P1's creature of the given mana value may
/// block while `winnower` controls Void Winnower.
fn void_winnower_block(winnower: PlayerId, mana_value: u32) -> bool {
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(winnower, "Void Winnower", 11, 9, VOID_WINNOWER);
    let attacker = sc.add_creature(P0, "Atacante", 2, 2).id();
    let blocker = sc
        .add_creature(P1, "Bloqueador", 1, 4)
        .with_mana_cost(ManaCost::generic(mana_value))
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&attacker)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("P0 attacks P1");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => act(&mut runner, GameAction::PassPriority),
        }
    }
    runner.declare_blockers(&[(blocker, attacker)]).is_ok()
}

/// CR 509.1b + CR 202.3: an opponent of Void Winnower's controller can't block
/// with a creature of even mana value (zero included) but can with an odd one.
#[test]
fn void_winnower_stops_opponents_blocking_with_even_mana_values() {
    assert!(!void_winnower_block(P0, 2), "mana value 2 is even");
    assert!(!void_winnower_block(P0, 0), "zero is even");
    assert!(void_winnower_block(P0, 3), "mana value 3 is odd");
    assert!(
        !void_winnower_block(P2, 2),
        "P1 is also P2's opponent under Winnower"
    );
}

/// CR 109.5: "your opponents" — Void Winnower's own controller blocks freely.
#[test]
fn void_winnower_does_not_restrict_its_controller() {
    assert!(void_winnower_block(P1, 2));
}

// ---------------------------------------------------------------------------
// Iridian Maelstrom
// ---------------------------------------------------------------------------

/// CR 105.2 + CR 701.8a: Iridian Maelstrom destroys every creature that isn't
/// all five colors, whoever controls it; a five-color creature survives.
#[test]
fn iridian_maelstrom_spares_only_creatures_that_are_all_colors() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let all = vec![
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let rainbow = sc
        .add_creature(P1, "Cinco Cores", 2, 2)
        .with_color(all.clone())
        .id();
    let four = sc
        .add_creature(P2, "Quatro Cores", 2, 2)
        .with_color(all[..4].to_vec())
        .id();
    let red = sc
        .add_creature(P0, "Vermelha", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let colorless = sc.add_creature(P2, "Incolor", 2, 2).id();
    let maelstrom = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "Iridian Maelstrom",
            false,
            "Destroy each creature that isn't all colors.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(maelstrom).commit();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&rainbow].zone, Zone::Battlefield);
    for id in [four, red, colorless] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Graveyard,
            "{}",
            state.objects[&id].name
        );
    }
}

// ---------------------------------------------------------------------------
// Shared prompt driver for the cards below
// ---------------------------------------------------------------------------

/// Drives prompts until the stack empties: names `color` at a color choice,
/// accepts optional effects, and otherwise takes the first legal action. Every
/// non-priority prompt is recorded as its debug text.
fn drive_naming(runner: &mut GameRunner, color: &str, seen: &mut Vec<String>) {
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::NamedChoice { ref options, .. } => {
                seen.push(format!("{waiting:?}"));
                let choice = options
                    .iter()
                    .find(|o| o.eq_ignore_ascii_case(color))
                    .cloned()
                    .unwrap_or_else(|| options[0].clone());
                act(runner, GameAction::ChooseOption { choice });
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                seen.push(format!("{waiting:?}"));
                act(runner, GameAction::DecideOptionalEffect { accept: true })
            }
            _ => {
                seen.push(format!("{waiting:?}"));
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

fn mana(color: ManaType, count: usize) -> Vec<ManaUnit> {
    (0..count)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

// ---------------------------------------------------------------------------
// Sudden Demise
// ---------------------------------------------------------------------------

const SUDDEN_DEMISE: &str =
    "Choose a color. Sudden Demise deals X damage to each creature of the chosen color.";

/// CR 105.4 + CR 120.3: Sudden Demise deals X damage only to creatures of the
/// chosen color, whoever controls them.
#[test]
fn sudden_demise_damages_only_creatures_of_the_chosen_color() {
    use engine::types::mana::{ManaColor, ManaCostShard};
    let mut sc = GameScenario::new_n_player(3, 44);
    sc.at_phase(Phase::PreCombatMain);
    let red_p1 = sc
        .add_creature(P1, "Vermelha de P1", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let red_p0 = sc
        .add_creature(P0, "Vermelha de P0", 3, 3)
        .with_color(vec![ManaColor::Red])
        .id();
    let blue_p2 = sc
        .add_creature(P2, "Azul de P2", 2, 2)
        .with_color(vec![ManaColor::Blue])
        .id();
    let demise = sc
        .add_spell_to_hand_from_oracle(P0, "Sudden Demise", false, SUDDEN_DEMISE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, mana(ManaType::Red, 3));
    let mut runner = sc.build();
    runner.cast(demise).x(2).commit();
    let mut seen = Vec::new();
    drive_naming(&mut runner, "Red", &mut seen);
    let state = runner.state();
    assert_eq!(state.objects[&red_p1].zone, Zone::Graveyard, "{seen:?}");
    assert_eq!(state.objects[&red_p0].zone, Zone::Battlefield);
    assert_eq!(state.objects[&red_p0].damage_marked, 2);
    assert_eq!(state.objects[&blue_p2].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&blue_p2].damage_marked, 0,
        "blue is not the chosen color"
    );
}

// ---------------------------------------------------------------------------
// Paradise Plume
// ---------------------------------------------------------------------------

const PARADISE_PLUME: &str = "As this artifact enters, choose a color.\n\
Whenever a player casts a spell of the chosen color, you may gain 1 life.\n\
{T}: Add one mana of the chosen color.";

/// CR 105.4 + CR 601.2: Paradise Plume's trigger fires for a spell of the
/// chosen color only.
#[test]
fn paradise_plume_gains_life_only_for_spells_of_the_chosen_color() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 45);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["A", "B", "C"]);
    let plume = sc
        .add_artifact_to_hand_from_oracle(P0, "Paradise Plume", PARADISE_PLUME)
        .with_mana_cost(ManaCost::zero())
        .id();
    let green = sc
        .add_spell_to_hand_from_oracle(P0, "Verde", true, "Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .with_color(vec![ManaColor::Green])
        .id();
    let red = sc
        .add_spell_to_hand_from_oracle(P0, "Vermelho", true, "Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .with_color(vec![ManaColor::Red])
        .id();
    let mut runner = sc.build();
    let mut seen = Vec::new();
    runner.cast(plume).commit();
    drive_naming(&mut runner, "Green", &mut seen);
    assert_eq!(runner.state().objects[&plume].zone, Zone::Battlefield);
    let life = runner.state().players[0].life;
    runner.cast(red).commit();
    drive_naming(&mut runner, "Green", &mut seen);
    assert_eq!(
        runner.state().players[0].life,
        life,
        "a red spell gains nothing"
    );
    runner.cast(green).commit();
    drive_naming(&mut runner, "Green", &mut seen);
    assert_eq!(runner.state().players[0].life, life + 1, "{seen:?}");
}

// ---------------------------------------------------------------------------
// On Wings of Gold
// ---------------------------------------------------------------------------

const ON_WINGS_OF_GOLD: &str = "Creatures you control that are Zombies and/or tokens get +1/+1 \
and have flying.\n\
Whenever one or more cards leave your graveyard, create a 1/1 white Zombie creature token.";

/// CR 205.3m + CR 111.1 + CR 613.4c: On Wings of Gold pumps the creatures you
/// control that are Zombies or tokens — not your other creatures, nor an
/// opponent's Zombie.
#[test]
fn on_wings_of_gold_pumps_only_your_zombies_and_tokens() {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "On Wings of Gold", ON_WINGS_OF_GOLD);
    let zombie = sc
        .add_creature(P0, "Zumbi", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let token = sc.add_creature(P0, "Ficha", 1, 1).id();
    let plain = sc.add_creature(P0, "Comum", 2, 2).id();
    let foreign = sc
        .add_creature(P1, "Zumbi de P1", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    let pt = |id: ObjectId| (state.objects[&id].power, state.objects[&id].toughness);
    let flies = |id: ObjectId| state.objects[&id].has_keyword(&Keyword::Flying);
    assert_eq!(pt(zombie), (Some(3), Some(3)));
    assert!(flies(zombie));
    assert_eq!(pt(token), (Some(2), Some(2)));
    assert!(flies(token));
    assert_eq!(
        pt(plain),
        (Some(2), Some(2)),
        "a non-Zombie nontoken is not pumped"
    );
    assert!(!flies(plain));
    assert_eq!(
        pt(foreign),
        (Some(2), Some(2)),
        "an opponent's Zombie is not pumped"
    );
}

// ---------------------------------------------------------------------------
// Mirko, Obsessive Theorist
// ---------------------------------------------------------------------------

const MIRKO: &str = "Flying, vigilance\n\
Whenever you surveil, put a +1/+1 counter on Mirko.\n\
At the beginning of your end step, you may return target creature card with power less than \
Mirko's from your graveyard to the battlefield with a finality counter on it. (If it would die, \
exile it instead.)";

/// CR 208.1 + CR 115.1: at Mirko's end step trigger only a creature card in
/// your graveyard with power less than Mirko's is a legal target.
#[test]
fn mirko_returns_only_a_creature_card_with_less_power() {
    use engine::types::CounterType;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let mirko = sc
        .add_creature_from_oracle(P0, "Mirko, Obsessive Theorist", 1, 3, MIRKO)
        .with_plus_counters(2)
        .id();
    let small = sc.add_creature_to_graveyard(P0, "Pequena", 2, 2).id();
    let tiny = sc.add_creature_to_graveyard(P0, "Mínima", 0, 1).id();
    let equal = sc.add_creature_to_graveyard(P0, "Igual", 3, 3).id();
    let foreign = sc.add_creature_to_graveyard(P1, "Alheia", 1, 1).id();
    let mut runner = sc.build();
    // CR 613.4c: the two +1/+1 counters make Mirko 3/3 once layer 7c applies.
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().objects[&mirko].power, Some(3));
    runner.advance_to_end_step();
    let mut legal = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() && legal.is_some() => {
                break
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TriggerTargetSelection { target_slots, .. }
            | WaitingFor::TargetSelection { target_slots, .. } => {
                legal = Some(target_slots[0].legal_targets.clone());
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(small)],
                    },
                );
            }
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let legal = legal.expect("the end step trigger asks for a target");
    assert!(legal.contains(&TargetRef::Object(small)));
    assert!(legal.contains(&TargetRef::Object(tiny)));
    assert!(
        !legal.contains(&TargetRef::Object(equal)),
        "power 3 is not less than 3"
    );
    assert!(
        !legal.contains(&TargetRef::Object(foreign)),
        "only your graveyard"
    );
    let state = runner.state();
    assert_eq!(state.objects[&small].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&small]
            .counters
            .get(&CounterType::Finality)
            .copied(),
        Some(1)
    );
}

// ---------------------------------------------------------------------------
// Jolene, the Plunder Queen
// ---------------------------------------------------------------------------

const JOLENE: &str = "Whenever a player attacks one or more of your opponents, that attacking \
player creates a Treasure token.\n\
If you would create one or more Treasure tokens, instead create those tokens plus an additional \
Treasure token.\n\
Sacrifice five Treasures: Put five +1/+1 counters on Jolene.";

/// P0 attacks `defender` while `jolene` controls Jolene; returns how many
/// Treasures P0 controls afterwards.
fn jolene_treasures(jolene: PlayerId, defender: PlayerId) -> usize {
    let mut sc = GameScenario::new_n_player(3, 48);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(jolene, "Jolene, the Plunder Queen", 2, 2, JOLENE);
    let attacker = sc.add_creature(P0, "Atacante", 2, 2).id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(defender))])
        .expect("P0 attacks");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.controller == P0 && obj.card_types.subtypes.iter().any(|s| s == "Treasure")
        })
        .count()
}

/// CR 508.3a + CR 614.1a: attacking an opponent of Jolene's controller makes
/// the attacker create a Treasure; Jolene's controller gets one more.
#[test]
fn jolene_rewards_attacks_on_your_opponents() {
    assert_eq!(jolene_treasures(P0, P1), 2, "P0's own Jolene adds one");
    assert_eq!(jolene_treasures(P1, P2), 1, "P2 is an opponent of P1");
}

/// CR 102.3: attacking Jolene's controller is not attacking one of their
/// opponents.
#[test]
fn jolene_ignores_attacks_on_its_controller() {
    assert_eq!(jolene_treasures(P1, P1), 0);
}

// ---------------------------------------------------------------------------
// Hunting Wilds
// ---------------------------------------------------------------------------

const HUNTING_WILDS: &str = "Kicker {3}{G} (You may pay an additional {3}{G} as you cast this \
spell.)\n\
Search your library for up to two Forest cards, put them onto the battlefield tapped, then \
shuffle.\n\
If this spell was kicked, untap all Forests put onto the battlefield this way. They become 3/3 \
green creatures with haste that are still lands.";

/// Casts Hunting Wilds (kicked or not) with a tapped Forest already on the
/// battlefield; returns (searched Forests, old Forest, state).
fn hunting_wilds(
    kicked: bool,
) -> (
    Vec<ObjectId>,
    ObjectId,
    engine::types::game_state::GameState,
) {
    let mut sc = GameScenario::new_n_player(3, 49);
    sc.at_phase(Phase::PreCombatMain);
    let old = sc
        .add_land(P0, "Floresta Antiga")
        .with_subtypes(vec!["Forest"])
        .id();
    let found: Vec<ObjectId> = (0..2)
        .map(|i| {
            sc.add_land_to_library_top(P0, &format!("Floresta {i}"))
                .with_subtypes(vec!["Forest"])
                .id()
        })
        .collect();
    sc.with_library_top(P0, &["Outra"]);
    let wilds = sc
        .add_spell_to_hand_from_oracle(P0, "Hunting Wilds", false, HUNTING_WILDS)
        .with_mana_cost(ManaCost::zero())
        .id();
    sc.with_mana_pool(P0, mana(ManaType::Green, 4));
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&old).unwrap().tapped = true;
    let card_id = runner.state().objects[&wilds].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: wilds,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalCostChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalCost {
                    index: if kicked { 0 } else { 1 },
                },
            ),
            WaitingFor::SearchChoice { .. } => act(
                &mut runner,
                GameAction::SelectCards {
                    cards: found.clone(),
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    (found, old, runner.state().clone())
}

/// CR 608.2c + CR 400.7: kicked, Hunting Wilds untaps and animates only the
/// Forests it put onto the battlefield; a Forest already there stays tapped.
#[test]
fn hunting_wilds_kicked_animates_only_the_forests_it_found() {
    let (found, old, state) = hunting_wilds(true);
    for id in &found {
        let obj = &state.objects[id];
        assert_eq!(obj.zone, Zone::Battlefield);
        assert!(!obj.tapped, "{} is untapped", obj.name);
        assert!(obj.card_types.core_types.contains(&CoreType::Creature));
        assert_eq!((obj.power, obj.toughness), (Some(3), Some(3)));
    }
    let old = &state.objects[&old];
    assert!(
        old.tapped,
        "the Forest already on the battlefield stays tapped"
    );
    assert!(!old.card_types.core_types.contains(&CoreType::Creature));
}

/// CR 702.33d: unkicked, the found Forests stay tapped lands.
#[test]
fn hunting_wilds_unkicked_leaves_the_forests_tapped() {
    let (found, _, state) = hunting_wilds(false);
    for id in &found {
        let obj = &state.objects[id];
        assert_eq!(obj.zone, Zone::Battlefield);
        assert!(obj.tapped);
        assert!(!obj.card_types.core_types.contains(&CoreType::Creature));
    }
}

// ---------------------------------------------------------------------------
// Ethereal Forager
// ---------------------------------------------------------------------------

const ETHEREAL_FORAGER: &str = "Delve (Each card you exile from your graveyard while casting \
this spell pays for {1}.)\n\
Flying\n\
Whenever this creature attacks, you may return an instant or sorcery card exiled with this \
creature to its owner's hand.";

/// CR 702.66a + CR 607.2a + CR 406.6: Ethereal Forager returns an instant or
/// sorcery card it exiled with delve — never an instant exiled by anything
/// else.
#[test]
fn ethereal_forager_returns_only_cards_it_exiled() {
    use engine::types::mana::ManaCostShard;
    let mut sc = GameScenario::new_n_player(3, 50);
    sc.at_phase(Phase::PreCombatMain);
    let sorcery = sc.add_spell_to_graveyard(P0, "Feitiço Delvido", false).id();
    let land_a = sc.add_land_to_graveyard(P0, "Terra A").id();
    let land_b = sc.add_land_to_graveyard(P0, "Terra B").id();
    let creature = sc
        .add_creature_to_graveyard(P0, "Criatura Delvida", 1, 1)
        .id();
    let decoy = sc.add_spell_to_exile(P0, "Instantânea Alheia", true).id();
    let forager = sc
        .add_creature_to_hand_from_oracle(P0, "Ethereal Forager", 3, 3, ETHEREAL_FORAGER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 4,
        })
        .id();
    sc.with_mana_pool(P0, mana(ManaType::Blue, 2));
    let mut runner = sc.build();
    runner
        .cast(forager)
        .delve_with(&[sorcery, land_a, land_b, creature])
        .commit();
    resolve_all(&mut runner);
    assert_eq!(runner.state().objects[&forager].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&sorcery].zone, Zone::Exile);
    runner
        .state_mut()
        .objects
        .get_mut(&forager)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(forager, AttackTarget::Player(P1))])
        .expect("Forager attacks");
    let mut seen = Vec::new();
    drive_naming(&mut runner, "", &mut seen);
    let state = runner.state();
    assert_eq!(state.objects[&sorcery].zone, Zone::Hand, "{seen:?}");
    assert_eq!(
        state.objects[&decoy].zone,
        Zone::Exile,
        "a card it didn't exile stays"
    );
    let decoy_ref = format!("{decoy:?})");
    assert!(
        seen.iter().all(|prompt| !prompt.contains(&decoy_ref)),
        "the decoy is never offered: {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// Hedonist's Trove
// ---------------------------------------------------------------------------

const HEDONISTS_TROVE: &str = "When this enchantment enters, exile target opponent's graveyard.\n\
You may play lands from among cards exiled with this enchantment.\n\
You may cast spells from among cards exiled with this enchantment. You can't cast more than one \
spell this way each turn.";

/// CR 305.1 + CR 406.6: after Hedonist's Trove exiles the target opponent's
/// graveyard, its controller may play a land from among those cards.
#[test]
fn hedonists_trove_lets_you_play_lands_it_exiled() {
    let mut sc = GameScenario::new_n_player(3, 51);
    sc.at_phase(Phase::PreCombatMain);
    let land = sc.add_land_to_graveyard(P1, "Terra de P1").id();
    let spell = sc
        .add_spell_to_graveyard(P1, "Magia de P1", true)
        .from_oracle_text("Draw a card.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let kept = sc.add_land_to_graveyard(P2, "Terra de P2").id();
    sc.with_library_top(P0, &["A", "B"]);
    let trove = sc
        .add_enchantment_to_hand_from_oracle(P0, "Hedonist's Trove", HEDONISTS_TROVE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(trove).commit();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Player(P1)],
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    assert_eq!(runner.state().objects[&land].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&kept].zone, Zone::Graveyard);
    let legal = engine::ai_support::legal_actions(runner.state());
    assert!(
        legal
            .iter()
            .any(|a| matches!(a, GameAction::PlayLand { object_id, .. } if *object_id == land)),
        "the exiled land may be played: {legal:?}"
    );
    let card_id = runner.state().objects[&land].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: land,
            card_id,
        },
    );
    assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&land].controller, P0);
}

// ---------------------------------------------------------------------------
// Cloud's Limit Break
// ---------------------------------------------------------------------------

const CLOUDS_LIMIT_BREAK: &str = "Tiered (Choose one additional cost.)\n\
• Cross-Slash — {0} — Destroy target tapped creature.\n\
• Blade Beam — {1} — Destroy any number of target tapped creatures with different controllers.\n\
• Omnislash — {3}{W} — Destroy all tapped creatures.";

fn blade_beam(targets: &[usize]) -> Result<Vec<Zone>, String> {
    let mut sc = GameScenario::new_n_player(3, 52);
    sc.at_phase(Phase::PreCombatMain);
    let creatures = [
        sc.add_creature(P1, "P1 A", 2, 2).id(),
        sc.add_creature(P1, "P1 B", 2, 2).id(),
        sc.add_creature(P2, "P2 A", 2, 2).id(),
    ];
    let cloud = sc
        .add_spell_to_hand_from_oracle(P0, "Cloud's Limit Break", true, CLOUDS_LIMIT_BREAK)
        .with_mana_cost(ManaCost::zero())
        .id();
    sc.with_mana_pool(P0, mana(ManaType::White, 2));
    let mut runner = sc.build();
    for id in creatures {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    let chosen: Vec<ObjectId> = targets.iter().map(|&i| creatures[i]).collect();
    runner
        .cast(cloud)
        .modes(&[1])
        .target_objects(&chosen)
        .try_resolve()
        .map_err(|err| format!("{err:?}"))?;
    Ok(creatures
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect())
}

/// CR 115.1 + CR 601.2c: Blade Beam destroys tapped creatures with different
/// controllers.
#[test]
fn clouds_limit_break_blade_beam_destroys_creatures_with_different_controllers() {
    assert_eq!(
        blade_beam(&[0, 2]).expect("P1 and P2 control them"),
        vec![Zone::Graveyard, Zone::Battlefield, Zone::Graveyard]
    );
}

/// CR 601.2c: two creatures of the same controller are not a legal target set.
#[test]
fn clouds_limit_break_blade_beam_refuses_two_creatures_of_one_controller() {
    assert!(blade_beam(&[0, 1]).is_err(), "P1 controls both");
}

// ---------------------------------------------------------------------------
// Empty the Laboratory
// ---------------------------------------------------------------------------

const EMPTY_THE_LABORATORY: &str = "Sacrifice X Zombies, then reveal cards from the top of your \
library until you reveal a number of Zombie creature cards equal to the number of Zombies \
sacrificed this way. Put those cards onto the battlefield and the rest on the bottom of your \
library in a random order.";

/// CR 701.20a + CR 701.21a: with X = 2, Empty the Laboratory sacrifices two
/// Zombies and reveals until two Zombie creature cards; those enter the
/// battlefield, the other revealed cards go to the bottom, and a third Zombie
/// deeper in the library stays put.
#[test]
fn empty_the_laboratory_reveals_as_many_zombies_as_were_sacrificed() {
    use engine::types::mana::ManaCostShard;
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::PreCombatMain);
    let sacrificed: Vec<ObjectId> = (0..2)
        .map(|i| {
            sc.add_creature(P0, &format!("Zumbi {i}"), 2, 2)
                .with_subtypes(vec!["Zombie"])
                .id()
        })
        .collect();
    let deep = sc
        .add_creature_to_library_top(P0, "Zumbi Fundo", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let z2 = sc
        .add_creature_to_library_top(P0, "Zumbi Dois", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let other = sc.add_creature_to_library_top(P0, "Elfo", 1, 1).id();
    let z1 = sc
        .add_creature_to_library_top(P0, "Zumbi Um", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let lab = sc
        .add_spell_to_hand_from_oracle(P0, "Empty the Laboratory", false, EMPTY_THE_LABORATORY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, mana(ManaType::Blue, 4));
    let mut runner = sc.build();
    runner.cast(lab).x(2).commit();
    let mut seen = Vec::new();
    drive_naming(&mut runner, "", &mut seen);
    let state = runner.state();
    for id in &sacrificed {
        assert_eq!(state.objects[id].zone, Zone::Graveyard, "{seen:?}");
    }
    assert_eq!(state.objects[&z1].zone, Zone::Battlefield, "{seen:?}");
    assert_eq!(state.objects[&z2].zone, Zone::Battlefield);
    assert_eq!(state.objects[&other].zone, Zone::Library);
    assert_eq!(state.objects[&deep].zone, Zone::Library);
    let library = &state.players[0].library;
    assert_eq!(
        library.front(),
        Some(&deep),
        "the unrevealed Zombie stays on top"
    );
    assert_eq!(
        library.back(),
        Some(&other),
        "the revealed non-Zombie goes to the bottom"
    );
}

// ---------------------------------------------------------------------------
// Fell Shepherd
// ---------------------------------------------------------------------------

const FELL_SHEPHERD: &str = "Whenever this creature deals combat damage to a player, you may \
return to your hand all creature cards that were put into your graveyard from the battlefield \
this turn.\n\
{B}, Sacrifice another creature: Target creature gets -2/-2 until end of turn.";

/// CR 400.7 + CR 510.3a: Fell Shepherd returns only your creature cards that
/// died this turn — not one that was already in your graveyard, nor an
/// opponent's creature that died this turn.
#[test]
fn fell_shepherd_returns_only_creatures_that_died_this_turn() {
    let mut sc = GameScenario::new_n_player(3, 54);
    sc.at_phase(Phase::PreCombatMain);
    let shepherd = sc
        .add_creature_from_oracle(P0, "Fell Shepherd", 8, 6, FELL_SHEPHERD)
        .id();
    let mine = sc.add_creature(P0, "Minha", 2, 2).id();
    let theirs = sc.add_creature(P2, "Dela", 2, 2).id();
    let old = sc.add_creature_to_graveyard(P0, "Antiga", 1, 1).id();
    let murders: Vec<ObjectId> = (0..2)
        .map(|i| {
            sc.add_spell_to_hand_from_oracle(P0, &format!("Murder {i}"), true, MURDER)
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&shepherd)
        .unwrap()
        .summoning_sick = false;
    runner.cast(murders[0]).target_objects(&[mine]).resolve();
    runner.cast(murders[1]).target_objects(&[theirs]).resolve();
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Graveyard);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(shepherd, AttackTarget::Player(P1))])
        .expect("Fell Shepherd attacks");
    let mut seen = Vec::new();
    let mut accepted = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if accepted && runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => {
                accepted = true;
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                )
            }
            other => {
                seen.push(format!("{other:?}"));
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    assert!(accepted, "the trigger offers its optional return: {seen:?}");
    let state = runner.state();
    assert_eq!(state.players[1].life, 12, "the Shepherd's damage landed");
    assert_eq!(state.objects[&mine].zone, Zone::Hand, "it died this turn");
    assert_eq!(
        state.objects[&old].zone,
        Zone::Graveyard,
        "it was there before"
    );
    assert_eq!(
        state.objects[&theirs].zone,
        Zone::Graveyard,
        "not your graveyard"
    );
}

// ---------------------------------------------------------------------------
// Glint Raker
// ---------------------------------------------------------------------------

const GLINT_RAKER: &str = "Flying\n\
This creature gets +X/+0, where X is the greatest mana value among artifacts you control.\n\
Whenever this creature deals combat damage to a player, you may reveal that many cards from the \
top of your library. Put an artifact card revealed this way into your hand and the rest into your \
graveyard.";

/// CR 701.20a + CR 608.2c: Glint Raker (3 power with a mana value 2
/// artifact) reveals three cards, puts ONE artifact among them into your hand
/// and the rest — the other artifact included — into your graveyard; a card
/// below the revealed ones stays in the library.
#[test]
fn glint_raker_keeps_one_revealed_artifact_and_mills_the_rest() {
    let mut sc = GameScenario::new_n_player(3, 55);
    sc.at_phase(Phase::PreCombatMain);
    let raker = sc
        .add_creature_from_oracle(P0, "Glint Raker", 1, 3, GLINT_RAKER)
        .id();
    sc.add_artifact_from_oracle(P0, "Bugiganga", "")
        .with_mana_cost(ManaCost::generic(2));
    let below = sc.add_card_to_library_top(P0, "Abaixo");
    let art_b = sc.add_card_to_library_top(P0, "Artefato B");
    let plain = sc.add_card_to_library_top(P0, "Comum");
    let art_a = sc.add_card_to_library_top(P0, "Artefato A");
    let mut runner = sc.build();
    for id in [art_a, art_b] {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.card_types.core_types.push(CoreType::Artifact);
        obj.base_card_types = obj.card_types.clone();
    }
    runner
        .state_mut()
        .objects
        .get_mut(&raker)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(raker, AttackTarget::Player(P1))])
        .expect("Glint Raker attacks");
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if offered.is_some() && runner.state().stack.is_empty() => {
                break
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::DigChoice {
                cards,
                selectable_cards,
                ..
            } => {
                offered = Some((cards.clone(), selectable_cards.clone()));
                act(&mut runner, GameAction::SelectCards { cards: vec![art_b] });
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
    let (cards, selectable) = offered.expect("the revealed cards are offered");
    assert_eq!(cards.len(), 3, "3 combat damage reveals three: {cards:?}");
    assert!(selectable.contains(&art_a) && selectable.contains(&art_b));
    assert!(!selectable.contains(&plain), "only an artifact may be kept");
    let state = runner.state();
    assert_eq!(state.players[1].life, 17);
    assert_eq!(state.objects[&art_b].zone, Zone::Hand);
    assert_eq!(
        state.objects[&art_a].zone,
        Zone::Graveyard,
        "only one artifact is kept"
    );
    assert_eq!(state.objects[&plain].zone, Zone::Graveyard);
    assert_eq!(state.objects[&below].zone, Zone::Library);
}

// ---------------------------------------------------------------------------
// Monastery Siege
// ---------------------------------------------------------------------------

const MONASTERY_SIEGE: &str = "As this enchantment enters, choose Khans or Dragons.\n\
• Khans — At the beginning of your draw step, draw an additional card, then discard a card.\n\
• Dragons — Spells your opponents cast that target you or a permanent you control cost {2} more \
to cast.";

/// P0 casts Monastery Siege choosing Dragons; then P1 (with three red mana)
/// casts a {R} spell at `target`. Returns how much mana P1 spent.
fn monastery_siege_spent(target: fn(ObjectId) -> TargetRef) -> usize {
    let mut sc = GameScenario::new_n_player(3, 56);
    sc.at_phase(Phase::PreCombatMain);
    let siege = sc
        .add_enchantment_to_hand_from_oracle(P0, "Monastery Siege", MONASTERY_SIEGE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let bear = sc.add_creature(P0, "Urso de P0", 2, 2).id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Faísca", true, "Faísca deals 1 damage to any target.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![engine::types::mana::ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P1, mana(ManaType::Red, 3));
    let mut runner = sc.build();
    runner.cast(siege).commit();
    let mut seen = Vec::new();
    drive_naming(&mut runner, "Dragons", &mut seen);
    assert_eq!(runner.state().objects[&siege].zone, Zone::Battlefield);
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let card_id = runner.state().objects[&shock].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: shock,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let chosen = target(bear);
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: vec![chosen.clone()],
                },
            ),
            WaitingFor::Priority { .. } => break,
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    assert!(
        runner.state().stack.iter().any(|entry| entry.id == shock),
        "Faísca is on the stack: {seen:?}"
    );
    3 - runner.state().players[1].mana_pool.units().count()
}

/// CR 601.2f + CR 115.1: with Dragons chosen, a spell an opponent casts that
/// targets Monastery Siege's controller or a permanent they control costs {2}
/// more; a spell aimed at another player does not.
#[test]
fn monastery_siege_dragons_taxes_spells_that_target_you_or_your_permanents() {
    assert_eq!(
        monastery_siege_spent(|_| TargetRef::Player(P0)),
        3,
        "targets you"
    );
    assert_eq!(
        monastery_siege_spent(TargetRef::Object),
        3,
        "targets your creature"
    );
    assert_eq!(
        monastery_siege_spent(|_| TargetRef::Player(P2)),
        1,
        "targets another player"
    );
}

// ---------------------------------------------------------------------------
// Gonti, Canny Acquisitor
// ---------------------------------------------------------------------------

const GONTI: &str = "Spells you cast but don't own cost {1} less to cast.\n\
Whenever one or more creatures you control deal combat damage to a player, look at the top card \
of that player's library, then exile it face down. You may play that card for as long as it \
remains exiled, and mana of any type can be spent to cast that spell.";

/// P0 (with Gonti and three red mana) casts a {2}{R} spell owned by `owner`
/// from exile; returns how much mana P0 spent.
fn gonti_spent(owner: PlayerId) -> usize {
    let mut sc = GameScenario::new_n_player(3, 57);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Gonti, Canny Acquisitor", 5, 5, GONTI);
    let spell = sc
        .add_spell_to_exile(owner, "Feitiço", false)
        .from_oracle_text("You gain 1 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![engine::types::mana::ManaCostShard::Red],
            generic: 2,
        })
        .id();
    sc.with_mana_pool(P0, mana(ManaType::Red, 3));
    let mut runner = sc.build();
    grant_cast_from_exile(&mut runner, spell, P0);
    runner.cast(spell).commit();
    resolve_all(&mut runner);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    3 - runner.state().players[0].mana_pool.units().count()
}

/// CR 108.3 + CR 601.2f: Gonti reduces only the spells its controller casts
/// but doesn't own.
#[test]
fn gonti_reduces_only_spells_you_dont_own() {
    assert_eq!(gonti_spent(P1), 2, "a spell P1 owns costs {{1}} less");
    assert_eq!(gonti_spent(P2), 2);
    assert_eq!(gonti_spent(P0), 3, "a spell P0 owns is not reduced");
}

// ---------------------------------------------------------------------------
// Grime Gorger
// ---------------------------------------------------------------------------

const GRIME_GORGER: &str = "Menace\n\
Whenever this creature attacks, exile up to one card of each card type from defending player's \
graveyard. Put a +1/+1 counter on this creature for each card exiled this way.";

/// CR 508.5 + CR 205.2a: Grime Gorger attacking P1 offers only P1's graveyard,
/// exiles at most one card of each card type, and gets a +1/+1 counter for
/// each card exiled.
#[test]
fn grime_gorger_exiles_one_card_of_each_type_from_the_defenders_graveyard() {
    use engine::types::CounterType;
    let mut sc = GameScenario::new_n_player(3, 58);
    sc.at_phase(Phase::PreCombatMain);
    let gorger = sc
        .add_creature_from_oracle(P0, "Grime Gorger", 3, 3, GRIME_GORGER)
        .id();
    let creature_a = sc.add_creature_to_graveyard(P1, "Criatura A", 1, 1).id();
    let creature_b = sc.add_creature_to_graveyard(P1, "Criatura B", 1, 1).id();
    let land = sc.add_land_to_graveyard(P1, "Terreno").id();
    let instant = sc.add_spell_to_graveyard(P1, "Instantânea", true).id();
    let foreign = sc.add_spell_to_graveyard(P2, "Feitiço de P2", false).id();
    let mine = sc.add_creature_to_graveyard(P0, "Minha", 1, 1).id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&gorger)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(gorger, AttackTarget::Player(P1))])
        .expect("Grime Gorger attacks");
    let mut offered = None;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if offered.is_some() && runner.state().stack.is_empty() => {
                break
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                offered = Some(cards.clone());
                let rejected = runner.act(GameAction::SelectCards {
                    cards: vec![creature_a, creature_b],
                });
                assert!(rejected.is_err(), "two creature cards share a card type");
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: vec![creature_a, land, instant],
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
    let offered = offered.expect("the graveyard choice is offered");
    for id in [creature_a, creature_b, land, instant] {
        assert!(offered.contains(&id), "P1's card {id:?} is offered");
    }
    assert!(
        !offered.contains(&foreign),
        "P2 is not the defending player"
    );
    assert!(
        !offered.contains(&mine),
        "your own graveyard is not the defender's"
    );
    let state = runner.state();
    for id in [creature_a, land, instant] {
        assert_eq!(state.objects[&id].zone, Zone::Exile);
    }
    assert_eq!(state.objects[&creature_b].zone, Zone::Graveyard);
    assert_eq!(state.objects[&foreign].zone, Zone::Graveyard);
    assert_eq!(
        state.objects[&gorger]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(3)
    );
}

// ---------------------------------------------------------------------------
// Sproutback Trudge
// ---------------------------------------------------------------------------

const SPROUTBACK_TRUDGE: &str = "This spell costs {X} less to cast, where X is the amount of life \
you gained this turn.\n\
Trample\n\
At the beginning of your end step, if you gained life this turn, you may cast this creature from \
your graveyard.";

/// Sproutback Trudge sits in P0's graveyard; P0 gains `life` this turn, then
/// the turn reaches P0's end step with six green mana floating. Returns the
/// Trudge's zone and the mana left.
fn sproutback(life: i32) -> (Zone, usize) {
    use engine::types::mana::ManaCostShard;
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let trudge = sc
        .add_creature_to_graveyard(P0, "Sproutback Trudge", 9, 9)
        .from_oracle_text(SPROUTBACK_TRUDGE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 7,
        })
        .id();
    let gain = sc
        .add_spell_to_hand_from_oracle(P0, "Bênção", true, "You gain 3 life.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    if life > 0 {
        runner.cast(gain).resolve();
    }
    runner.advance_to_end_step();
    for unit in mana(ManaType::Green, 6) {
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    let mut seen = Vec::new();
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => {
                seen.push(format!("{waiting:?}"));
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                )
            }
            _ => {
                seen.push(format!("{waiting:?}"));
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    (
        state.objects[&trudge].zone,
        state.players[0].mana_pool.units().count(),
    )
}

/// CR 113.6m + CR 601.2f: having gained 3 life this turn, at P0's end step
/// Sproutback Trudge is cast from the graveyard for {4}{G}{G}.
#[test]
fn sproutback_trudge_casts_itself_from_the_graveyard_after_life_gain() {
    assert_eq!(sproutback(3), (Zone::Battlefield, 0));
}

/// CR 603.4: without life gained this turn the trigger does nothing.
#[test]
fn sproutback_trudge_stays_in_the_graveyard_without_life_gain() {
    assert_eq!(sproutback(0).0, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Nascent Metamorph
// ---------------------------------------------------------------------------

const NASCENT_METAMORPH: &str =
    "Whenever this creature attacks or blocks, target opponent reveals \
cards from the top of their library until they reveal a creature card. This creature becomes a \
copy of that card until end of turn. Then that player puts all cards revealed this way on the \
bottom of their library in a random order.";

/// CR 701.20a + CR 707.2 + CR 401.4: P0's Nascent Metamorph attacks P2 and
/// targets P1, whose library is (top first) a sorcery, a 5/5 creature and two
/// more cards. The Metamorph becomes a copy of the creature, and the sorcery
/// and the creature go to the bottom of P1's library; the untouched cards are
/// now on top. P2's library is unchanged.
#[test]
fn nascent_metamorph_copies_the_revealed_creature_and_bottoms_the_pile() {
    let mut sc = GameScenario::new_n_player(3, 60);
    sc.at_phase(Phase::PreCombatMain);
    let metamorph = sc
        .add_creature_from_oracle(P0, "Nascent Metamorph", 1, 1, NASCENT_METAMORPH)
        .id();
    let below: Vec<ObjectId> = (0..2)
        .map(|i| sc.add_card_to_library_top(P1, &format!("Fundo {i}")))
        .collect();
    let giant = sc.add_creature_to_library_top(P1, "Gigante", 5, 5).id();
    let sorcery = sc.add_spell_to_library_top(P1, "Feitiço", false).id();
    let p2_top = sc.add_card_to_library_top(P2, "Topo de P2");
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(metamorph, AttackTarget::Player(P2))])
        .expect("P0 attacks");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => act(
                &mut runner,
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Player(P1)],
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    let copy = &state.objects[&metamorph];
    assert_eq!(copy.name, "Gigante");
    assert_eq!((copy.power, copy.toughness), (Some(5), Some(5)));
    let library: Vec<ObjectId> = state.players[1].library.iter().copied().collect();
    assert_eq!(library.len(), 4);
    let untouched: Vec<ObjectId> = below.iter().rev().copied().collect();
    assert_eq!(
        &library[..2],
        &untouched[..],
        "untouched cards are now on top"
    );
    let mut bottom = library[2..].to_vec();
    bottom.sort();
    let mut pile = vec![giant, sorcery];
    pile.sort();
    assert_eq!(bottom, pile, "the revealed pile is on the bottom");
    assert_eq!(state.players[2].library.front(), Some(&p2_top));
    assert!(state.players[1].hand.iter().all(|id| *id != giant));
}

// ---------------------------------------------------------------------------
// Plargg, Dean of Chaos
// ---------------------------------------------------------------------------

const PLARGG: &str = "{T}, Discard a card: Draw a card.\n\
{4}{R}, {T}: Reveal cards from the top of your library until you reveal a nonlegendary, nonland \
card with mana value 3 or less. You may cast that card without paying its mana cost. Put all \
revealed cards not cast this way on the bottom of your library in a random order.";

/// P0's library is (top first) a legendary 2-drop, a land, a nonlegendary
/// "You gain 4 life." sorcery with mana value 2, and two more cards. P0
/// activates Plargg's second ability and casts (or declines) the sorcery.
/// Returns (P0's life, library top-first, sorcery's zone, ids).
fn plargg(cast: bool) -> (i32, Vec<ObjectId>, Zone, [ObjectId; 5]) {
    let two = ManaCost::Cost {
        shards: vec![],
        generic: 2,
    };
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let plargg = sc
        .add_creature_from_oracle(P0, "Plargg, Dean of Chaos", 2, 2, PLARGG)
        .id();
    let below1 = sc.add_card_to_library_top(P0, "Fundo 1");
    let below0 = sc.add_card_to_library_top(P0, "Fundo 0");
    let sorcery = sc
        .add_spell_to_library_top(P0, "Vigor", false)
        .from_oracle_text("You gain 4 life.")
        .with_mana_cost(two.clone())
        .id();
    let land = sc.add_land_to_library_top(P0, "Terreno").id();
    let legend = sc
        .add_spell_to_library_top(P0, "Lenda", false)
        .from_oracle_text("You gain 9 life.")
        .with_mana_cost(two)
        .as_legendary()
        .id();
    sc.with_mana_pool(P0, red_mana(5));
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&plargg)
        .unwrap()
        .summoning_sick = false;
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: plargg,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: cast },
            ),
            WaitingFor::CastOffer {
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => act(
                &mut runner,
                GameAction::FreeCastWindowChoice {
                    selection: candidates.iter().copied().find(|id| cast && *id == sorcery),
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    (
        state.players[0].life,
        state.players[0].library.iter().copied().collect(),
        state.objects[&sorcery].zone,
        [legend, land, sorcery, below0, below1],
    )
}

/// CR 701.20a + CR 608.2g + CR 401.4: Plargg skips the legendary card and the
/// land, casts the sorcery for free, and puts the two skipped cards on the
/// bottom; the cards below the sorcery are now on top.
#[test]
fn plargg_casts_the_revealed_card_and_bottoms_the_rest() {
    let (life, library, zone, [legend, land, _, below0, below1]) = plargg(true);
    assert_eq!(life, 24, "the sorcery resolved");
    assert_eq!(zone, Zone::Graveyard);
    assert_eq!(&library[..2], &[below0, below1]);
    let mut bottom = library[2..].to_vec();
    bottom.sort();
    let mut skipped = vec![legend, land];
    skipped.sort();
    assert_eq!(bottom, skipped);
}

/// CR 401.4: declining the cast sends the sorcery to the bottom with the rest.
#[test]
fn plargg_declined_cast_bottoms_every_revealed_card() {
    let (life, library, zone, [legend, land, sorcery, below0, below1]) = plargg(false);
    assert_eq!(life, 20);
    assert_eq!(zone, Zone::Library);
    assert_eq!(&library[..2], &[below0, below1]);
    let mut bottom = library[2..].to_vec();
    bottom.sort();
    let mut revealed = vec![legend, land, sorcery];
    revealed.sort();
    assert_eq!(bottom, revealed);
}

// ---------------------------------------------------------------------------
// Neera, Wild Mage
// ---------------------------------------------------------------------------

const NEERA: &str = "Whenever you cast a spell, you may put it on the bottom of its owner's \
library. If you do, reveal cards from the top of your library until you reveal a nonland card. \
You may cast that card without paying its mana cost. Then put all revealed cards not cast this \
way on the bottom of your library in a random order. This ability triggers only once each turn.";

/// P0 controls Neera and casts "Faísca" ("You gain 1 life."); P0's library is
/// (top first) a land, a "You gain 4 life." sorcery with mana value 2, and two
/// more cards. Every optional choice is answered with `accept`. Returns (P0's
/// life, P0's library top-first, ids [spark, land, sorcery, below0, below1]).
fn neera(accept: bool) -> (i32, Vec<ObjectId>, [ObjectId; 5]) {
    let mut sc = GameScenario::new_n_player(3, 67);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Neera, Wild Mage", 2, 7, NEERA);
    let below1 = sc.add_card_to_library_top(P0, "Fundo 1");
    let below0 = sc.add_card_to_library_top(P0, "Fundo 0");
    let sorcery = sc
        .add_spell_to_library_top(P0, "Vigor", false)
        .from_oracle_text("You gain 4 life.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 2,
        })
        .id();
    let land = sc.add_land_to_library_top(P0, "Terreno").id();
    let spark = sc
        .add_spell_to_hand_from_oracle(P0, "Faísca", false, "You gain 1 life.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spark].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spark,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => {
                act(&mut runner, GameAction::DecideOptionalEffect { accept })
            }
            WaitingFor::CastOffer {
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => act(
                &mut runner,
                GameAction::FreeCastWindowChoice {
                    selection: candidates
                        .iter()
                        .copied()
                        .find(|id| accept && *id == sorcery),
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    (
        state.players[0].life,
        state.players[0].library.iter().copied().collect(),
        [spark, land, sorcery, below0, below1],
    )
}

/// CR 701.20a + CR 608.2g + CR 401.4: Neera puts the cast spell on the bottom,
/// reveals the land and the sorcery, casts the sorcery for free, and puts the
/// land on the bottom; the spell put on the bottom never resolves.
#[test]
fn neera_casts_the_revealed_card_instead_of_the_bottomed_spell() {
    let (life, library, [spark, land, _, below0, below1]) = neera(true);
    assert_eq!(life, 24, "only the revealed sorcery resolved");
    assert_eq!(&library[..2], &[below0, below1]);
    let mut bottom = library[2..].to_vec();
    bottom.sort();
    let mut expected = vec![spark, land];
    expected.sort();
    assert_eq!(bottom, expected);
}

/// CR 603.5: declining leaves the spell to resolve and reveals nothing.
#[test]
fn neera_declined_lets_the_spell_resolve() {
    let (life, library, [_, land, sorcery, below0, below1]) = neera(false);
    assert_eq!(life, 21);
    assert_eq!(library, vec![land, sorcery, below0, below1]);
}

// ---------------------------------------------------------------------------
// Dragonhawk, Fate's Tempest
// ---------------------------------------------------------------------------

const DRAGONHAWK: &str = "Flying\n\
Whenever Dragonhawk enters or attacks, exile the top X cards of your library, where X is the \
number of creatures you control with power 4 or greater. You may play those cards until your \
next end step. At the beginning of your next end step, Dragonhawk deals 2 damage to each \
opponent for each of those cards that are still exiled.";

/// Drives prompts and priority until the stack empties.
fn settle(runner: &mut GameRunner) {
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
}

/// P0's Dragonhawk (5/5) and a 4/4 attack trigger exiles the top two cards (a
/// land and a sorcery). If `play_land`, P0 plays the land from exile in the
/// second main phase. Returns P2's life after P0's end step trigger.
fn dragonhawk(play_land: bool) -> i32 {
    let mut sc = GameScenario::new_n_player(3, 62);
    sc.at_phase(Phase::PreCombatMain);
    let hawk = sc
        .add_creature_from_oracle(P0, "Dragonhawk, Fate's Tempest", 5, 5, DRAGONHAWK)
        .id();
    sc.add_creature(P0, "Brutamontes", 4, 4);
    sc.add_creature(P0, "Pequeno", 3, 3);
    sc.add_card_to_library_top(P0, "Resto");
    sc.add_spell_to_library_top(P0, "Feitiço Caro", false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 9,
        });
    let land = sc.add_land_to_library_top(P0, "Ermo").id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(hawk, AttackTarget::Player(P1))])
        .expect("P0 attacks");
    settle(&mut runner);
    assert_eq!(runner.state().objects[&land].zone, Zone::Exile);
    assert_eq!(
        runner.state().players[0].library.len(),
        1,
        "X = 2: only the 5/5 and the 4/4 count"
    );
    // P1 has no creatures, so the blocker declaration and the damage step
    // need no choice; pass until the second main phase.
    for _ in 0..40 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    if play_land {
        let card_id = runner.state().objects[&land].card_id;
        act(
            &mut runner,
            GameAction::PlayLand {
                object_id: land,
                card_id,
            },
        );
        assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    }
    runner.advance_to_end_step();
    settle(&mut runner);
    runner.state().players[2].life
}

/// CR 603.7 + CR 400.7: two cards still exiled at the end step — 4 damage to
/// each opponent.
#[test]
fn dragonhawk_deals_two_damage_for_each_card_still_exiled() {
    assert_eq!(dragonhawk(false), 16);
}

/// CR 400.7: a card played from exile is no longer one of "those cards that
/// are still exiled" — 2 damage.
#[test]
fn dragonhawk_does_not_count_a_card_played_from_exile() {
    assert_eq!(dragonhawk(true), 18);
}

// ---------------------------------------------------------------------------
// Snort
// ---------------------------------------------------------------------------

const SNORT: &str = "Each player may discard their hand and draw five cards. Then Snort deals 5 \
damage to each opponent who discarded their hand this way.\n\
Flashback {5}{R} (You may cast this card from your graveyard for its flashback cost. Then exile \
it.)";

/// CR 701.9a + CR 608.2c: P0 casts Snort; only P1 discards their hand (two
/// cards) and draws five. Snort deals 5 damage to P1 only: P2 kept their hand
/// and P0 is not an opponent.
#[test]
fn snort_damages_only_opponents_who_discarded_their_hand() {
    let mut sc = GameScenario::new_n_player(3, 63);
    sc.at_phase(Phase::PreCombatMain);
    let snort = sc
        .add_spell_to_hand_from_oracle(P0, "Snort", false, SNORT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let p1_hand: Vec<ObjectId> = (0..2)
        .map(|i| sc.add_card_to_hand(P1, &format!("Mão de P1 {i}")))
        .collect();
    let p2_hand = sc.add_card_to_hand(P2, "Mão de P2");
    sc.add_card_to_hand(P0, "Mão de P0");
    for player in [P0, P1, P2] {
        let names: Vec<String> = (0..6).map(|i| format!("Grimório {i}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        sc.with_library_top(player, &names);
    }
    let mut runner = sc.build();
    runner.cast(snort).commit();
    let mut asked = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { player, .. } => {
                asked.push(player);
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect {
                        accept: player == P1,
                    },
                )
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
    asked.sort();
    assert_eq!(asked, vec![P0, P1, P2], "each player is asked");
    let state = runner.state();
    assert!(p1_hand
        .iter()
        .all(|id| state.objects[id].zone == Zone::Graveyard));
    assert_eq!(state.players[1].hand.len(), 5);
    assert_eq!(state.players[2].hand.len(), 1);
    assert_eq!(state.objects[&p2_hand].zone, Zone::Hand);
    assert_eq!(state.players[0].hand.len(), 1);
    assert_eq!(
        (
            state.players[0].life,
            state.players[1].life,
            state.players[2].life
        ),
        (20, 15, 20)
    );
}

// ---------------------------------------------------------------------------
// Armored Skyhunter
// ---------------------------------------------------------------------------

const ARMORED_SKYHUNTER: &str = "Flying\n\
Whenever this creature attacks, look at the top six cards of your library. You may put an Aura or \
Equipment card from among them onto the battlefield. If an Equipment is put onto the battlefield \
this way, you may attach it to a creature you control. Put the rest of those cards on the bottom \
of your library in a random order.";

/// P0's library is (top first) an Equipment, five plain cards and a seventh
/// card. Armored Skyhunter attacks; P0 puts the Equipment onto the
/// battlefield (if `take`). Returns (Equipment zone, what it is attached to,
/// P0's library, the seventh card, P0's creatures).
fn armored_skyhunter(
    take: bool,
) -> (
    Zone,
    Option<ObjectId>,
    Vec<ObjectId>,
    ObjectId,
    Vec<ObjectId>,
) {
    let mut sc = GameScenario::new_n_player(3, 64);
    sc.at_phase(Phase::PreCombatMain);
    let hunter = sc
        .add_creature_from_oracle(P0, "Armored Skyhunter", 3, 3, ARMORED_SKYHUNTER)
        .id();
    let squire = sc.add_creature(P0, "Escudeiro", 1, 1).id();
    let seventh = sc.add_card_to_library_top(P0, "Sétima");
    for i in 0..5 {
        sc.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let equipment = sc.add_card_to_library_top(P0, "Lâmina");
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&equipment).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(hunter, AttackTarget::Player(P1))])
        .expect("P0 attacks");
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::DigChoice { .. } => act(
                &mut runner,
                GameAction::SelectCards {
                    cards: if take { vec![equipment] } else { vec![] },
                },
            ),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    let equip = &state.objects[&equipment];
    (
        equip.zone,
        equip.attached_to.and_then(|t| t.as_object()),
        state.players[0].library.iter().copied().collect(),
        seventh,
        vec![hunter, squire],
    )
}

/// CR 701.3a + CR 401.4: the Equipment enters and is attached to a creature
/// P0 controls; the five other looked-at cards go to the bottom, so the
/// seventh card is now on top.
#[test]
fn armored_skyhunter_attaches_the_equipment_and_bottoms_the_rest() {
    let (zone, host, library, seventh, creatures) = armored_skyhunter(true);
    assert_eq!(zone, Zone::Battlefield);
    assert!(
        host.is_some_and(|h| creatures.contains(&h)),
        "attached to {host:?}"
    );
    assert_eq!(library.len(), 6);
    assert_eq!(library.first(), Some(&seventh));
}

/// CR 401.4: declining the put sends all six looked-at cards to the bottom.
#[test]
fn armored_skyhunter_declined_put_bottoms_all_six() {
    let (zone, _, library, seventh, _) = armored_skyhunter(false);
    assert_eq!(zone, Zone::Library);
    assert_eq!(library.len(), 7);
    assert_eq!(library.first(), Some(&seventh));
}

// ---------------------------------------------------------------------------
// Velomachus Lorehold
// ---------------------------------------------------------------------------

const VELOMACHUS: &str = "Flying, vigilance, haste\n\
Whenever Velomachus Lorehold attacks, look at the top seven cards of your library. You may cast \
an instant or sorcery spell with mana value less than or equal to Velomachus Lorehold's power \
from among them without paying its mana cost. Put the rest on the bottom of your library in a \
random order.";

/// P0's library is (top first) a mana value 3 "You gain 3 life." instant, six
/// more cards and an eighth card. Velomachus (5/5) attacks; P0 casts the
/// instant (if `cast`). Returns (P0's life, library, the eighth card).
fn velomachus(cast: bool) -> (i32, Vec<ObjectId>, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 65);
    sc.at_phase(Phase::PreCombatMain);
    let velomachus = sc
        .add_creature(P0, "Velomachus Lorehold", 5, 5)
        .from_oracle_text_with_keywords(&["flying", "vigilance", "haste"], VELOMACHUS)
        .id();
    let eighth = sc.add_card_to_library_top(P0, "Oitava");
    for i in 0..6 {
        sc.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let instant = sc
        .add_spell_to_library_top(P0, "Alívio", true)
        .with_mana_cost(ManaCost::generic(3))
        .from_oracle_text("You gain 3 life.")
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(velomachus, AttackTarget::Player(P1))])
        .expect("P0 attacks");
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: cast },
            ),
            WaitingFor::EffectZoneChoice { .. } => act(
                &mut runner,
                GameAction::SelectCards {
                    cards: if cast { vec![instant] } else { vec![] },
                },
            ),
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .first()
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    let state = runner.state();
    (
        state.players[0].life,
        state.players[0].library.iter().copied().collect(),
        eighth,
    )
}

/// CR 608.2g + CR 401.4: the instant is cast and resolves; the six other
/// looked-at cards go to the bottom, so the eighth card is now on top.
#[test]
fn velomachus_casts_from_among_the_seven_and_bottoms_the_rest() {
    let (life, library, eighth) = velomachus(true);
    assert_eq!(life, 23);
    assert_eq!(library.len(), 7);
    assert_eq!(library.first(), Some(&eighth));
}

/// CR 401.4: declining the cast sends all seven looked-at cards to the bottom.
#[test]
fn velomachus_declined_cast_bottoms_all_seven() {
    let (life, library, eighth) = velomachus(false);
    assert_eq!(life, 20);
    assert_eq!(library.len(), 8);
    assert_eq!(library.first(), Some(&eighth));
}

// ---------------------------------------------------------------------------
// Cavalier of Thorns
// ---------------------------------------------------------------------------

const CAVALIER_OF_THORNS: &str = "Reach\n\
When this creature enters, reveal the top five cards of your library. Put a land card from among \
them onto the battlefield and the rest into your graveyard.\n\
When this creature dies, you may exile it. If you do, put another target card from your \
graveyard on top of your library.";

/// Casts Cavalier of Thorns with the top five cards of P0's library being
/// four plain cards and, if `with_land`, a land. Returns the runner at the
/// first prompt (or with the stack empty), plus the land and the five cards.
fn cavalier(with_land: bool) -> (GameRunner, Option<ObjectId>, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 66);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_card_to_library_top(P0, "Sexta");
    let mut five: Vec<ObjectId> = (0..4)
        .map(|i| sc.add_card_to_library_top(P0, &format!("Carta {i}")))
        .collect();
    let land = if with_land {
        let id = sc.add_land_to_library_top(P0, "Bosque").id();
        five.push(id);
        Some(id)
    } else {
        five.push(sc.add_card_to_library_top(P0, "Carta 4"));
        None
    };
    let cavalier = sc
        .add_creature_to_hand_from_oracle(P0, "Cavalier of Thorns", 5, 6, CAVALIER_OF_THORNS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(cavalier).commit();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            _ => break,
        }
    }
    (runner, land, five)
}

/// CR 608.2c + CR 609.3: "Put a land card from among them onto the
/// battlefield" is an instruction, not an option — with a land among the five
/// revealed cards, keeping none is refused; the land enters and the other four
/// go to the graveyard.
#[test]
fn cavalier_of_thorns_must_put_the_revealed_land_onto_the_battlefield() {
    let (mut runner, land, five) = cavalier(true);
    let land = land.unwrap();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::DigChoice { .. }),
        "got {:?}",
        runner.state().waiting_for
    );
    assert!(
        runner
            .act(GameAction::SelectCards { cards: vec![] })
            .is_err(),
        "keeping no land is not a legal answer"
    );
    act(&mut runner, GameAction::SelectCards { cards: vec![land] });
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            _ => act(&mut runner, GameAction::PassPriority),
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Battlefield);
    for id in five.iter().filter(|id| **id != land) {
        assert_eq!(state.objects[id].zone, Zone::Graveyard);
    }
}

/// CR 609.3: with no land among them, all five revealed cards go to the
/// graveyard.
#[test]
fn cavalier_of_thorns_without_a_land_mills_all_five() {
    let (mut runner, _, five) = cavalier(false);
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::DigChoice { .. } => {
                act(&mut runner, GameAction::SelectCards { cards: vec![] })
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    for id in &five {
        assert_eq!(state.objects[id].zone, Zone::Graveyard);
    }
}
