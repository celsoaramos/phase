//! Relatos da mesa de 16-17/12/2026 (rodada das 00h UTC).

use engine::game::combat::AttackTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const TETSUO: &str = "Whenever Tetsuo attacks, if it's equipped, choose one —\n• Tetsuo deals damage equal to the greatest mana value among Equipment attached to it to any target.\n• You may cast an instant or sorcery spell from your hand with mana value less than or equal to the greatest mana value among Equipment attached to Tetsuo without paying its mana cost.";

fn make_loose_equipment(runner: &mut GameRunner, eq: ObjectId, mv: u32) {
    let obj = runner.state_mut().objects.get_mut(&eq).unwrap();
    obj.card_types.core_types = vec![CoreType::Artifact];
    obj.card_types.subtypes = vec!["Equipment".to_string()];
    obj.base_card_types = obj.card_types.clone();
    obj.power = None;
    obj.toughness = None;
    obj.base_power = None;
    obj.base_toughness = None;
    obj.mana_cost = ManaCost::Cost {
        shards: vec![],
        generic: mv,
    };
}

fn make_equipment(runner: &mut GameRunner, eq: ObjectId, host: ObjectId, mv: u32) {
    use engine::game::game_object::AttachTarget;
    make_loose_equipment(runner, eq, mv);
    {
        let obj = runner.state_mut().objects.get_mut(&eq).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        obj.power = None;
        obj.toughness = None;
        obj.base_power = None;
        obj.base_toughness = None;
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

/// Tetsuo, Imperial Champion: "Whenever Tetsuo attacks, if it's equipped,
/// choose one —". Relato: atacou equipado com The Reaver Cleaver (valor de
/// mana 4) e o gatilho não disparou. O modo 1 causa 4 de dano.
#[test]
fn tetsuo_equipped_attack_trigger_deals_equipment_mana_value() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tetsuo = scenario
        .add_creature_from_oracle(P0, "Tetsuo", 3, 3, TETSUO)
        .id();
    let cleaver = scenario.add_creature(P0, "Reaver Cleaver", 0, 1).id();
    let loose = scenario.add_creature(P0, "Loose Sword", 0, 1).id();
    let blocker = scenario.add_creature(P1, "Wall", 0, 7).id();
    let mut runner = scenario.build();
    make_equipment(&mut runner, cleaver, tetsuo, 4);
    // Equipamento solto (não anexado) de valor maior não conta.
    make_loose_equipment(&mut runner, loose, 6);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(tetsuo, AttackTarget::Player(P1))])
        .expect("atacar com Tetsuo equipado");
    let mut chose_mode = false;
    for _ in 0..30 {
        match &runner.state().waiting_for {
            WaitingFor::AbilityModeChoice { .. } => {
                runner
                    .act(GameAction::SelectModes { indices: vec![0] })
                    .expect("modo de dano");
                chose_mode = true;
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(blocker)),
                    })
                    .expect("alvo: a muralha");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(chose_mode, "o gatilho do Tetsuo equipado pede o modo");
    let wall = &runner.state().objects[&blocker];
    assert_eq!(
        wall.damage_marked, 4,
        "4 = valor de mana do Equipamento anexado"
    );
}

/// Sem Equipamento anexado o gatilho não dispara (condição de "if").
#[test]
fn tetsuo_unequipped_attack_does_not_trigger() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tetsuo = scenario
        .add_creature_from_oracle(P0, "Tetsuo", 3, 3, TETSUO)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(tetsuo, AttackTarget::Player(P1))])
        .expect("atacar");
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::AbilityModeChoice { .. }
        ),
        "sem Equipamento, nada de modo"
    );
    assert!(runner.state().stack.is_empty());
}

const HAZEZON: &str = "You may play Desert lands from your graveyard.\nWhenever a Desert you control enters, create two 1/1 red, green, and white Sand Warrior creature tokens.";

/// Hazezon, Shaper of Sand: as fichas são vermelhas, verdes e brancas.
/// Relato: Knight of New Alara não contava as cores da ficha (a lista de
/// cores com vírgula virava parte do nome).
#[test]
fn hazezon_sand_warriors_are_three_colors() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Hazezon", 3, 3, HAZEZON);
    let desert = scenario
        .add_land_to_hand(P0, "Desert")
        .with_subtypes(vec!["Desert"])
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::PlayLand {
            object_id: desert,
            card_id: runner.state().objects[&desert].card_id,
        })
        .expect("baixar o Deserto");
    runner.advance_until_stack_empty();
    let warriors: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.is_token && o.card_types.subtypes.iter().any(|s| s == "Warrior"))
        .collect();
    assert_eq!(warriors.len(), 2, "duas fichas");
    for w in warriors {
        assert_eq!(w.name, "Sand Warrior");
        let mut colors = w.color.clone();
        colors.sort();
        let mut want = vec![ManaColor::Red, ManaColor::Green, ManaColor::White];
        want.sort();
        assert_eq!(colors, want);
    }
}
