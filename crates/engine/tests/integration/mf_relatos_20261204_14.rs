//! Relatos da mesa de 04/12/2026 (rodada das 14h UTC).
//!
//! - Sphinx's Approach: "you may exile this spell and four cards named Sphinx's
//!   Approach from your graveyard. If you do, search …" fetched a Sphinx with an
//!   EMPTY graveyard — the "four cards named …" half was an `Unimplemented` gap,
//!   so exiling the spell alone counted as having done it.
//! - Commence the Endgame: "Draw two cards, then amass Zombies X, where X is the
//!   number of cards in your hand" was a whole-line `Unimplemented`: nothing
//!   happened at all.
//! - Dream Eater: "When this creature enters, surveil 4. When you do, you may
//!   return target nonland permanent an opponent controls to its owner's hand."

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::Effect;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const REST_IN_PEACE: &str =
    "If a card or token would be put into a graveyard from anywhere, exile it instead.";

const SPHINXS_APPROACH: &str = "Draw two cards. Then you may exile this spell and four cards named Sphinx's Approach from your graveyard. If you do, search your library for a Sphinx creature card, put it onto the battlefield, then shuffle.";

fn approach_board(
    in_graveyard: usize,
) -> (
    engine::game::scenario::GameRunner,
    engine::types::identifiers::ObjectId,
    engine::types::identifiers::ObjectId,
    Vec<engine::types::identifiers::ObjectId>,
) {
    approach_board_with(in_graveyard, 0)
}

fn approach_board_with(
    in_graveyard: usize,
    rest_in_peace: usize,
) -> (
    engine::game::scenario::GameRunner,
    engine::types::identifiers::ObjectId,
    engine::types::identifiers::ObjectId,
    Vec<engine::types::identifiers::ObjectId>,
) {
    let mut scenario = GameScenario::new_n_player(2, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..rest_in_peace {
        scenario.add_enchantment_from_oracle(P1, "Rest in Peace", REST_IN_PEACE);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Sphinx's Approach", true, SPHINXS_APPROACH)
        .with_mana_cost(ManaCost::zero())
        .id();
    let graveyard: Vec<_> = (0..in_graveyard)
        .map(|_| {
            scenario
                .add_spell_to_graveyard(P0, "Sphinx's Approach", true)
                .id()
        })
        .collect();
    // A decoy instant with another name must never count toward the four.
    scenario.add_spell_to_graveyard(P0, "Opt", true);
    let sphinx = scenario
        .add_spell_to_library_top(P0, "Sharding Sphinx", false)
        .id();
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let mut runner = scenario.build();
    {
        use engine::types::card_type::CoreType;
        let obj = runner.state_mut().objects.get_mut(&sphinx).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact, CoreType::Creature];
        obj.card_types.subtypes = vec!["Sphinx".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.power = Some(4);
        obj.toughness = Some(4);
        obj.base_power = Some(4);
        obj.base_toughness = Some(4);
    }
    (runner, spell, sphinx, graveyard)
}

/// Cast `spell` and drive the game until the stack is empty: accept every
/// optional effect and take the first legal answer to every other prompt.
fn cast_and_drive(
    runner: &mut engine::game::scenario::GameRunner,
    spell: engine::types::identifiers::ObjectId,
) {
    use engine::ai_support::legal_actions;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let cast = legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell))
        .expect("castable");
    runner.act(cast).unwrap();
    for _ in 0..60 {
        let state = runner.state();
        if matches!(state.waiting_for, WaitingFor::Priority { .. }) && state.stack.is_empty() {
            return;
        }
        let actions = legal_actions(state);
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains("accept: true"))
            .or_else(|| {
                actions.iter().find(|a| {
                    !matches!(a, GameAction::PassPriority)
                        && !matches!(a, GameAction::SelectCards { cards } if cards.is_empty())
                })
            })
            .or_else(|| actions.first())
            .cloned()
            .expect("some legal action");
        runner.act(pick).unwrap();
    }
    panic!("the spell never finished resolving");
}

fn zone(
    runner: &engine::game::scenario::GameRunner,
    id: engine::types::identifiers::ObjectId,
) -> Zone {
    runner.state().objects[&id].zone
}

#[test]
fn sphinxs_approach_parses_the_named_graveyard_exile() {
    let (runner, spell, _, _) = approach_board(0);
    let obj = &runner.state().objects[&spell];
    let text = format!("{:?}", obj.abilities);
    assert!(
        !text.contains("Unimplemented"),
        "the named-graveyard exile must not be a gap: {text}"
    );
}

#[test]
fn sphinxs_approach_without_four_in_graveyard_does_not_search() {
    for count in [0usize, 3] {
        let (mut runner, spell, sphinx, graveyard) = approach_board(count);
        cast_and_drive(&mut runner, spell);
        let outcome = &runner;
        assert_ne!(
            zone(outcome, sphinx),
            Zone::Battlefield,
            "with {count} copies in the graveyard the Sphinx must stay in the library"
        );
        for id in &graveyard {
            assert_eq!(zone(outcome, *id), Zone::Graveyard);
        }
        assert_eq!(
            zone(outcome, spell),
            Zone::Graveyard,
            "with {count} copies the spell is not exiled"
        );
    }
}

#[test]
fn sphinxs_approach_with_four_in_graveyard_fetches_the_sphinx() {
    let (mut runner, spell, sphinx, graveyard) = approach_board(4);
    cast_and_drive(&mut runner, spell);
    let outcome = &runner;
    assert_eq!(zone(outcome, sphinx), Zone::Battlefield);
    assert_eq!(zone(outcome, spell), Zone::Exile);
    for id in &graveyard {
        assert_eq!(zone(outcome, *id), Zone::Exile);
    }
}

