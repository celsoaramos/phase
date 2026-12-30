//! Relatos da mesa de 17/12/2026 (rodada das 19h UTC).

use engine::game::game_object::AttachTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::triggers::drain_order_triggers_with_identity;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const DRACH_NYEN: &str = "Echo of the First Murder — When Drach'Nyen enters, exile up to one target creature.\nDaemon Sword — Equipped creature has menace and gets +X/+0, where X is the exiled card's power.\nEquip {2}";

/// Passa prioridade com a pilha cheia e responde a escolha de alvo de gatilho
/// com `target`; o resto vai na primeira ação legal.
fn settle(runner: &mut GameRunner, target: Option<ObjectId>) {
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: target.map(TargetRef::Object),
                    })
                    .expect("alvo");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => {
                let legal = engine::ai_support::legal_actions(runner.state());
                let Some(action) = legal.into_iter().next() else {
                    panic!("sem ação para {other:?}");
                };
                runner.act(action).expect("ação legal");
            }
        }
    }
}

fn attach(runner: &mut GameRunner, eq: ObjectId, host: ObjectId) {
    {
        let obj = runner.state_mut().objects.get_mut(&eq).unwrap();
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.attached_to = Some(AttachTarget::Object(host));
    }
    runner
        .state_mut()
        .objects
        .get_mut(&host)
        .unwrap()
        .attachments
        .push(eq);
    evaluate_layers(runner.state_mut());
}

/// Drach'Nyen: "Equipped creature ... gets +X/+0, where X is the exiled card's
/// power." Relato: exilou Angel of Vitality (2/2) e o Tetsuo equipado não
/// ganhou nada. A carta exilada pela habilidade de entrada é a do X (CR 607.2a).
#[test]
fn drach_nyen_equipped_creature_gets_exiled_card_power() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Tetsuo", 3, 3).id();
    let angel = scenario.add_creature(P1, "Angel", 5, 2).id();
    let sword = scenario
        .add_artifact_to_hand_from_oracle(P0, "Drach'Nyen", DRACH_NYEN)
        .id();
    let mut runner = scenario.build();
    {
        let _ = runner.cast(sword).commit();
    }
    settle(&mut runner, Some(angel));
    assert_eq!(
        runner.state().objects[&angel].zone,
        Zone::Exile,
        "o anjo foi exilado"
    );
    let sword_now = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Drach'Nyen")
        .expect("Drach'Nyen no campo");
    attach(&mut runner, sword_now, host);
    assert_eq!(
        runner.state().objects[&host].power,
        Some(8),
        "3 + o poder da carta exilada (5)"
    );
}

const EZURIS_PREDATION: &str = "For each creature your opponents control, create a 4/4 green Phyrexian Beast creature token. Each of those tokens fights a different one of those creatures.";

/// Ezuri's Predation: cada ficha luta com uma criatura diferente do oponente.
/// Relato: criou as 5 fichas e nenhuma lutou.
#[test]
fn ezuris_predation_each_token_fights_a_different_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P1, "Bird A", 1, 1).id();
    let b = scenario.add_creature(P1, "Knight", 3, 3).id();
    let c = scenario.add_creature(P1, "Wall", 0, 6).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Ezuri's Predation", false, EZURIS_PREDATION)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    settle(&mut runner, None);
    let state = runner.state();
    let tokens: Vec<_> = state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].controller == P0 && state.objects[id].is_token)
        .copied()
        .collect();
    assert_eq!(tokens.len(), 3, "uma ficha por criatura do oponente");
    assert_eq!(state.objects[&a].zone, Zone::Graveyard, "a 1/1 morre");
    assert_eq!(state.objects[&b].zone, Zone::Graveyard, "a 3/3 morre");
    assert_eq!(state.objects[&c].zone, Zone::Battlefield, "a 0/6 fica");
    assert_eq!(state.objects[&c].damage_marked, 4, "a 0/6 leva 4");
    let mut dealt: Vec<u32> = tokens
        .iter()
        .map(|id| state.objects[id].damage_marked)
        .collect();
    dealt.sort();
    assert_eq!(
        dealt,
        vec![0, 1, 3],
        "cada ficha leva o dano de UMA criatura"
    );
}
