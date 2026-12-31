//! Relatos da mesa de 30/12/2026 (rodada das 00h UTC de 31/12).

use engine::ai_support::legal_actions;
use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const OBLIVION_SOWER: &str = "When you cast this spell, target opponent exiles the top four cards of their library, then you may put any number of land cards that player owns from exile onto the battlefield under your control.";
const CLOUDSTEEL_KIRIN: &str = "Flying\nEquipped creature has flying and \"You can't lose the game and your opponents can't win the game.\"\nReconfigure {5} ({5}: Attach to target creature you control; or unattach from a creature. Reconfigure only as a sorcery. While attached, this isn't a creature.)";
const BATTLEHORNS: &str = "Equipped creature has trample and can't be blocked by more than one creature.\nEquip {1} ({1}: Attach to target creature you control. Equip only as a sorcery.)";

fn library(scenario: &mut GameScenario) {
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
}

fn give(runner: &mut GameRunner, player: PlayerId, color: ManaType, amount: usize) {
    for _ in 0..amount {
        let _ = runner
            .state_mut()
            .add_mana_to_pool(player, ManaUnit::new(color, ObjectId(0), false, vec![]));
    }
}

/// Ataca com `attacker` e passa até o dano de combate deixar algo na tela ou acabar.
fn hit(runner: &mut GameRunner, attacker: ObjectId) {
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().phase == Phase::PostCombatMain => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            _ => return,
        };
        runner.act(action).expect("combat goes on");
    }
}

/// Relato 4439802b: a Oblivion Sower trazia Kytheon, Loran e Pearl Medallion junto do terreno.
fn sower_board() -> (GameRunner, Vec<ObjectId>, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    library(&mut scenario);
    let old_land = scenario.add_land_to_exile(P1, "Old Plains").id();
    let my_land = scenario.add_land_to_exile(P0, "My Plains").id();
    let mut top = vec![
        scenario
            .add_creature_to_library_top(P1, "Kytheon", 2, 1)
            .id(),
        scenario.add_land_to_library_top(P1, "Plains").id(),
        scenario.add_creature_to_library_top(P1, "Loran", 2, 1).id(),
        scenario.add_land_to_library_top(P1, "War Room").id(),
    ];
    top.push(old_land);
    let sower = scenario
        .add_creature_to_hand_from_oracle(P0, "Oblivion Sower", 5, 8, OBLIVION_SOWER)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, ManaType::Colorless, 6);
    let card_id = runner.state().objects[&sower].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: sower,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    (runner, top, my_land)
}

#[test]
fn oblivion_sower_offers_only_that_players_lands() {
    let (mut runner, top, my_land) = sower_board();
    let mut offered = None;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                offered = Some(cards.clone());
                GameAction::SelectCards {
                    cards: vec![top[1], top[4]],
                }
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    let mut offered = offered.expect("a choice of lands");
    offered.sort();
    let mut lands = vec![top[1], top[3], top[4]];
    lands.sort();
    assert_eq!(offered, lands);
    let object = |id: ObjectId| &runner.state().objects[&id];
    for id in [top[1], top[4]] {
        assert_eq!(object(id).zone, Zone::Battlefield);
        assert_eq!(object(id).controller, P0);
    }
    for id in [top[0], top[2], top[3], my_land] {
        assert_eq!(object(id).zone, Zone::Exile);
    }
}

fn kirin_board(attached: bool, host_owner: PlayerId) -> GameRunner {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    library(&mut scenario);
    let host = scenario.add_creature(host_owner, "Host", 2, 2).id();
    let kirin = scenario
        .add_creature_from_oracle(P0, "Cloudsteel Kirin", 3, 2, CLOUDSTEEL_KIRIN)
        .as_artifact_creature()
        .with_subtypes(vec!["Equipment", "Kirin"])
        .id();
    let mut runner = scenario.build();
    if attached {
        attach_to(runner.state_mut(), kirin, host);
        engine::game::layers::evaluate_layers(runner.state_mut());
    }
    runner
}

fn over_after_life(mut runner: GameRunner, player: PlayerId) -> Option<Option<PlayerId>> {
    runner.state_mut().players[player.0 as usize].life = -27;
    runner.act(GameAction::PassPriority).expect("pass");
    match runner.state().waiting_for {
        WaitingFor::GameOver { winner } => Some(winner),
        _ => None,
    }
}

/// Relato 0666a044: com a Cloudsteel Kirin em campo o oponente ficava a -27 e a partida seguia.
/// A frase é da criatura equipada, e "você" é quem controla essa criatura (CR 109.5, CR 301.5f).
#[test]
fn cloudsteel_kirin_protects_only_the_equipped_creatures_controller() {
    // Solta: não protege ninguém.
    assert_eq!(over_after_life(kirin_board(false, P0), P1), Some(Some(P0)));
    assert_eq!(over_after_life(kirin_board(false, P0), P0), Some(Some(P1)));
    // Equipada numa criatura minha: eu não perco, o oponente perde.
    assert_eq!(over_after_life(kirin_board(true, P0), P1), Some(Some(P0)));
    assert_eq!(over_after_life(kirin_board(true, P0), P0), None);
    // Equipada numa criatura do oponente, quem não perde é ele.
    assert_eq!(over_after_life(kirin_board(true, P1), P1), None);
    assert_eq!(over_after_life(kirin_board(true, P1), P0), Some(Some(P1)));
}

/// Relato 058684ab: o equipamento continua anexado depois do ataque e do fim do turno, tanto por
/// equipar quanto por reconfigurar (CR 301.5c, CR 702.151a).
fn stays_attached(name: &str, oracle: &str, reconfigure: bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    library(&mut scenario);
    let host = scenario.add_creature(P0, "Samurai", 3, 3).id();
    let equipment = if reconfigure {
        scenario
            .add_creature_from_oracle(P0, name, 3, 2, oracle)
            .as_artifact_creature()
            .with_subtypes(vec!["Equipment", "Kirin"])
            .id()
    } else {
        scenario
            .add_artifact_from_oracle(P0, name, oracle)
            .with_subtypes(vec!["Equipment"])
            .id()
    };
    let mut runner = scenario.build();
    give(&mut runner, P0, ManaType::White, 5);
    runner.activate(equipment, 0).target_object(host).resolve();
    let attached = |runner: &GameRunner| runner.state().objects[&equipment].attached_to.is_some();
    assert!(attached(&runner), "{name}");
    hit(&mut runner, host);
    assert!(attached(&runner), "{name}: after combat");
    for _ in 0..200 {
        if runner.state().active_player == P0
            && runner.state().turn_number > 1
            && runner.state().phase == Phase::PreCombatMain
        {
            return;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            _ => legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("answer"),
        };
        runner.act(action).expect("legal");
        assert!(
            attached(&runner),
            "{name}: turn {} {:?}",
            runner.state().turn_number,
            runner.state().phase
        );
    }
    panic!("the next turn never came");
}

#[test]
fn equipment_stays_attached_after_combat_and_end_of_turn() {
    stays_attached("Vorrac Battlehorns", BATTLEHORNS, false);
}

#[test]
fn reconfigured_equipment_stays_attached_after_combat_and_end_of_turn() {
    stays_attached("Cloudsteel Kirin", CLOUDSTEEL_KIRIN, true);
}
