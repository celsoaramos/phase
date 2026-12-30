//! Cobertura 29/12, faixa A (jogadores e escolhas), bloco 32: cartas da triagem
//! dos decks pré-construídos. Cada teste joga a carta pelo motor com o texto
//! Oracle verbatim, em mesa de três jogadores.

use std::collections::HashMap;
use std::sync::Arc;

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChoiceType, TargetRef, TypeFilter};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use engine::types::{CardFace, CardType, CoreType};

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

/// CR 601.2c: casts `spell`, announcing `targets` at the target prompt.
fn cast_targeting(runner: &mut GameRunner, spell: ObjectId, targets: Vec<TargetRef>) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        act(runner, GameAction::SelectTargets { targets });
    }
}

fn colorless(count: usize) -> Vec<ManaUnit> {
    (0..count)
        .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
        .collect()
}

/// The Oracle card reference this game names cards from (CR 201.4): every name
/// in `faces` is a legal card name, with the types its face prints.
fn install_card_reference(runner: &mut GameRunner, faces: &[(&str, CoreType)]) {
    let state = runner.state_mut();
    state.all_card_names = faces
        .iter()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>()
        .into();
    state.card_face_registry = Arc::new(
        faces
            .iter()
            .map(|(name, core_type)| {
                (
                    name.to_lowercase(),
                    CardFace {
                        name: name.to_string(),
                        card_type: CardType {
                            core_types: vec![*core_type],
                            ..Default::default()
                        },
                        ..Default::default()
                    },
                )
            })
            .collect::<HashMap<_, _>>(),
    );
}

// ---------------------------------------------------------------------------
// Phyrexian Revoker
// ---------------------------------------------------------------------------

const REVOKER: &str = "As this creature enters, choose a nonland card name.\n\
Activated abilities of sources with the chosen name can't be activated.";

const LANTERN: &str = "{T}: You gain 1 life.";

/// Casts Phyrexian Revoker and stops at its as-enters name prompt.
fn revoker_at_name_prompt() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 71);
    sc.at_phase(Phase::PreCombatMain);
    let revoker = sc
        .add_creature_to_hand_from_oracle(P0, "Phyrexian Revoker", 2, 1, REVOKER)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let named = sc
        .add_artifact_from_oracle(P1, "Lanterna Rubra", LANTERN)
        .id();
    let other = sc
        .add_artifact_from_oracle(P0, "Lanterna Verde", LANTERN)
        .id();
    sc.with_mana_pool(P0, colorless(2));
    let mut runner = sc.build();
    install_card_reference(
        &mut runner,
        &[
            ("Phyrexian Revoker", CoreType::Artifact),
            ("Lanterna Rubra", CoreType::Artifact),
            ("Lanterna Verde", CoreType::Artifact),
            ("Brejo Antigo", CoreType::Land),
        ],
    );
    let card_id = runner.state().objects[&revoker].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: revoker,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    runner.advance_until_stack_empty();
    let WaitingFor::NamedChoice {
        player,
        choice_type,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "the as-enters name choice must be offered, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P0);
    assert_eq!(
        choice_type,
        ChoiceType::card_name_with_characteristic(Some(TypeFilter::Non(Box::new(
            TypeFilter::Land
        )))),
        "CR 201.4a: the prompt carries the printed characteristic"
    );
    (runner, revoker, named, other)
}

