//! Relatos da mesa de 30/12/2026 (rodada das 09h UTC).

use engine::ai_support::legal_actions;
use engine::game::casting::{activated_ability_definitions, can_activate_ability_now};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::Effect;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const QUICKSILVER_ELEMENTAL: &str = "{U}: This creature gains all activated abilities of target creature until end of turn. (If any of the abilities use that creature's name, use this creature's name instead.)\nYou may spend blue mana as though it were mana of any color to pay the activation costs of this creature's abilities.";
const VIVI: &str = "{0}: Add X mana in any combination of {U} and/or {R}, where X is Vivi Ornitier's power. Activate only during your turn and only once each turn.\nWhenever you cast a noncreature spell, put a +1/+1 counter on Vivi Ornitier and it deals 1 damage to each opponent.";
const MANA_SCULPT: &str = "Counter target spell. If you control a Wizard, add an amount of {C} equal to the amount of mana spent to cast that spell at the beginning of your next main phase.";

fn mana(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].mana_pool.total()
}

fn give(runner: &mut GameRunner, player: PlayerId, color: ManaType, amount: usize) {
    for _ in 0..amount {
        let _ = runner
            .state_mut()
            .add_mana_to_pool(player, ManaUnit::new(color, ObjectId(0), false, vec![]));
    }
}

/// As habilidades de mana de `source` que podem ser ativadas agora.
fn ready_mana_abilities(runner: &GameRunner, source: ObjectId) -> Vec<usize> {
    activated_ability_definitions(runner.state(), source)
        .into_iter()
        .filter(|(index, definition)| {
            matches!(*definition.effect, Effect::Mana { .. })
                && can_activate_ability_now(runner.state(), P0, source, *index)
        })
        .map(|(index, _)| index)
        .collect()
}

/// Ativa a habilidade de mana e responde às escolhas de cor.
fn tap_for_mana(runner: &mut GameRunner, source: ObjectId, ability_index: usize) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the mana ability is legal");
    for _ in 0..10 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            return;
        }
        let choice = legal_actions(runner.state())
            .into_iter()
            .next()
            .expect("a color");
        runner.act(choice).expect("the color choice is legal");
    }
    panic!("the mana ability never finished");
}

/// Relato bdcdcfc2: o Quicksilver Elemental ganhava a habilidade da Vivi de novo, mas ela já
/// contava como usada. Cada cópia de uma habilidade "só uma vez por turno" tem o próprio uso
/// (CR 602.5b, CR 113.2c).
#[test]
fn each_copy_of_a_once_each_turn_ability_can_be_activated() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let vivi = scenario
        .add_creature_from_oracle(P0, "Vivi Ornitier", 0, 3, VIVI)
        .id();
    let elemental = scenario
        .add_creature_from_oracle(P0, "Quicksilver Elemental", 3, 4, QUICKSILVER_ELEMENTAL)
        .id();
    let mut runner = scenario.build();

    for round in 1..=3 {
        give(&mut runner, P0, ManaType::Blue, 1);
        runner.activate(elemental, 0).target_object(vivi).resolve();
        let ready = ready_mana_abilities(&runner, elemental);
        assert_eq!(ready.len(), 1, "round {round}: only the new copy is unused");
        let before = mana(&runner, P0);
        tap_for_mana(&mut runner, elemental, ready[0]);
        assert_eq!(mana(&runner, P0), before + 3, "round {round}");
        assert!(
            ready_mana_abilities(&runner, elemental).is_empty(),
            "round {round}: that copy is spent"
        );
    }

    // Duas cópias ganhas em seguida, as duas ainda por usar.
    for _ in 0..2 {
        give(&mut runner, P0, ManaType::Blue, 1);
        runner.activate(elemental, 0).target_object(vivi).resolve();
    }
    assert_eq!(ready_mana_abilities(&runner, elemental).len(), 2);
}

/// Controle: a própria Vivi segue com um uso só por turno.
#[test]
fn a_printed_once_each_turn_ability_stays_once() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let vivi = scenario
        .add_creature_from_oracle(P0, "Vivi Ornitier", 3, 3, VIVI)
        .id();
    let mut runner = scenario.build();
    let ready = ready_mana_abilities(&runner, vivi);
    assert_eq!(ready.len(), 1);
    tap_for_mana(&mut runner, vivi, ready[0]);
    assert!(ready_mana_abilities(&runner, vivi).is_empty());
}

/// Relato fc841b06, motor certo: a mana "a mais" era do Mana Sculpt, que devolve {C} no valor
/// gasto na mágica anulada (quatro, da Goreclaw), uma vez só, no começo da fase principal.
#[test]
fn mana_sculpt_pays_back_the_mana_spent_once() {
    for (has_wizard, expected) in [(true, 4), (false, 0)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        for i in 0..5 {
            scenario.add_card_to_library_top(P0, &format!("Mine {i}"));
            scenario.add_card_to_library_top(P1, &format!("Theirs {i}"));
        }
        let mut creature = scenario.add_creature(P0, "Vivi", 0, 3);
        if has_wizard {
            creature.with_subtypes(vec!["Wizard"]);
        }
        let sculpt = scenario
            .add_spell_to_hand_from_oracle(P0, "Mana Sculpt", true, MANA_SCULPT)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
                generic: 1,
            })
            .id();
        let goreclaw = scenario
            .add_creature_to_hand(P1, "Goreclaw", 4, 3)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Green],
                generic: 3,
            })
            .id();
        let mut runner = scenario.build();
        runner.state_mut().active_player = P1;
        runner.state_mut().priority_player = P1;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
        give(&mut runner, P1, ManaType::Green, 4);
        give(&mut runner, P0, ManaType::Blue, 3);

        let cast = |object_id: ObjectId, runner: &GameRunner| GameAction::CastSpell {
            object_id,
            card_id: runner.state().objects[&object_id].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        };
        let action = cast(goreclaw, &runner);
        runner.act(action).expect("cast the creature");
        runner.act(GameAction::PassPriority).expect("pass to P0");
        let action = cast(sculpt, &runner);
        runner.act(action).expect("cast Mana Sculpt");
        runner.advance_until_stack_empty();

        let mut most = 0;
        for _ in 0..60 {
            let state = runner.state();
            if state.active_player == P0 && state.phase == Phase::PreCombatMain {
                most = most.max(mana(&runner, P0));
            }
            if state.active_player == P0 && state.phase == Phase::BeginCombat {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
        }
        assert_eq!(most, expected, "Wizard: {has_wizard}");
        assert_eq!(runner.state().active_player, P0);
    }
}