const COMMENCE_THE_ENDGAME: &str = "This spell can't be countered.\nDraw two cards, then amass Zombies X, where X is the number of cards in your hand.";

#[test]
fn commence_the_endgame_draws_then_amasses_hand_size() {
    let mut scenario = GameScenario::new_n_player(2, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Commence the Endgame", true, COMMENCE_THE_ENDGAME)
        .with_mana_cost(ManaCost::zero())
        .id();
    scenario.add_card_to_hand(P0, "Kept A");
    scenario.add_card_to_hand(P0, "Kept B");
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let mut runner = scenario.build();
    {
        let text = format!("{:?}", runner.state().objects[&spell].abilities);
        assert!(!text.contains("Unimplemented"), "{text}");
        assert!(text.contains("Amass"), "{text}");
    }
    let outcome = runner.cast(spell).resolve();
    let state = outcome.state();
    let hand = state.players[0].hand.len();
    assert_eq!(hand, 4, "2 kept + 2 drawn");
    let army: Vec<_> = state
        .battlefield
        .iter()
        .filter_map(|id| state.objects.get(id))
        .filter(|o| o.controller == P0 && o.card_types.subtypes.iter().any(|s| s == "Army"))
        .collect();
    assert_eq!(army.len(), 1, "a Zombie Army token is created");
    assert_eq!(
        army[0].power,
        Some(4),
        "X counts the hand AFTER the two draws"
    );
}

const DREAM_EATER: &str = "Flash\nFlying\nWhen this creature enters, surveil 4. When you do, you may return target nonland permanent an opponent controls to its owner's hand.";

#[test]
fn dream_eater_parses_reflexive_bounce() {
    let mut scenario = GameScenario::new_n_player(2, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let eater = scenario
        .add_creature_to_hand_from_oracle(P0, "Dream Eater", 4, 3, DREAM_EATER)
        .with_mana_cost(ManaCost::zero())
        .id();
    let victim = scenario.add_creature(P1, "Victim", 2, 2).id();
    for i in 0..6 {
        scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let runner = scenario.build();
    let has_bounce = runner.state().objects[&eater]
        .trigger_definitions
        .iter_unchecked()
        .any(|entry| {
            let mut cur = entry.definition.execute.as_deref();
            while let Some(a) = cur {
                if matches!(a.effect.as_ref(), Effect::Bounce { .. }) {
                    return true;
                }
                cur = a.sub_ability.as_deref();
            }
            false
        });
    assert!(has_bounce);
    let _ = victim;
}

#[test]
fn dream_eater_reflexive_bounce_after_surveil() {
    for to_graveyard in [false, true] {
        use engine::ai_support::legal_actions;
        use engine::types::actions::GameAction;
        use engine::types::game_state::WaitingFor;
        let mut scenario = GameScenario::new_n_player(2, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let eater = scenario
            .add_creature_to_hand_from_oracle(P0, "Dream Eater", 4, 3, DREAM_EATER)
            .with_mana_cost(ManaCost::zero())
            .id();
        let victim = scenario.add_creature(P1, "Victim", 2, 2).id();
        for i in 0..6 {
            scenario.add_card_to_library_top(P0, &format!("Filler {i}"));
        }
        let mut runner = scenario.build();
        let cast = legal_actions(runner.state())
            .into_iter()
            .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == eater))
            .expect("castable");
        runner.act(cast).unwrap();
        for step in 0..40 {
            let wf = runner.state().waiting_for.clone();
            let actions = legal_actions(runner.state());
            eprintln!(
                "STEP {step}: {wf:?}\n  stack={} actions={actions:?}",
                runner.state().stack.len()
            );
            if matches!(wf, WaitingFor::Priority { .. }) && runner.state().stack.is_empty() {
                break;
            }
            if let WaitingFor::SurveilChoice { cards, .. } = &wf {
                let chosen = if to_graveyard {
                    cards.clone()
                } else {
                    Vec::new()
                };
                runner
                    .act(GameAction::SelectCards { cards: chosen })
                    .unwrap();
                continue;
            }
            let pick = actions
                .iter()
                .find(|a| {
                    format!("{a:?}").contains(&format!("{}", victim.0))
                        && !matches!(a, GameAction::PassPriority)
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| format!("{a:?}").contains("accept: true"))
                })
                .or_else(|| {
                    actions
                        .iter()
                        .find(|a| !matches!(a, GameAction::PassPriority))
                })
                .or_else(|| actions.first())
                .cloned()
                .expect("some action");
            eprintln!("  -> {pick:?}");
            runner.act(pick).unwrap();
        }
        assert_eq!(
            runner.state().objects[&victim].zone,
            Zone::Hand,
            "the reflexive bounce must be offered (surveil to graveyard: {to_graveyard})"
        );
    }
}

#[test]
fn approach_without_the_copies_under_two_rest_in_peace_settles() {
    // CR 608.2d + CR 701.13a: with too few copies the optional is not asked;
    // the spell's own move still asks the CR 616.1 ordering of the two
    // Rest in Peace, and the resolution finishes with the spell exiled.
    let (mut runner, spell, sphinx, _) = approach_board_with(0, 2);
    cast_and_drive(&mut runner, spell);
    assert_ne!(zone(&runner, sphinx), Zone::Battlefield);
    assert_eq!(zone(&runner, spell), Zone::Exile);
    assert!(runner.state().resolution_stack.is_empty());
}