/// CR 201.4a: "choose a nonland card name" refuses a land's name; the nonland
/// name it accepts stops every player's activations of sources with that name
/// (CR 602.5), while another source keeps its ability.
#[test]
fn phyrexian_revoker_refuses_a_land_name_and_locks_the_named_source() {
    let (mut runner, revoker, named, other) = revoker_at_name_prompt();
    assert!(
        runner
            .act(GameAction::ChooseOption {
                choice: "Brejo Antigo".to_string(),
            })
            .is_err(),
        "CR 201.4a: a land card name is not a nonland card name"
    );
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::NamedChoice { .. }),
        "the refused name leaves the prompt open"
    );
    act(
        &mut runner,
        GameAction::ChooseOption {
            choice: "Lanterna Rubra".to_string(),
        },
    );
    assert!(runner.state().battlefield.contains(&revoker));
    assert_eq!(
        runner.state().objects[&revoker].chosen_card_name(),
        Some("Lanterna Rubra")
    );

    // Control: a source with another name still activates.
    let life = runner.state().players[0].life;
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: other,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].life, life + 1);

    // The named source belongs to an opponent: hand them priority and try it.
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    assert!(
        runner
            .act(GameAction::ActivateAbility {
                source_id: named,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err(),
        "CR 602.5: activated abilities of the named source can't be activated"
    );
    assert_eq!(runner.state().players[1].life, 20);
    assert!(!runner.state().objects[&named].tapped);
}

/// CR 201.4a: the AI's answers to the prompt are only nonland names, and the
/// engine accepts the one it gives.
#[test]
fn phyrexian_revoker_ai_names_only_nonland_cards() {
    let (mut runner, revoker, _, _) = revoker_at_name_prompt();
    let candidates = engine::ai_support::legal_actions(runner.state());
    let names: Vec<String> = candidates
        .iter()
        .filter_map(|action| match action {
            GameAction::ChooseOption { choice } => Some(choice.clone()),
            _ => None,
        })
        .collect();
    assert!(!names.is_empty(), "the AI must have a legal answer");
    assert!(
        names.iter().all(|name| name != "Brejo Antigo"),
        "a land name is never offered: {names:?}"
    );
    let choice = names[0].clone();
    act(&mut runner, GameAction::ChooseOption { choice });
    assert!(runner.state().battlefield.contains(&revoker));
}

// ---------------------------------------------------------------------------
// Bag of Devouring
// ---------------------------------------------------------------------------

const BAG_OF_DEVOURING: &str = "Whenever you sacrifice another nontoken artifact or creature, exile it.\n\
{2}, {T}, Sacrifice another artifact or creature: Draw a card.\n\
{3}, {T}, Sacrifice this artifact: Roll a d10. Return up to X cards from among cards exiled with this artifact to their owners' hands, where X is the result.";

/// Passes priority until the stack is empty, answering the cost and choice
/// prompts with the first legal action. A card selection is handed to `pick`.
fn drive_selecting(
    runner: &mut GameRunner,
    pick: &mut dyn FnMut(&[ObjectId], usize) -> Vec<ObjectId>,
) {
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::EffectZoneChoice { cards, count, .. } => {
                let cards = pick(&cards, count);
                act(runner, GameAction::SelectCards { cards });
            }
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

/// CR 607.2a + CR 406.6: Bag of Devouring — each creature its controller
/// sacrifices is exiled with the Bag, and the last ability returns up to the
/// die's result of THOSE cards (never another exiled card) to their owners'
/// hands, after the Bag itself was sacrificed to pay for it.
#[test]
fn bag_of_devouring_returns_only_the_cards_it_exiled_to_their_owners() {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let bag = sc
        .add_artifact_from_oracle(P0, "Bag of Devouring", BAG_OF_DEVOURING)
        .id();
    let own = sc.add_creature(P0, "Sapo Proprio", 1, 1).id();
    let borrowed = sc.add_creature(P1, "Sapo Emprestado", 1, 1).id();
    let elsewhere = sc
        .add_spell_to_exile(P2, "Exilada por outro", true)
        .from_oracle_text("Draw a card.")
        .id();
    sc.with_library_top(P0, &["L1", "L2", "L3"]);
    sc.with_mana_pool(P0, colorless(7));
    let mut runner = sc.build();
    // The second creature is P1's, controlled by P0: it goes back to P1's hand.
    {
        // CR 110.2a + CR 613.1b: P0 controls it from before any continuous
        // effect, so the layer pass keeps it with P0.
        let object = runner.state_mut().objects.get_mut(&borrowed).unwrap();
        object.controller = P0;
        object.base_controller = Some(P0);
    }

    for _ in 0..2 {
        runner.state_mut().objects.get_mut(&bag).unwrap().tapped = false;
        act(
            &mut runner,
            GameAction::ActivateAbility {
                source_id: bag,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            },
        );
        drive_selecting(&mut runner, &mut |_, _| Vec::new());
    }
    assert_eq!(runner.state().objects[&own].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&borrowed].zone, Zone::Exile);

    runner.state_mut().objects.get_mut(&bag).unwrap().tapped = false;
    let mut events = act_events(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: bag,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = Vec::new();
    let mut max_count = None;
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(act_events(&mut runner, GameAction::PassPriority))
            }
            WaitingFor::EffectZoneChoice { cards, count, .. } => {
                offered = cards.clone();
                max_count = Some(count);
                let chosen = cards.iter().copied().take(count).collect();
                events.extend(act_events(
                    &mut runner,
                    GameAction::SelectCards { cards: chosen },
                ));
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let rolled = events
        .iter()
        .find_map(|event| match event {
            GameEvent::DieRolled {
                sides: 10, result, ..
            } => *result,
            _ => None,
        })
        .expect("the Bag rolls a d10") as usize;
    assert_eq!(runner.state().objects[&bag].zone, Zone::Graveyard);
    let mut offered_sorted = offered.clone();
    offered_sorted.sort();
    let mut expected = vec![own, borrowed];
    expected.sort();
    assert_eq!(
        offered_sorted, expected,
        "only the cards exiled with the Bag are offered"
    );
    assert_eq!(
        max_count,
        Some(rolled.min(2)),
        "up to X, X the die's result"
    );
    let returned: Vec<ObjectId> = [own, borrowed]
        .into_iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Hand)
        .collect();
    assert_eq!(returned.len(), rolled.min(2));
    for id in returned {
        let object = &runner.state().objects[&id];
        assert!(
            runner.state().players[object.owner.0 as usize]
                .hand
                .contains(&id),
            "a returned card goes to its owner's hand"
        );
    }
    assert_eq!(runner.state().objects[&elsewhere].zone, Zone::Exile);
}

fn act_events(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

// ---------------------------------------------------------------------------
// Zimone's Hypothesis
// ---------------------------------------------------------------------------

const ZIMONES_HYPOTHESIS: &str = "You may put a +1/+1 counter on a creature. Then choose odd or even. Return each creature with power of the chosen quality to its owner's hand. (Zero is even.)";

struct Hypothesis {
    runner: GameRunner,
    /// P0's 2/2 (even).
    bear: ObjectId,
    /// P1's 3/3 (odd).
    wolf: ObjectId,
    /// P2's 0/1 (zero is even).
    cat: ObjectId,
    /// P2's 1/1, the creature the counter can go on.
    crow: ObjectId,
}

fn hypothesis_board() -> Hypothesis {
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Zimone's Hypothesis", true, ZIMONES_HYPOTHESIS)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let bear = sc.add_creature(P0, "Urso", 2, 2).id();
    let wolf = sc.add_creature(P1, "Lobo", 3, 3).id();
    let cat = sc.add_creature(P2, "Gato", 0, 1).id();
    let crow = sc.add_creature(P2, "Corvo", 1, 1).id();
    sc.with_mana_pool(P0, colorless(4));
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    Hypothesis {
        runner,
        bear,
        wolf,
        cat,
        crow,
    }
}

/// Resolves the spell: `counter_on` answers "you may put a +1/+1 counter on a
/// creature" (None declines), `quality` answers "choose odd or even".
fn resolve_hypothesis(runner: &mut GameRunner, counter_on: Option<ObjectId>, quality: &str) {
    let mut named = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                assert!(named, "the odd/even choice was offered");
                return;
            }
            WaitingFor::Priority { .. } => act(runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                runner,
                GameAction::DecideOptionalEffect {
                    accept: counter_on.is_some(),
                },
            ),
            WaitingFor::EffectZoneChoice { cards, .. }
            | WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                let pick = counter_on.expect("the counter was accepted");
                assert!(cards.contains(&pick), "any creature can get the counter");
                act(runner, GameAction::SelectCards { cards: vec![pick] });
            }
            WaitingFor::TargetSelection { .. } => {
                let pick = counter_on.expect("the counter was accepted");
                act(
                    runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(pick)],
                    },
                );
            }
            WaitingFor::NamedChoice { options, .. } => {
                assert_eq!(options, vec!["Odd".to_string(), "Even".to_string()]);
                named = true;
                act(
                    runner,
                    GameAction::ChooseOption {
                        choice: quality.to_string(),
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the spell never resolved");
}

fn in_owner_hand(runner: &GameRunner, id: ObjectId) -> bool {
    let object = &runner.state().objects[&id];
    object.zone == Zone::Hand
        && runner.state().players[object.owner.0 as usize]
            .hand
            .contains(&id)
}

/// CR 208.1 + CR 608.2c: the counter lands first, then "even" returns every
/// creature whose power is even — the countered 1/1 (now 2) and the 0-power cat
/// included, across all three players — and leaves the odd one.
#[test]
fn zimones_hypothesis_returns_each_creature_with_power_of_the_chosen_quality() {
    let mut h = hypothesis_board();
    resolve_hypothesis(&mut h.runner, Some(h.crow), "Even");
    assert!(in_owner_hand(&h.runner, h.bear), "2 is even");
    assert!(in_owner_hand(&h.runner, h.cat), "zero is even");
    assert!(
        in_owner_hand(&h.runner, h.crow),
        "the +1/+1 counter made its power 2 before the return"
    );
    assert_eq!(
        h.runner.state().objects[&h.wolf].zone,
        Zone::Battlefield,
        "3 is odd"
    );
}

/// Control: no counter and "odd" — only the creatures with odd power leave.
#[test]
fn zimones_hypothesis_odd_without_a_counter_keeps_the_even_creatures() {
    let mut h = hypothesis_board();
    resolve_hypothesis(&mut h.runner, None, "Odd");
    assert!(in_owner_hand(&h.runner, h.wolf));
    assert!(in_owner_hand(&h.runner, h.crow));
    for id in [h.bear, h.cat] {
        assert_eq!(h.runner.state().objects[&id].zone, Zone::Battlefield);
    }
}

// ---------------------------------------------------------------------------
// Vault 21: House Gambit
// ---------------------------------------------------------------------------

const VAULT_21: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n\
I, II — Discard a card, then draw a card.\n\
III — Reveal up to five nonland cards from your hand. For each of those cards that has the same mana value as another card revealed this way, create a Treasure token.";

/// Plays Vault 21's chapter III: the Saga sits at two lore counters during
/// P0's draw step; the precombat main's lore counter (CR 714.3c) triggers
/// chapter III, and `pick` chooses which of the offered cards to reveal.
/// Returns the offered cards, the hand cards by name and P0's Treasures.
fn play_vault_21_chapter_three(
    pick: &[&str],
) -> (Vec<ObjectId>, HashMap<&'static str, ObjectId>, usize) {
    use engine::types::counter::CounterType;

    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let saga = sc
        .add_enchantment_from_oracle(P0, "Vault 21: House Gambit", VAULT_21)
        .with_subtypes(vec!["Saga"])
        // CR 714.2: the chapter abilities are read with the Saga subtype in place.
        .from_oracle_text(VAULT_21)
        .id();
    sc.with_counter(saga, CounterType::Lore, 2);
    let mut hand = HashMap::new();
    for (name, mana_value) in [
        ("Dois A", 2),
        ("Dois B", 2),
        ("Tres A", 3),
        ("Tres B", 3),
        ("Cinco", 5),
        ("Seis", 6),
    ] {
        let id = sc
            .add_spell_to_hand_from_oracle(P0, name, false, "Draw a card.")
            .with_mana_cost(ManaCost::generic(mana_value))
            .id();
        hand.insert(name, id);
    }
    let forest = sc.add_land_to_hand(P0, "Forest").id();
    hand.insert("Forest", forest);
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P0;
        state.phase = Phase::Draw;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }

    let chosen: Vec<ObjectId> = pick.iter().map(|name| hand[name]).collect();
    let mut offered = Vec::new();
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::RevealChoice { player, cards, .. } => {
                assert_eq!(player, P0);
                offered = cards.clone();
                // CR 608.2d: six cards are more than "up to five".
                assert!(
                    runner
                        .act(GameAction::SelectCards {
                            cards: cards.clone()
                        })
                        .is_err(),
                    "revealing six cards must be refused"
                );
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: chosen.clone(),
                    },
                );
            }
            WaitingFor::Priority { .. }
                if runner.state().stack.is_empty() && !offered.is_empty() =>
            {
                break
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(
        !offered.is_empty(),
        "chapter III never asked for the reveal"
    );
    let state = runner.state();
    assert_eq!(
        state.objects[&saga].zone,
        Zone::Graveyard,
        "sacrificed after III"
    );
    for id in hand.values() {
        assert_eq!(
            state.objects[id].zone,
            Zone::Hand,
            "revealing keeps the cards in hand"
        );
    }
    let treasures = state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.name == "Treasure" && obj.controller == P0
        })
        .count();
    (offered, hand, treasures)
}

/// CR 608.2d + CR 202.3: Vault 21 III — of the five revealed cards, the two of
/// mana value 2 and the two of mana value 3 each share a mana value with
/// another revealed card; the lone 5 does not. Four Treasures. The land is not
/// offered.
#[test]
fn vault_21_makes_a_treasure_per_revealed_card_sharing_a_mana_value() {
    let (offered, hand, treasures) =
        play_vault_21_chapter_three(&["Dois A", "Dois B", "Tres A", "Tres B", "Cinco"]);
    assert_eq!(offered.len(), 6, "the six nonland cards are offered");
    assert!(!offered.contains(&hand["Forest"]), "a land is not offered");
    assert_eq!(treasures, 4);
}

/// Control: revealed cards with pairwise different mana values make nothing,
/// and an unrevealed card of a matching mana value does not count.
#[test]
fn vault_21_makes_nothing_when_no_revealed_mana_values_match() {
    let (_, _, treasures) = play_vault_21_chapter_three(&["Dois A", "Tres A", "Cinco"]);
    assert_eq!(treasures, 0);
}

// ---------------------------------------------------------------------------
// Tectonic Giant
// ---------------------------------------------------------------------------

