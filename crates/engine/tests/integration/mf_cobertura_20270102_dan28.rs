//! Cartas já lidas, agora por inteiro: o tipo comum aos materiais e o X que é exatamente o dobro.

use engine::game::printed_cards::snapshot_object_base_face;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, cast, colorless, give, libraries, offered, play_until, settle, target,
    target_player, zone, P2,
};

const APEX_OBSERVATORY: &str = "This artifact enters tapped. As it enters, choose a card type shared among two exiled cards used to craft it.\n{T}: The next spell you cast this turn of the chosen type can be cast without paying its mana cost.";

/// CR 702.167c + CR 205.2a: só um tipo que as duas cartas exiladas têm; e a próxima mágica desse
/// tipo, e só ela, sai de graça.
#[test]
fn apex_observatory_frees_a_spell_of_the_shared_type() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let apex = scenario
        .add_artifact_to_hand_from_oracle(P0, "Apex Observatory", APEX_OBSERVATORY)
        .id();
    let eye = scenario
        .add_artifact_to_hand_from_oracle(P0, "Eye of Ojer Taq", "")
        .from_oracle_text_with_keywords(
            &["craft"],
            "{T}: Add one mana of any color.\nCraft with two that share a card type {6}",
        )
        .id();
    let materials = ["Old Bear", "Old Wolf"]
        .map(|name| scenario.add_creature_to_graveyard(P0, name, 2, 2).id());
    let word = scenario
        .add_spell_to_hand_from_oracle(P0, "Costly Word", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(5))
        .id();
    let giants = ["First Giant", "Second Giant"].map(|name| {
        scenario
            .add_creature_to_hand(P0, name, 5, 5)
            .with_mana_cost(ManaCost::generic(5))
            .id()
    });
    let mut runner = scenario.build();
    let back = snapshot_object_base_face(&runner.state().objects[&apex]);
    runner.state_mut().objects.get_mut(&eye).unwrap().back_face = Some(back);
    cast(&mut runner, eye);
    settle(&mut runner, |_| None);
    give(&mut runner, P0, colorless(6));
    let craft = (1..4)
        .find(|index| {
            offered(&runner, |action| {
                matches!(action, GameAction::ActivateAbility { source_id, ability_index, .. }
                    if *source_id == eye && ability_index == index)
            })
            .is_some()
        })
        .expect("dá para montar");
    assert!(activate(&mut runner, eye, craft));
    let mut choices = Vec::new();
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
            cards: materials.to_vec(),
        }),
        WaitingFor::NamedChoice { options, .. } => {
            choices.push(options.clone());
            Some(GameAction::ChooseOption {
                choice: options[0].clone(),
            })
        }
        _ => None,
    });
    assert_eq!(runner.state().objects[&eye].name, "Apex Observatory");
    assert_eq!(choices, [vec!["Creature".to_string()]]);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(activate(&mut runner, eye, 0));
    settle(&mut runner, |_| None);
    let mut tries = |spell| {
        let card_id = runner.state().objects[&spell].card_id;
        let cast = runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok();
        settle(&mut runner, |_| None);
        cast
    };
    assert!(!tries(word), "não é do tipo escolhido");
    assert!(tries(giants[0]));
    assert!(!tries(giants[1]), "era só a próxima");
    assert_eq!(zone(&runner, giants[0]), Zone::Battlefield);
}

/// CR 601.2b: X é exatamente o dobro do valor de mana; um X ímpar não serve a mágica nenhuma.
#[test]
fn reflecting_mirror_refuses_an_odd_x() {
    for (x, works) in [(3, false), (4, true), (5, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let bolt = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Small Bolt",
                true,
                "Small Bolt deals 3 damage to any target.",
            )
            .with_mana_cost(ManaCost::generic(2))
            .id();
        let mirror = scenario.add_artifact_from_oracle(P1, "Reflecting Mirror", "{X}, {T}: Change the target of target spell with a single target if that target is you. The new target must be a player. X is twice the mana value of that spell.").id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(2));
        give(&mut runner, P1, colorless(6));
        cast(&mut runner, bolt);
        runner.act(target_player(P1)).expect("mira P1");
        play_until(
            &mut runner,
            |runner| runner.state().priority_player == P1,
            |_| None,
        );
        assert!(activate(&mut runner, mirror, 0));
        if matches!(runner.state().waiting_for, WaitingFor::ChooseXValue { .. }) {
            let chosen = runner.act(GameAction::ChooseX { value: x }).is_ok();
            let offered = chosen && offered(&runner, |a| *a == target(bolt)).is_some();
            let aimed = offered || (chosen && runner.state().stack.len() == 2);
            assert_eq!(aimed, works, "X = {x}");
        } else {
            panic!("{:?}", runner.state().waiting_for);
        }
    }
}