const TECTONIC_GIANT: &str = "Whenever Tectonic Giant attacks or becomes the target of a spell an opponent controls, choose one —\n\
• Tectonic Giant deals 3 damage to each opponent.\n\
• Exile the top two cards of your library. Choose one of them. Until the end of your next turn, you may play that card.";

/// Casts a two-damage spell from `caster` at Tectonic Giant, choosing the
/// damage mode if the Giant triggers. Returns whether it triggered and each
/// player's life afterwards.
fn target_tectonic_giant_with_a_spell_of(caster: PlayerId) -> (bool, [i32; 3]) {
    let mut sc = GameScenario::new_n_player(3, 71);
    sc.at_phase(Phase::PreCombatMain);
    let giant = sc
        .add_creature_from_oracle(P0, "Tectonic Giant", 3, 4, TECTONIC_GIANT)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(
            caster,
            "Choque",
            true,
            "Choque deals 2 damage to target creature.",
        )
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.priority_player = caster;
        state.waiting_for = WaitingFor::Priority { player: caster };
    }
    cast_targeting(&mut runner, shock, vec![TargetRef::Object(giant)]);
    let mut triggered = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::AbilityModeChoice { player, .. } => {
                assert_eq!(player, P0, "the Giant's controller chooses the mode");
                triggered = true;
                act(&mut runner, GameAction::SelectModes { indices: vec![0] });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&giant].zone, Zone::Battlefield);
    let life = [0, 1, 2].map(|seat| state.players[seat].life);
    (triggered, life)
}

/// CR 115.1 + CR 405.4: an opponent's spell targeting Tectonic Giant triggers
/// it; the damage mode hits each opponent of its controller.
#[test]
fn tectonic_giant_triggers_on_an_opponents_spell() {
    let (triggered, life) = target_tectonic_giant_with_a_spell_of(P1);
    assert!(triggered);
    assert_eq!(life, [20, 17, 17]);
}

/// Control: its controller's own spell targeting it does not trigger it.
#[test]
fn tectonic_giant_ignores_its_controllers_own_spell() {
    let (triggered, life) = target_tectonic_giant_with_a_spell_of(P0);
    assert!(
        !triggered,
        "a spell its controller controls is not an opponent's"
    );
    assert_eq!(life, [20, 20, 20]);
}

// ---------------------------------------------------------------------------
// Gollum, Obsessed Stalker
// ---------------------------------------------------------------------------

const GOLLUM: &str = "Skulk (This creature can't be blocked by creatures with greater power.)\n\
At the beginning of your end step, each opponent dealt combat damage this game by a creature named Gollum, Obsessed Stalker loses life equal to the amount of life you gained this turn.";

/// Passes priority (declaring no attackers or blockers for anyone but the
/// scripted P0 attack) until `done` holds.
fn drive_turns(
    runner: &mut GameRunner,
    p0_attacks: &[(ObjectId, PlayerId)],
    done: impl Fn(&engine::types::game_state::GameState) -> bool,
) {
    use engine::game::combat::AttackTarget;
    for _ in 0..200 {
        if done(runner.state()) {
            return;
        }
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::DeclareAttackers { player, .. } => GameAction::DeclareAttackers {
                attacks: if player == P0 {
                    p0_attacks
                        .iter()
                        .map(|(id, defender)| (*id, AttackTarget::Player(*defender)))
                        .collect()
                } else {
                    Vec::new()
                },
                bands: Vec::new(),
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the game never reached the expected point");
}

fn cast_life_gain(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive_turns(runner, &[], |state| state.stack.is_empty());
}

/// CR 120.9 + CR 500.1: Gollum's end step drains only the opponents a creature
/// named Gollum dealt combat damage to — this turn or on an earlier turn of the
/// game — by the life its controller gained this turn. An opponent damaged by
/// another creature is not affected.
#[test]
fn gollum_drains_the_opponents_it_dealt_combat_damage_this_game() {
    let mut sc = GameScenario::new_n_player(3, 81);
    sc.at_phase(Phase::PreCombatMain);
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest", "Forest", "Forest", "Forest", "Forest"]);
    }
    let gollum = sc
        .add_creature_from_oracle(P0, "Gollum, Obsessed Stalker", 2, 2, GOLLUM)
        .id();
    let wolf = sc.add_creature(P0, "Lobo", 2, 2).id();
    let first_gain = sc
        .add_spell_to_hand_from_oracle(P0, "Vida", true, "You gain 3 life.")
        .id();
    let second_gain = sc
        .add_spell_to_hand_from_oracle(P0, "Mais Vida", true, "You gain 3 life.")
        .id();
    let mut runner = sc.build();
    let turn = runner.state().turn_number;

    // Turn 1: Gollum hits P1, the wolf hits P2; then P0 gains 3 life.
    drive_turns(&mut runner, &[(gollum, P1), (wolf, P2)], |state| {
        state.phase == Phase::PostCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0)
    });
    cast_life_gain(&mut runner, first_gain);
    drive_turns(&mut runner, &[], |state| state.turn_number > turn);
    let life = |runner: &GameRunner| [0, 1, 2].map(|seat| runner.state().players[seat].life);
    assert_eq!(
        life(&runner),
        [23, 15, 18],
        "P1: 2 combat + 3 drained; P2: 2 combat only"
    );

    // P0's next turn: no attack, P0 gains 3 life again — P1 was dealt combat
    // damage by Gollum this game, so it loses 3 more.
    drive_turns(&mut runner, &[], |state| {
        state.active_player == P0
            && state.phase == Phase::PreCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
    });
    let p0_turn = runner.state().turn_number;
    cast_life_gain(&mut runner, second_gain);
    drive_turns(&mut runner, &[], |state| state.turn_number > p0_turn);
    assert_eq!(life(&runner), [26, 12, 18]);
}

// ---------------------------------------------------------------------------
// Yuna's Decision
// ---------------------------------------------------------------------------

const YUNAS_DECISION: &str = "Choose one —\n\
• Continue the Pilgrimage — Sacrifice a creature. If you do, draw a card, then you may put a creature card and/or a land card from your hand onto the battlefield.\n\
• Find Another Way — Return one or two target permanent cards from your graveyard to your hand.";

/// Casts Yuna's Decision choosing its first mode. At the hand choice, every
/// set in `refused` must be rejected before `pick` is submitted. Returns the
/// runner, the offered cards and the ids by name.
fn play_yunas_pilgrimage(
    refused: &[&[&str]],
    pick: &[&str],
) -> (GameRunner, Vec<ObjectId>, HashMap<&'static str, ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 91);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Island"]);
    let mut ids = HashMap::new();
    ids.insert("fodder", sc.add_creature(P0, "Peregrino", 1, 1).id());
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Yuna's Decision", false, YUNAS_DECISION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    ids.insert("bear", sc.add_creature_to_hand(P0, "Urso", 2, 2).id());
    ids.insert("wolf", sc.add_creature_to_hand(P0, "Lobo", 2, 2).id());
    ids.insert("forest", sc.add_land_to_hand(P0, "Forest").id());
    ids.insert("swamp", sc.add_land_to_hand(P0, "Swamp").id());
    ids.insert(
        "shock",
        sc.add_spell_to_hand_from_oracle(
            P0,
            "Choque",
            true,
            "Choque deals 2 damage to any target.",
        )
        .id(),
    );
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let named = |names: &[&str]| names.iter().map(|name| ids[name]).collect::<Vec<_>>();
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::ModeChoice { .. } => {
                act(&mut runner, GameAction::SelectModes { indices: vec![0] })
            }
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::EffectZoneChoice { cards, .. }
            | WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                offered = cards.clone();
                for set in refused {
                    assert!(
                        runner
                            .act(GameAction::SelectCards { cards: named(set) })
                            .is_err(),
                        "{set:?} fills one description twice"
                    );
                }
                act(&mut runner, GameAction::SelectCards { cards: named(pick) });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&ids["fodder"]].zone, Zone::Graveyard);
    (runner, offered, ids)
}

/// CR 608.2c + CR 608.2d: "a creature card and/or a land card" lets both a
/// creature card and a land card enter together; two cards of one kind are
/// refused, and the instant in hand is never offered.
#[test]
fn yunas_decision_puts_a_creature_and_a_land_from_hand() {
    let (runner, offered, ids) = play_yunas_pilgrimage(
        &[&["bear", "wolf"], &["forest", "swamp"]],
        &["bear", "forest"],
    );
    // The card just drawn is a typeless stand-in, neither creature nor land, so
    // it is not offered either.
    let mut expected = vec![ids["bear"], ids["wolf"], ids["forest"], ids["swamp"]];
    let mut offered_sorted = offered.clone();
    expected.sort();
    offered_sorted.sort();
    assert_eq!(offered_sorted, expected, "creature and land cards only");
    let zone = |name: &str| runner.state().objects[&ids[name]].zone;
    assert_eq!(zone("bear"), Zone::Battlefield);
    assert_eq!(zone("forest"), Zone::Battlefield);
    assert_eq!(zone("wolf"), Zone::Hand);
    assert_eq!(zone("swamp"), Zone::Hand);
    assert_eq!(zone("shock"), Zone::Hand);
    assert!(
        runner.state().players[0]
            .hand
            .iter()
            .any(|id| runner.state().objects[id].name == "Island"),
        "the card drawn"
    );
}

/// Control: "and/or" — a land card alone, or nothing, is a legal answer.
#[test]
fn yunas_decision_takes_a_land_alone_or_nothing() {
    let (runner, _, ids) = play_yunas_pilgrimage(&[], &["swamp"]);
    assert_eq!(
        runner.state().objects[&ids["swamp"]].zone,
        Zone::Battlefield
    );
    assert_eq!(runner.state().objects[&ids["bear"]].zone, Zone::Hand);

    let (runner, _, ids) = play_yunas_pilgrimage(&[], &[]);
    for name in ["bear", "wolf", "forest", "swamp"] {
        assert_eq!(
            runner.state().objects[&ids[name]].zone,
            Zone::Hand,
            "{name}"
        );
    }
}

// ---------------------------------------------------------------------------
// Gyrus, Waker of Corpses
// ---------------------------------------------------------------------------

const GYRUS: &str = "Gyrus enters with a number of +1/+1 counters on it equal to the amount of mana spent to cast it.\n\
Whenever Gyrus attacks, you may exile target creature card with lesser power from your graveyard. If you do, create a token that's a copy of that card and that's tapped and attacking. Exile the token at end of combat.";

/// Gyrus (0/0 with three +1/+1 counters) attacks P1; the graveyard holds a
/// 1-power, a 2-power, a 3-power and a 5-power creature card. Returns the runner, the
/// offered targets and the ids by name, stopped after combat.
fn attack_with_gyrus(
    pick: Option<&str>,
) -> (GameRunner, Vec<TargetRef>, HashMap<&'static str, ObjectId>) {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 101);
    sc.at_phase(Phase::PreCombatMain);
    let mut ids = HashMap::new();
    let gyrus = sc
        .add_creature_from_oracle(P0, "Gyrus, Waker of Corpses", 0, 0, GYRUS)
        .id();
    sc.with_counter(gyrus, CounterType::Plus1Plus1, 3);
    ids.insert("gyrus", gyrus);
    ids.insert(
        "small",
        sc.add_creature_to_graveyard(P0, "Pequeno", 2, 2).id(),
    );
    // A second lesser card, so the target choice is a real prompt (CR 115.1)
    // rather than the single legal target the engine picks by itself.
    ids.insert(
        "tiny",
        sc.add_creature_to_graveyard(P0, "Mínimo", 1, 1).id(),
    );
    ids.insert(
        "equal",
        sc.add_creature_to_graveyard(P0, "Igual", 3, 3).id(),
    );
    ids.insert("big", sc.add_creature_to_graveyard(P0, "Grande", 5, 5).id());
    ids.insert(
        "theirs",
        sc.add_creature_to_graveyard(P1, "Alheio", 1, 1).id(),
    );
    let mut runner = sc.build();
    let mut offered = Vec::new();
    for _ in 0..80 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain {
            break;
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => act(
                &mut runner,
                GameAction::DeclareAttackers {
                    attacks: vec![(gyrus, AttackTarget::Player(P1))],
                    bands: Vec::new(),
                },
            ),
            WaitingFor::DeclareBlockers { .. } => act(
                &mut runner,
                GameAction::DeclareBlockers {
                    assignments: Vec::new(),
                },
            ),
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                offered = target_slots[0].legal_targets.clone();
                // CR 603.3d: the target is chosen as the trigger is put on the
                // stack; the "may" is decided only as it resolves.
                let target = ids[pick.unwrap_or("small")];
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(target)],
                    },
                );
            }
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect {
                    accept: pick.is_some(),
                },
            ),
            // CR 508.4: the token enters attacking; its controller picks the
            // player it attacks — the one Gyrus attacks.
            WaitingFor::EntryAttackTargetChoice { .. } => act(
                &mut runner,
                GameAction::ChooseEntryAttackTarget {
                    target: AttackTarget::Player(P1),
                },
            ),
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    (runner, offered, ids)
}

/// CR 208.1 + CR 707.2 + CR 508.4: Gyrus may exile only a creature card from
/// your graveyard with power less than its own; the copy token enters tapped
/// and attacking, deals its combat damage, and is exiled at end of combat.
#[test]
fn gyrus_reanimates_a_lesser_creature_card_as_an_attacking_copy() {
    let (runner, offered, ids) = attack_with_gyrus(Some("small"));
    let mut offered_sorted = offered.clone();
    offered_sorted.sort_by_key(|target| format!("{target:?}"));
    let mut expected = vec![
        TargetRef::Object(ids["small"]),
        TargetRef::Object(ids["tiny"]),
    ];
    expected.sort_by_key(|target| format!("{target:?}"));
    assert_eq!(
        offered_sorted, expected,
        "only the 2- and 1-power cards are lesser than Gyrus's 3 power, and only yours"
    );
    let state = runner.state();
    assert_eq!(state.objects[&ids["small"]].zone, Zone::Exile);
    assert_eq!(
        [0, 1, 2].map(|seat| state.players[seat].life),
        [20, 15, 20],
        "Gyrus 3 + the 2-power copy"
    );
    assert!(
        state
            .battlefield
            .iter()
            .all(|id| state.objects[id].name != "Pequeno"),
        "the token is exiled at end of combat"
    );
}

/// Control: declining the "may" exiles nothing and makes no token.
#[test]
fn gyrus_declined_leaves_the_graveyard_alone() {
    let (runner, _, ids) = attack_with_gyrus(None);
    let state = runner.state();
    assert_eq!(state.objects[&ids["small"]].zone, Zone::Graveyard);
    assert_eq!([0, 1, 2].map(|seat| state.players[seat].life), [20, 17, 20]);
}

// ---------------------------------------------------------------------------
// Blaster Hulk
// ---------------------------------------------------------------------------

const BLASTER_HULK: &str = "This spell costs {1} less to cast for each {E} (energy counter) you've paid or lost this turn.\n\
Haste\n\
Whenever this creature attacks, you get {E}{E}, then you may pay eight {E}. When you do, this creature deals 8 damage divided as you choose among up to eight targets.";

/// The Hulk attacks P1 with `energy` energy; the payment is accepted. Returns
/// the runner, the announced targets and the energy left.
fn blaster_hulk_attacks(energy: u32) -> (GameRunner, Vec<TargetRef>, ObjectId) {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 121);
    sc.at_phase(Phase::PreCombatMain);
    let hulk = sc
        .add_creature_from_oracle(P0, "Blaster Hulk", 6, 6, BLASTER_HULK)
        .id();
    let ogre = sc.add_creature(P1, "Ogro", 3, 3).id();
    let mut runner = sc.build();
    runner.state_mut().players[0].energy = energy;
    let mut announced = Vec::new();
    for _ in 0..80 {
        let state = runner.state();
        if state.phase == Phase::DeclareBlockers || state.phase == Phase::PostCombatMain {
            break;
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => act(
                &mut runner,
                GameAction::DeclareAttackers {
                    attacks: vec![(hulk, AttackTarget::Player(P1))],
                    bands: Vec::new(),
                },
            ),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect { accept: true },
            ),
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                let legal = &target_slots[0].legal_targets;
                for target in [
                    TargetRef::Player(P1),
                    TargetRef::Player(P2),
                    TargetRef::Object(ogre),
                ] {
                    assert!(legal.contains(&target), "{target:?} is a legal target");
                }
                announced = vec![
                    TargetRef::Player(P1),
                    TargetRef::Player(P2),
                    TargetRef::Object(ogre),
                ];
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: announced.clone(),
                    },
                );
            }
            WaitingFor::DistributeAmong { total, targets, .. } => {
                assert_eq!(total, 8);
                assert_eq!(targets.len(), 3);
                act(
                    &mut runner,
                    GameAction::DistributeAmong {
                        distribution: vec![
                            (TargetRef::Player(P1), 3),
                            (TargetRef::Player(P2), 2),
                            (TargetRef::Object(ogre), 3),
                        ],
                    },
                );
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    (runner, announced, ogre)
}

/// CR 601.2d + CR 107.14: with six energy the Hulk's attack gives two more,
/// eight are paid, and its 8 damage is divided among the three targets chosen
/// ("up to eight targets"), each dealt at least 1.
#[test]
fn blaster_hulk_divides_eight_damage_among_up_to_eight_targets() {
    let (runner, announced, ogre) = blaster_hulk_attacks(6);
    assert_eq!(announced.len(), 3);
    let state = runner.state();
    assert_eq!(state.players[0].energy, 0, "6 + 2 - 8");
    assert_eq!([0, 1, 2].map(|seat| state.players[seat].life), [20, 17, 18]);
    assert_eq!(
        state.objects[&ogre].zone,
        Zone::Graveyard,
        "3 damage to the 3/3"
    );
}

/// Control: with four energy the Hulk gets two (six) and cannot pay eight, so
/// no damage is dealt and the energy stays.
#[test]
fn blaster_hulk_without_eight_energy_deals_nothing() {
    let (runner, announced, ogre) = blaster_hulk_attacks(4);
    assert!(announced.is_empty());
    let state = runner.state();
    assert_eq!(state.players[0].energy, 6);
    assert_eq!([0, 1, 2].map(|seat| state.players[seat].life), [20, 20, 20]);
    assert_eq!(state.objects[&ogre].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Oona, Queen of the Fae
// ---------------------------------------------------------------------------

const OONA: &str = "Flying\n\
{X}{U/B}: Choose a color. Target opponent exiles the top X cards of their library. For each card of the chosen color exiled this way, create a 1/1 blue and black Faerie Rogue creature token with flying.";

/// Activates Oona for X = 3 naming `color`, targeting P2, whose top three
/// cards are blue, red, blue (a fourth, blue, lies below). Returns the runner
/// and the opponents Oona could target.
fn activate_oona(color: &str) -> (GameRunner, Vec<TargetRef>) {
    use engine::types::mana::{ManaColor, ManaCostShard};
    let mut sc = GameScenario::new_n_player(3, 131);
    sc.at_phase(Phase::PreCombatMain);
    let oona = sc
        .add_creature_from_oracle(P0, "Oona, Queen of the Fae", 5, 5, OONA)
        .id();
    // CR 202.2: each card's color comes from the colored symbol in its cost.
    for (name, color, shard) in [
        ("Fundo Azul", ManaColor::Blue, ManaCostShard::Blue),
        ("Azul Um", ManaColor::Blue, ManaCostShard::Blue),
        ("Vermelho", ManaColor::Red, ManaCostShard::Red),
        ("Azul Dois", ManaColor::Blue, ManaCostShard::Blue),
    ] {
        sc.add_spell_to_library_top(P2, name, true)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![shard],
                generic: 1,
            })
            .with_color(vec![color]);
    }
    for seat in [P0, P1] {
        sc.with_library_top(seat, &["Island", "Island", "Island"]);
    }
    let mut pool = colorless(3);
    pool.push(ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]));
    sc.with_mana_pool(P0, pool);
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: oona,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut legal = Vec::new();
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::ChooseXValue { .. } => act(&mut runner, GameAction::ChooseX { value: 3 }),
            WaitingFor::TargetSelection { target_slots, .. } => {
                legal = target_slots[0].legal_targets.clone();
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(P2)],
                    },
                );
            }
            WaitingFor::NamedChoice { .. } => act(
                &mut runner,
                GameAction::ChooseOption {
                    choice: color.to_string(),
                },
            ),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    (runner, legal)
}

fn faerie_rogues(runner: &GameRunner) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let object = &state.objects[id];
            object.name == "Faerie Rogue" && object.controller == P0
        })
        .count()
}

/// CR 115.1 + CR 105.1: only an opponent is a legal target; that opponent exiles
/// exactly the top X cards, and one Faerie Rogue is made per exiled card of the
/// chosen color.
#[test]
fn oona_makes_a_faerie_per_exiled_card_of_the_chosen_color() {
    let (runner, legal) = activate_oona("Blue");
    let mut legal_sorted = legal.clone();
    legal_sorted.sort_by_key(|target| format!("{target:?}"));
    assert_eq!(
        legal_sorted,
        vec![TargetRef::Player(P1), TargetRef::Player(P2)]
    );
    let state = runner.state();
    let exiled: Vec<&str> = state
        .exile
        .iter()
        .map(|id| state.objects[id].name.as_str())
        .collect();
    assert_eq!(exiled.len(), 3, "the top three: {exiled:?}");
    assert!(!exiled.contains(&"Fundo Azul"));
    assert_eq!(faerie_rogues(&runner), 2);
    assert_eq!(state.players[1].library.len(), 3, "P1 is untouched");
}

/// Control: naming red counts only the one red card.
#[test]
fn oona_naming_red_makes_one_faerie() {
    let (runner, _) = activate_oona("Red");
    assert_eq!(faerie_rogues(&runner), 1);
}

// ---------------------------------------------------------------------------
// Thieving Amalgam
// ---------------------------------------------------------------------------

const THIEVING_AMALGAM: &str = "At the beginning of each opponent's upkeep, you manifest the top card of that player's library. (Put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)\n\
Whenever a creature you control but don't own dies, its owner loses 2 life and you gain 2 life.";

/// CR 701.40a + CR 110.2a: on P1's upkeep the Amalgam's controller manifests
/// the top card of P1's library under their own control; when that creature
/// (controlled by P0, owned by P1) dies, P1 loses 2 life and P0 gains 2. P0's
/// own creature dying changes nothing, and P2's library is untouched.
#[test]
fn thieving_amalgam_steals_from_the_upkeep_players_library() {
    let mut sc = GameScenario::new_n_player(3, 141);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Thieving Amalgam", 6, 6, THIEVING_AMALGAM);
    let own = sc.add_creature(P0, "Proprio", 1, 1).id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest", "Forest", "Forest", "Forest"]);
    }
    let stolen_card = sc.add_creature_to_library_top(P1, "Roubado", 3, 3).id();
    let p2_top = sc.add_creature_to_library_top(P2, "Topo de P2", 3, 3).id();
    let ruin_own = sc
        .add_spell_to_hand_from_oracle(P0, "Ruina", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let ruin_stolen = sc
        .add_spell_to_hand_from_oracle(P0, "Ruina Dois", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let p0_library = runner.state().players[0].library.len();

    drive_turns(&mut runner, &[], |state| {
        state.active_player == P1 && state.phase == Phase::Draw
    });
    let state = runner.state();
    let manifested = state.objects[&stolen_card].clone();
    assert_eq!(
        manifested.zone,
        Zone::Battlefield,
        "manifested from P1's library"
    );
    assert!(manifested.face_down);
    assert_eq!(manifested.controller, P0);
    assert_eq!(manifested.owner, P1);
    assert_eq!(
        state.players[0].library.len(),
        p0_library,
        "not P0's library"
    );
    assert_eq!(state.objects[&p2_top].zone, Zone::Library);

    // Destroying P0's own creature: no drain.
    let destroy = |runner: &mut GameRunner, spell: ObjectId, victim: ObjectId| {
        let caster = runner.state().priority_player;
        assert_eq!(caster, P0, "P0 holds priority to cast the instant");
        cast_targeting(runner, spell, vec![TargetRef::Object(victim)]);
        drive_turns(runner, &[], |state| state.stack.is_empty());
    };
    drive_turns(&mut runner, &[], |state| {
        state.active_player == P1
            && state.phase == Phase::PreCombatMain
            && matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0)
    });
    destroy(&mut runner, ruin_own, own);
    let life = |runner: &GameRunner| [0, 1, 2].map(|seat| runner.state().players[seat].life);
    assert_eq!(life(&runner), [20, 20, 20], "P0 owns that creature");

    drive_turns(
        &mut runner,
        &[],
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    destroy(&mut runner, ruin_stolen, stolen_card);
    assert_eq!(runner.state().objects[&stolen_card].zone, Zone::Graveyard);
    assert_eq!(life(&runner), [22, 18, 20]);
}

/// Casts `spell` from whatever zone it is in; when the cast asks for targets,
/// answers with `targets`.
fn cast_from_anywhere(runner: &mut GameRunner, spell: ObjectId, targets: Vec<TargetRef>) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) && !targets.is_empty()
    {
        act(runner, GameAction::SelectTargets { targets });
    }
}

// ---------------------------------------------------------------------------
// Moldgraf Monstrosity
// ---------------------------------------------------------------------------

const MOLDGRAF_MONSTROSITY: &str = "Trample\n\
When this creature dies, exile it, then return two creature cards at random from your graveyard to the battlefield.";

/// CR 603.10a + CR 701.13a: when it dies the Monstrosity is exiled, then exactly
/// two of the three creature cards in its owner's graveyard return (chosen at
/// random); a noncreature card and another player's creature card never do.
#[test]
fn moldgraf_monstrosity_returns_two_random_creature_cards() {
    let mut sc = GameScenario::new_n_player(3, 171);
    sc.at_phase(Phase::PreCombatMain);
    let monstrosity = sc
        .add_creature_from_oracle(P0, "Moldgraf Monstrosity", 8, 8, MOLDGRAF_MONSTROSITY)
        .id();
    let dead: Vec<ObjectId> = ["Morto A", "Morto B", "Morto C"]
        .iter()
        .map(|name| sc.add_creature_to_graveyard(P0, name, 2, 2).id())
        .collect();
    let land = sc.add_land_to_graveyard(P0, "Forest").id();
    let theirs = sc.add_creature_to_graveyard(P1, "De P1", 2, 2).id();
    let ruin = sc
        .add_spell_to_hand_from_oracle(P0, "Ruina", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast_from_anywhere(&mut runner, ruin, vec![TargetRef::Object(monstrosity)]);
    drive_turns(&mut runner, &[], |state| state.stack.is_empty());
    let state = runner.state();
    assert_eq!(state.objects[&monstrosity].zone, Zone::Exile);
    let returned = dead
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Battlefield)
        .count();
    assert_eq!(returned, 2, "exactly two of the three");
    assert_eq!(state.objects[&land].zone, Zone::Graveyard);
    assert_eq!(state.objects[&theirs].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Bane of Bala Ged
// ---------------------------------------------------------------------------

const BANE_OF_BALA_GED: &str =
    "Whenever this creature attacks, defending player exiles two permanents they control.";

/// CR 506.2 + CR 701.13a: the player Bane attacks exiles two permanents of
/// their own choice; the other opponent is untouched. A player with a single
/// permanent exiles it.
#[test]
fn bane_of_bala_ged_makes_the_defender_exile_two_permanents() {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 181);
    sc.at_phase(Phase::PreCombatMain);
    let bane = sc
        .add_creature_from_oracle(P0, "Bane of Bala Ged", 7, 5, BANE_OF_BALA_GED)
        .id();
    let p1: Vec<ObjectId> = vec![
        sc.add_creature(P1, "Defensor", 2, 2).id(),
        sc.add_basic_land(P1, ManaColor::Green),
        sc.add_basic_land(P1, ManaColor::Blue),
    ];
    let p2_land = sc.add_basic_land(P2, ManaColor::Black);
    let mut runner = sc.build();
    let mut chooser = None;
    let mut offered = Vec::new();
    for _ in 0..60 {
        let state = runner.state();
        if state.phase == Phase::DeclareBlockers || state.phase == Phase::PostCombatMain {
            break;
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => act(
                &mut runner,
                GameAction::DeclareAttackers {
                    attacks: vec![(bane, AttackTarget::Player(P1))],
                    bands: Vec::new(),
                },
            ),
            WaitingFor::EffectZoneChoice { player, cards, .. } => {
                chooser = Some(player);
                offered = cards.clone();
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: vec![p1[1], p1[2]],
                    },
                );
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert_eq!(chooser, Some(P1), "the defending player chooses");
    let mut offered_sorted = offered.clone();
    offered_sorted.sort();
    let mut expected = p1.clone();
    expected.sort();
    assert_eq!(offered_sorted, expected, "only P1's permanents");
    let state = runner.state();
    assert_eq!(state.objects[&p1[0]].zone, Zone::Battlefield);
    assert_eq!(state.objects[&p1[1]].zone, Zone::Exile);
    assert_eq!(state.objects[&p1[2]].zone, Zone::Exile);
    assert_eq!(state.objects[&p2_land].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// The Day of the Doctor
// ---------------------------------------------------------------------------

const DAY_OF_THE_DOCTOR: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\n\
I, II, III — Exile cards from the top of your library until you exile a legendary card. You may play that card for as long as this Saga remains on the battlefield. Put the rest of those exiled cards on the bottom of your library in a random order.\n\
IV — Choose up to three Doctors. You may exile all other creatures. If you do, this Saga deals 13 damage to you.";

/// CR 714.2b + CR 701.13a: chapter I exiles from the top until a legendary
/// card; that card stays exiled and playable, and the nonlegendary cards
/// exiled before it go to the bottom of the library (none stays in exile).
#[test]
fn the_day_of_the_doctor_chapter_one_keeps_the_legendary_card() {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 191);
    sc.at_phase(Phase::PreCombatMain);
    let saga = sc
        .add_enchantment_from_oracle(P0, "The Day of the Doctor", DAY_OF_THE_DOCTOR)
        .with_subtypes(vec!["Saga"])
        // CR 714.2: the chapter abilities are read with the Saga subtype in place.
        .from_oracle_text(DAY_OF_THE_DOCTOR)
        .id();
    sc.with_counter(saga, CounterType::Lore, 0);
    sc.with_library_top(P0, &["Swamp", "Swamp"]);
    let doctor = sc
        .add_creature_to_library_top(P0, "Doutor Lendario", 2, 2)
        .as_legendary()
        .id();
    let first = sc.add_creature_to_library_top(P0, "Comum Um", 1, 1).id();
    let second = sc.add_creature_to_library_top(P0, "Comum Dois", 1, 1).id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P0;
        state.phase = Phase::Draw;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    drive_turns(&mut runner, &[], |state| {
        state.phase == Phase::PreCombatMain && state.stack.is_empty()
    });
    let state = runner.state();
    assert_eq!(state.objects[&doctor].zone, Zone::Exile);
    for id in [first, second] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Library,
            "{id:?} to the bottom"
        );
    }
    let library = &state.players[0].library;
    let bottom_two: Vec<ObjectId> = library.iter().rev().take(2).copied().collect();
    assert!(
        bottom_two.contains(&first) && bottom_two.contains(&second),
        "the rest are on the bottom: {library:?}"
    );
    assert!(
        !state.objects[&doctor].casting_permissions.is_empty(),
        "the legendary card is playable from exile"
    );
}

// ---------------------------------------------------------------------------
// Plargg, Dean of Chaos
// ---------------------------------------------------------------------------

const PLARGG: &str = "{T}, Discard a card: Draw a card.\n\
{4}{R}, {T}: Reveal cards from the top of your library until you reveal a nonlegendary, nonland card with mana value 3 or less. You may cast that card without paying its mana cost. Put all revealed cards not cast this way on the bottom of your library in a random order.";

/// Activates Plargg's second ability over a library whose top is: a land, a
/// legendary 2-drop, a 5-drop, the hit (a 2-mana sorcery) and one card below.
/// Returns the runner and the ids by name.
fn activate_plargg(cast_the_hit: bool) -> (GameRunner, HashMap<&'static str, ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 201);
    sc.at_phase(Phase::PreCombatMain);
    let plargg = sc
        .add_creature_from_oracle(P0, "Plargg, Dean of Chaos", 2, 2, PLARGG)
        .id();
    let mut ids = HashMap::new();
    ids.insert(
        "below",
        sc.add_creature_to_library_top(P0, "Abaixo", 1, 1).id(),
    );
    ids.insert(
        "hit",
        sc.add_spell_to_library_top(P0, "Acerto", false)
            .from_oracle_text("You gain 3 life.")
            .with_mana_cost(ManaCost::generic(2))
            .id(),
    );
    ids.insert(
        "big",
        sc.add_creature_to_library_top(P0, "Grandao", 5, 5)
            .with_mana_cost(ManaCost::generic(5))
            .id(),
    );
    ids.insert(
        "legend",
        sc.add_creature_to_library_top(P0, "Lenda", 2, 2)
            .with_mana_cost(ManaCost::generic(2))
            .as_legendary()
            .id(),
    );
    ids.insert("land", sc.add_land_to_library_top(P0, "Forest").id());
    let mut pool = colorless(4);
    pool.push(ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]));
    sc.with_mana_pool(P0, pool);
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: plargg,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::OptionalEffectChoice { .. } => act(
                &mut runner,
                GameAction::DecideOptionalEffect {
                    accept: cast_the_hit,
                },
            ),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    (runner, ids)
}

/// CR 701.20a + CR 601.2: the reveal stops at the first nonlegendary, nonland
/// card with mana value 3 or less; it is cast for free, and every other
/// revealed card goes to the bottom while the unrevealed card stays on top.
#[test]
fn plargg_casts_the_first_cheap_nonlegendary_card_and_bottoms_the_rest() {
    let (runner, ids) = activate_plargg(true);
    let state = runner.state();
    assert_eq!(state.players[0].life, 23, "the hit was cast and resolved");
    assert_eq!(state.objects[&ids["hit"]].zone, Zone::Graveyard);
    let library = &state.players[0].library;
    assert_eq!(
        library.front(),
        Some(&ids["below"]),
        "the unrevealed card stays on top"
    );
    let bottom: Vec<ObjectId> = library.iter().rev().take(3).copied().collect();
    for name in ["land", "legend", "big"] {
        assert!(bottom.contains(&ids[name]), "{name} goes to the bottom");
    }
}

/// Control: declining the cast puts the hit on the bottom with the rest.
#[test]
fn plargg_declined_bottoms_every_revealed_card() {
    let (runner, ids) = activate_plargg(false);
    let state = runner.state();
    assert_eq!(state.players[0].life, 20);
    let library = &state.players[0].library;
    assert_eq!(library.front(), Some(&ids["below"]));
    let bottom: Vec<ObjectId> = library.iter().rev().take(4).copied().collect();
    for name in ["land", "legend", "big", "hit"] {
        assert!(bottom.contains(&ids[name]), "{name} goes to the bottom");
    }
}

// ---------------------------------------------------------------------------
// Ghastly Conscription
// ---------------------------------------------------------------------------

const GHASTLY_CONSCRIPTION: &str = "Exile all creature cards from target player's graveyard in a face-down pile, shuffle that pile, then manifest those cards. (To manifest a card, put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)";

/// CR 701.40a + CR 110.2a: every creature card of the targeted player's
/// graveyard is manifested under the caster's control — three cards, three
/// face-down 2/2s; the land and the other opponent's creature card stay put.
#[test]
fn ghastly_conscription_manifests_every_creature_card_of_the_target() {
    let mut sc = GameScenario::new_n_player(3, 211);
    sc.at_phase(Phase::PreCombatMain);
    let dead: Vec<ObjectId> = ["Cadaver A", "Cadaver B", "Cadaver C"]
        .iter()
        .map(|name| sc.add_creature_to_graveyard(P1, name, 4, 4).id())
        .collect();
    let land = sc.add_land_to_graveyard(P1, "Forest").id();
    let other = sc.add_creature_to_graveyard(P2, "De P2", 3, 3).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Ghastly Conscription", false, GHASTLY_CONSCRIPTION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast_from_anywhere(&mut runner, spell, vec![TargetRef::Player(P1)]);
    drive_turns(&mut runner, &[], |state| state.stack.is_empty());
    let state = runner.state();
    for id in &dead {
        let object = &state.objects[id];
        assert_eq!(object.zone, Zone::Battlefield, "{id:?} manifested");
        assert!(object.face_down);
        assert_eq!(object.controller, P0);
        assert_eq!(object.owner, P1);
    }
    assert_eq!(state.objects[&land].zone, Zone::Graveyard);
    assert_eq!(state.objects[&other].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Jeskai Infiltrator
// ---------------------------------------------------------------------------

const JESKAI_INFILTRATOR: &str = "This creature can't be blocked as long as you control no other creatures.\n\
When this creature deals combat damage to a player, exile it and the top card of your library in a face-down pile, shuffle that pile, then manifest those cards. (To manifest a card, put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)";

/// CR 701.40a: after its combat damage the Infiltrator itself and the top card
/// of its controller's library are exiled and both manifested: two face-down
/// 2/2s, one of them the Infiltrator's own card.
#[test]
fn jeskai_infiltrator_manifests_itself_and_the_top_card() {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 221);
    sc.at_phase(Phase::PreCombatMain);
    let infiltrator = sc
        .add_creature_from_oracle(P0, "Jeskai Infiltrator", 2, 3, JESKAI_INFILTRATOR)
        .id();
    sc.with_library_top(P0, &["Island"]);
    let top = sc.add_creature_to_library_top(P0, "Topo", 1, 1).id();
    let mut runner = sc.build();
    drive_turns(&mut runner, &[(infiltrator, P1)], |state| {
        state.phase == Phase::PostCombatMain
    });
    let state = runner.state();
    assert_eq!(state.players[1].life, 18);
    for id in [infiltrator, top] {
        let object = &state.objects[&id];
        assert_eq!(object.zone, Zone::Battlefield, "{id:?} manifested");
        assert!(object.face_down, "{id:?} face down");
        assert_eq!(object.controller, P0);
    }
    assert_eq!(
        state.players[0].library.len(),
        1,
        "only the top card left the library"
    );
}

// ---------------------------------------------------------------------------
// Chaos Mutation
// ---------------------------------------------------------------------------

const CHAOS_MUTATION: &str = "Exile any number of target creatures controlled by different players. For each creature exiled this way, its controller reveals cards from the top of their library until they reveal a creature card, puts that card onto the battlefield, then puts the rest on the bottom of their library in a random order.";

/// CR 115.1 + CR 701.20a: each exiled creature's controller digs their own
/// library to a creature card and puts it onto the battlefield under their
/// control; the lands revealed on the way go to that library's bottom.
#[test]
fn chaos_mutation_makes_each_controller_dig_their_own_library() {
    let mut sc = GameScenario::new_n_player(3, 241);
    sc.at_phase(Phase::PreCombatMain);
    let p1_creature = sc.add_creature(P1, "Velho P1", 2, 2).id();
    let p2_creature = sc.add_creature(P2, "Velho P2", 2, 2).id();
    let mut fresh = HashMap::new();
    for (seat, name) in [(P1, "Novo P1"), (P2, "Novo P2")] {
        sc.with_library_top(seat, &["Island"]);
        fresh.insert(seat, sc.add_creature_to_library_top(seat, name, 4, 4).id());
        sc.with_library_top(seat, &["Forest"]);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Chaos Mutation", true, CHAOS_MUTATION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast_from_anywhere(
        &mut runner,
        spell,
        vec![
            TargetRef::Object(p1_creature),
            TargetRef::Object(p2_creature),
        ],
    );
    drive_turns(&mut runner, &[], |state| state.stack.is_empty());
    let state = runner.state();
    for (seat, old) in [(P1, p1_creature), (P2, p2_creature)] {
        assert_eq!(state.objects[&old].zone, Zone::Exile);
        let new = &state.objects[&fresh[&seat]];
        assert_eq!(new.zone, Zone::Battlefield, "{seat:?} found its creature");
        assert_eq!(new.controller, seat);
        let library = &state.players[seat.0 as usize].library;
        assert_eq!(
            state.objects[library.back().unwrap()].name,
            "Forest",
            "{seat:?}: the revealed land is on the bottom"
        );
    }
}

// ---------------------------------------------------------------------------
// Mirror Match
// ---------------------------------------------------------------------------

const MIRROR_MATCH: &str = "Cast this spell only during the declare blockers step.\n\
For each creature attacking you or a planeswalker you control, create a token that's a copy of that creature and that's blocking that creature. Exile those tokens at end of combat.";

/// CR 506.3 + CR 509.1: P1 attacks P0, P0's planeswalker and P2. Mirror Match,
/// cast by P0 in the declare blockers step, copies only the two creatures
/// attacking P0 or P0's planeswalker, each copy blocking its original; the
/// creature attacking P2 is not copied. The tokens are exiled at end of combat.
#[test]
fn mirror_match_copies_only_the_creatures_attacking_you_or_your_planeswalkers() {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 261);
    sc.at_phase(Phase::PreCombatMain);
    let at_me = sc.add_creature(P1, "Contra Mim", 3, 3).id();
    let at_walker = sc.add_creature(P1, "Contra Planeswalker", 2, 2).id();
    let at_p2 = sc.add_creature(P1, "Contra P2", 4, 4).id();
    let walker = sc
        .add_planeswalker_from_oracle(P0, "Andarilho", "Jace", 5, "+1: Draw a card.")
        .id();
    let mirror = sc
        .add_spell_to_hand_from_oracle(P0, "Mirror Match", true, MIRROR_MATCH)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 3]);
    }
    let mut runner = sc.build();
    let mut copies_blocking = Vec::new();
    let mut cast = false;
    for _ in 0..200 {
        let state = runner.state();
        if cast && state.phase == Phase::PostCombatMain {
            break;
        }
        // Read the blocks once the spell has resolved, before combat damage
        // kills the copies and their originals.
        if cast && state.stack.is_empty() && copies_blocking.is_empty() {
            if let Some(combat) = &state.combat {
                copies_blocking = combat
                    .blocker_to_attacker
                    .iter()
                    .flat_map(|(blocker, attackers)| {
                        attackers.iter().map(move |attacker| (*blocker, *attacker))
                    })
                    .map(|(blocker, attacker)| {
                        // The token copies the creature it blocks.
                        assert_eq!(state.objects[&blocker].name, state.objects[&attacker].name);
                        assert!(state.objects[&blocker].is_token);
                        (blocker, attacker)
                    })
                    .collect();
            }
        }
        match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers { player, .. } => act(
                &mut runner,
                GameAction::DeclareAttackers {
                    attacks: if player == P1 {
                        vec![
                            (at_me, AttackTarget::Player(P0)),
                            (at_walker, AttackTarget::Planeswalker(walker)),
                            (at_p2, AttackTarget::Player(P2)),
                        ]
                    } else {
                        Vec::new()
                    },
                    bands: Vec::new(),
                },
            ),
            WaitingFor::DeclareBlockers { .. } => act(
                &mut runner,
                GameAction::DeclareBlockers {
                    assignments: Vec::new(),
                },
            ),
            WaitingFor::Priority { player }
                if player == P0
                    && state.active_player == P1
                    && state.phase == Phase::DeclareBlockers
                    && !cast =>
            {
                cast = true;
                cast_from_anywhere(&mut runner, mirror, Vec::new());
            }
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(cast, "P0 reached the declare blockers step with priority");
    let state = runner.state();
    let originals: Vec<ObjectId> = copies_blocking
        .iter()
        .map(|(_, attacker)| *attacker)
        .collect();
    assert_eq!(copies_blocking.len(), 2, "{copies_blocking:?}");
    assert!(originals.contains(&at_me) && originals.contains(&at_walker));
    assert!(!originals.contains(&at_p2));
    for (copy, _) in &copies_blocking {
        assert!(
            !state.battlefield.contains(copy),
            "the token is exiled at end of combat"
        );
    }
}

// ---------------------------------------------------------------------------
// Necromantic Selection
// ---------------------------------------------------------------------------

const NECROMANTIC_SELECTION: &str = "Destroy all creatures, then return a creature card put into a graveyard this way to the battlefield under your control. It's a black Zombie in addition to its other colors and types. Exile Necromantic Selection.";

/// CR 701.8a + CR 205.1b: every creature is destroyed; the caster picks one of
/// the creature cards put into a graveyard this way (any player's), and it
/// returns under the caster's control as a black Zombie in addition to its
/// other colors and types. The spell is exiled.
#[test]
fn necromantic_selection_returns_any_destroyed_creature_as_a_black_zombie() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 271);
    sc.at_phase(Phase::PreCombatMain);
    let mine = sc.add_creature(P0, "Meu", 2, 2).id();
    let theirs = sc
        .add_creature(P2, "Dragao Alheio", 5, 5)
        .with_color(vec![ManaColor::Red])
        .with_subtypes(vec!["Dragon"])
        .id();
    let old_corpse = sc.add_creature_to_graveyard(P1, "Ja Morto", 9, 9).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Necromantic Selection", false, NECROMANTIC_SELECTION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast_from_anywhere(&mut runner, spell, Vec::new());
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::EffectZoneChoice { cards, .. }
            | WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                offered = cards.clone();
                act(
                    &mut runner,
                    GameAction::SelectCards {
                        cards: vec![theirs],
                    },
                );
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let mut offered_sorted = offered.clone();
    offered_sorted.sort();
    let mut expected = vec![mine, theirs];
    expected.sort();
    assert_eq!(
        offered_sorted, expected,
        "only the creatures destroyed this way"
    );
    assert!(!offered.contains(&old_corpse));
    let state = runner.state();
    let zombie = &state.objects[&theirs];
    assert_eq!(zombie.zone, Zone::Battlefield);
    assert_eq!(zombie.controller, P0);
    assert!(zombie.color.contains(&ManaColor::Black));
    assert!(
        zombie.color.contains(&ManaColor::Red),
        "in addition to its colors"
    );
    let subtypes = &zombie.card_types.subtypes;
    assert!(subtypes.iter().any(|s| s == "Zombie") && subtypes.iter().any(|s| s == "Dragon"));
    assert_eq!(state.objects[&mine].zone, Zone::Graveyard);
    assert_eq!(state.objects[&spell].zone, Zone::Exile);
}

// ---------------------------------------------------------------------------
// Kheru Spellsnatcher
// ---------------------------------------------------------------------------

const KHERU_SPELLSNATCHER: &str = "Morph {4}{U}{U} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\n\
When this creature is turned face up, counter target spell. If that spell is countered this way, exile it instead of putting it into its owner's graveyard. You may cast that card without paying its mana cost for as long as it remains exiled.";

/// CR 702.37e + CR 701.6a: turning Kheru face up counters P1's spell; the
/// countered card is exiled instead of going to the graveyard, and P0 may
/// then cast it from exile without paying its mana cost.
#[test]
fn kheru_spellsnatcher_steals_the_spell_it_counters() {
    let mut sc = GameScenario::new_n_player(3, 281);
    sc.at_phase(Phase::PreCombatMain);
    let kheru = sc
        .add_creature_to_hand_from_oracle(P0, "Kheru Spellsnatcher", 3, 3, KHERU_SPELLSNATCHER)
        .id();
    let bolt = sc
        .add_spell_to_hand_from_oracle(P1, "Raio", true, "Raio deals 3 damage to target player.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    for _ in 0..9 {
        let unit = ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]);
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    let card_id = runner.state().objects[&kheru].card_id;
    act(
        &mut runner,
        GameAction::PlayFaceDown {
            object_id: kheru,
            card_id,
        },
    );
    drive_turns(&mut runner, &[], |state| state.stack.is_empty());
    assert!(runner.state().objects[&kheru].face_down);

    act(&mut runner, GameAction::PassPriority);
    assert!(matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1));
    cast_from_anywhere(&mut runner, bolt, vec![TargetRef::Player(P0)]);
    drive_turns(
        &mut runner,
        &[],
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    act(
        &mut runner,
        GameAction::TurnFaceUp {
            object_id: kheru,
            x: 0,
        },
    );
    for _ in 0..30 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                let want = TargetRef::Object(bolt);
                assert!(target_slots[0].legal_targets.contains(&want));
                act(&mut runner, GameAction::ChooseTarget { target: Some(want) });
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert_eq!(
        runner.state().objects[&bolt].zone,
        Zone::Exile,
        "exiled instead"
    );
    assert_eq!(runner.state().players[0].life, 20, "countered");

    drive_turns(
        &mut runner,
        &[],
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast_from_anywhere(&mut runner, bolt, vec![TargetRef::Player(P1)]);
    drive_turns(&mut runner, &[], |state| state.stack.is_empty());
    assert_eq!(runner.state().players[1].life, 17, "P0 cast it for free");
    assert_eq!(runner.state().objects[&bolt].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&bolt].owner, P1);
}

// ---------------------------------------------------------------------------
// Invent (Invert // Invent) and Axgard Armory: "a X card and/or a Y card"
// ---------------------------------------------------------------------------

const INVENT: &str = "Search your library for an instant card and/or a sorcery card, reveal them, put them into your hand, then shuffle.";

const AXGARD_ARMORY: &str = "This land enters tapped.\n\
{T}: Add {W}.\n\
{1}{R}{R}{W}, {T}, Sacrifice this land: Search your library for an Aura card and/or an Equipment card, reveal them, put them into your hand, then shuffle.";

/// Answers the search prompt with `pick` (recording what it offered) and
/// passes priority until the stack is empty.
fn resolve_search_picking(runner: &mut GameRunner, pick: &[ObjectId]) -> Vec<ObjectId> {
    let mut offered = Vec::new();
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::SearchChoice { cards, .. } => {
                offered = cards.clone();
                GameAction::SelectCards {
                    cards: pick.to_vec(),
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    offered
}

/// CR 701.23a + CR 701.23b: Invent finds an instant card and a sorcery card
/// (one of each), offering neither a creature card nor a second card of a
/// description already filled.
#[test]
fn invent_finds_an_instant_and_a_sorcery() {
    let mut sc = GameScenario::new_n_player(3, 291);
    sc.at_phase(Phase::PreCombatMain);
    let invent = sc
        .add_spell_to_hand_from_oracle(P0, "Invent", true, INVENT)
        .id();
    let instant = sc.add_spell_to_library_top(P0, "Instantaneo", true).id();
    let sorcery = sc.add_spell_to_library_top(P0, "Feitico", false).id();
    let creature = sc.add_creature_to_library_top(P0, "Criatura", 2, 2).id();
    let mut runner = sc.build();
    runner.state_mut().players[0].mana_pool.clear();
    for unit in colorless(6) {
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    let card_id = runner.state().objects[&invent].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: invent,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let offered = resolve_search_picking(&mut runner, &[instant, sorcery]);
    assert!(
        offered.contains(&instant) && offered.contains(&sorcery),
        "{offered:?}"
    );
    assert!(!offered.contains(&creature), "{offered:?}");
    let state = runner.state();
    assert_eq!(state.objects[&instant].zone, Zone::Hand);
    assert_eq!(state.objects[&sorcery].zone, Zone::Hand);
    assert_eq!(state.objects[&creature].zone, Zone::Library);
}

/// CR 701.23b: Axgard Armory may find only an Aura when P0 picks no
/// Equipment; two Auras, two cards of one description, are refused.
#[test]
fn axgard_armory_finds_an_aura_and_or_an_equipment() {
    let mut sc = GameScenario::new_n_player(3, 292);
    sc.at_phase(Phase::PreCombatMain);
    let armory = sc
        .add_land(P0, "Axgard Armory")
        .from_oracle_text(AXGARD_ARMORY)
        .id();
    let aura_a = sc
        .add_enchantment_to_hand_from_oracle(P0, "Aura A", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let aura_b = sc
        .add_enchantment_to_hand_from_oracle(P0, "Aura B", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .id();
    let equipment = sc
        .add_creature_to_library_top(P0, "Equipamento", 0, 0)
        .as_artifact()
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = sc.build();
    // The two Auras start in the library, below the Equipment.
    for aura in [aura_a, aura_b] {
        let state = runner.state_mut();
        state.players[0].hand.retain(|id| *id != aura);
        state.objects.get_mut(&aura).unwrap().zone = Zone::Library;
        state.players[0].library.push_back(aura);
    }
    runner.state_mut().objects.get_mut(&armory).unwrap().tapped = false;
    for kind in [
        ManaType::Red,
        ManaType::Red,
        ManaType::White,
        ManaType::Colorless,
    ] {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            kind,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: armory,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..20 {
        if matches!(runner.state().waiting_for, WaitingFor::SearchChoice { .. }) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![aura_a, aura_b],
            })
            .is_err(),
        "two Auras fill one description twice"
    );
    let offered = resolve_search_picking(&mut runner, &[aura_a]);
    assert!(
        offered.contains(&aura_a) && offered.contains(&aura_b),
        "{offered:?}"
    );
    let state = runner.state();
    assert_eq!(
        state.objects[&aura_a].zone,
        Zone::Hand,
        "only the Aura is taken"
    );
    assert_eq!(state.objects[&aura_b].zone, Zone::Library);
    assert_eq!(state.objects[&equipment].zone, Zone::Library, "none picked");
    assert_eq!(
        state.objects[&armory].zone,
        Zone::Graveyard,
        "sacrificed as a cost"
    );
}
