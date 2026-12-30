//! Relatos da mesa de 16/12/2026 (rodada das 19h UTC).

use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{Effect, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::triggers::TriggerMode;
use engine::types::zones::Zone;

fn zone(runner: &GameRunner, id: ObjectId) -> Option<Zone> {
    runner.state().objects.get(&id).map(|o| o.zone)
}

fn drain(runner: &mut GameRunner) {
    for _ in 0..24 {
        if runner.state().stack.is_empty() {
            break;
        }
        match runner.state().waiting_for {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
}

/// Hone (Dwalin, Weaponmaster; Sting, Bilbo's Sword): "Each hone counter on an
/// Equipment grants +1/+0 to equipped creature." Relato: Dwalin com 14
/// marcadores de hone nos Equipamentos causou só 5 de dano.
#[test]
fn hone_counters_on_equipment_pump_the_equipped_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dwalin = scenario.add_creature(P0, "Dwalin", 3, 3).id();
    let axe = scenario
        .add_creature(P0, "Axe", 0, 0)
        .as_artifact()
        .with_subtypes(vec!["Equipment"])
        .id();
    let loose = scenario
        .add_creature(P0, "Skateboard", 0, 0)
        .as_artifact()
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    attach_to(runner.state_mut(), axe, dwalin);
    let hone = CounterType::Generic("hone".to_string());
    for (id, n) in [(axe, 5), (loose, 4)] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .counters
            .insert(hone.clone(), n);
    }
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&dwalin];
    assert_eq!(obj.power, Some(8), "3 + 5 hone do Machado equipado");
    assert_eq!(obj.toughness, Some(3), "hone é +1/+0");
}

const WAND_OF_ORCUS: &str = "Whenever equipped creature attacks or blocks, it and Zombies you control gain deathtouch until end of turn.\nWhenever equipped creature deals combat damage to a player, create that many 2/2 black Zombie creature tokens.\nEquip {3}";

/// Wand of Orcus: "it and Zombies you control gain deathtouch until end of
/// turn" — a criatura equipada E os Zumbis ganham toque mortífero (CR 611.2c).
#[test]
fn wand_of_orcus_grants_deathtouch_to_bearer_and_zombies() {
    use engine::game::game_object::AttachTarget;
    use engine::types::card_type::CoreType;
    use engine::types::keywords::Keyword;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Wandbearer", 2, 2).id();
    let zombie = scenario
        .add_creature(P0, "Shambler", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let bear = scenario
        .add_creature(P0, "Grizzly Bears", 2, 2)
        .with_subtypes(vec!["Bear"])
        .id();
    let foe_zombie = scenario
        .add_creature(P1, "Enemy Zombie", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let wand = scenario
        .add_creature_from_oracle(P0, "Wand of Orcus", 0, 1, WAND_OF_ORCUS)
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&wand).unwrap();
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
        .push(wand);
    evaluate_layers(runner.state_mut());

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(host, AttackTarget::Player(P1))])
        .expect("atacar com a criatura equipada");
    runner.advance_until_stack_empty();
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());

    let has = |r: &GameRunner, id| {
        r.state().objects[&id]
            .keywords
            .contains(&Keyword::Deathtouch)
    };
    assert!(
        has(&runner, host),
        "a criatura equipada ganha toque mortífero"
    );
    assert!(
        has(&runner, zombie),
        "Zumbi que você controla ganha toque mortífero"
    );
    assert!(!has(&runner, bear), "Urso não é Zumbi");
    assert!(!has(&runner, foe_zombie), "Zumbi do oponente não");
}

const ATHREOS: &str = "Indestructible\nAs long as your devotion to white and black is less than seven, Athreos isn't a creature.\nAt the beginning of your end step, put a coin counter on another target creature.\nWhenever a creature with a coin counter on it dies or is put into exile, return that card to the battlefield under your control.";

/// Athreos, Shroud-Veiled: a perna "or is put into exile" virava gatilho de
/// marcador colocado, e a criatura com moeda exilada nunca voltava.
#[test]
fn athreos_exiled_coin_creature_returns() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Athreos, Shroud-Veiled", 4, 7, ATHREOS);
    let victim = scenario.add_creature(P1, "Realm-Cloaked Giant", 7, 7).id();
    let exile = scenario
        .add_spell_to_hand_from_oracle(P0, "Path of Exile", true, "Exile target creature.")
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&victim)
        .unwrap()
        .counters
        .insert(CounterType::Generic("coin".to_string()), 1);
    let athreos = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Athreos, Shroud-Veiled")
        .unwrap();
    let modes: Vec<TriggerMode> = runner.state().objects[&athreos]
        .trigger_definitions
        .iter_unchecked()
        .map(|e| e.definition.mode.clone())
        .collect();
    assert!(
        !modes.contains(&TriggerMode::CounterAdded),
        "nenhuma perna é gatilho de marcador: {modes:?}"
    );

    runner.cast(exile).target_object(victim).resolve();
    drain(&mut runner);
    let back = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Realm-Cloaked Giant");
    let back = back.expect("o Gigante volta ao campo");
    assert_eq!(
        runner.state().objects[&back].controller,
        P0,
        "sob o controle do dono de Athreos"
    );
}

/// Athreos: a perna da morte segue funcionando.
#[test]
fn athreos_dying_coin_creature_returns() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Athreos, Shroud-Veiled", 4, 7, ATHREOS);
    let victim = scenario.add_creature(P1, "Giant", 2, 2).id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Murder", false, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&victim)
        .unwrap()
        .counters
        .insert(CounterType::Generic("coin".to_string()), 1);
    runner.cast(kill).target_object(victim).resolve();
    drain(&mut runner);
    let back = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Giant");
    assert!(back.is_some(), "o Gigante volta ao campo");
}

/// Profane Procession: "Exile target creature. Then if there are three or more
/// cards exiled with Profane Procession, transform it." — "it" é a Procissão,
/// não a criatura exilada.
#[test]
fn profane_procession_transforms_itself() {
    let parsed = engine::parser::parse_oracle_text(
        "{3}{W}{B}: Exile target creature. Then if there are three or more cards exiled with Profane Procession, transform it.",
        "Profane Procession",
        &[],
        &["Enchantment".to_string()],
        &[],
    );
    let ability = parsed.abilities.first().expect("uma habilidade ativada");
    let sub = ability
        .sub_ability
        .as_ref()
        .expect("transformar vem encadeado");
    assert!(
        matches!(
            &*sub.effect,
            Effect::Transform {
                target: TargetFilter::SelfRef,
                ..
            }
        ),
        "transforma a própria Procissão: {:?}",
        sub.effect
    );
}

const ANGEL: &str = "Flying\nWhen this creature enters, you may exile up to three other target creatures from the battlefield and/or creature cards from graveyards.\nWhen this creature leaves the battlefield, return the exiled cards to their owners' hands.";

/// Angel of Serenity: ao sair do campo, as cartas exiladas voltam às mãos dos
/// donos. Relato: o Anjo foi exilado e Sun Titan, Syr Konrad e Loyal Warhound
/// ficaram no exílio.
#[test]
fn angel_of_serenity_returns_exiled_cards_when_it_leaves() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P0, "Sun Titan", 6, 6).id();
    let b = scenario.add_creature(P0, "Loyal Warhound", 3, 3).id();
    let angel = scenario
        .add_creature_to_hand_from_oracle(P1, "Angel of Serenity", 5, 6, ANGEL)
        .id();
    let removal = scenario
        .add_spell_to_hand_from_oracle(P0, "Swords", true, "Exile target creature.")
        .id();
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let card_id = runner.state().objects[&angel].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: angel,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("conjurar o Anjo");
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("aceita");
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![
                            engine::types::ability::TargetRef::Object(a),
                            engine::types::ability::TargetRef::Object(b),
                        ],
                    })
                    .expect("alvos");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert_eq!(
        zone(&runner, a),
        Some(Zone::Exile),
        "premissa: Titan exilado"
    );
    assert_eq!(
        zone(&runner, b),
        Some(Zone::Exile),
        "premissa: Warhound exilado"
    );

    runner.state_mut().active_player = P0;
    runner.state_mut().priority_player = P0;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    runner.cast(removal).target_object(angel).resolve();
    drain(&mut runner);
    assert_eq!(
        zone(&runner, a),
        Some(Zone::Hand),
        "Sun Titan volta à mão do dono"
    );
    assert_eq!(
        zone(&runner, b),
        Some(Zone::Hand),
        "Warhound volta à mão do dono"
    );
}

const SHAY: &str = "{1}: Permanents your opponents control lose hexproof, indestructible, protection, shroud, and ward until end of turn.\nWhenever a creature an opponent controls becomes the target of a spell or ability you control, put a bounty counter on that creature.\nWhenever a creature with a bounty counter on it dies, put two +1/+1 counters on Shay Cormac.";

/// Shay Cormac: criatura do oponente que vira alvo de mágica sua ganha um
/// marcador de recompensa.
#[test]
fn shay_cormac_puts_bounty_on_targeted_opponent_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Shay Cormac", 3, 3, SHAY);
    let foe = scenario.add_creature(P1, "Knight", 2, 2).id();
    let pump = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Shrink",
            true,
            "Target creature gets -1/-0 until end of turn.",
        )
        .id();
    let mut runner = scenario.build();
    runner.cast(pump).target_object(foe).resolve();
    drain(&mut runner);
    let bounty = runner.state().objects[&foe]
        .counters
        .get(&CounterType::Generic("bounty".to_string()))
        .copied()
        .unwrap_or(0);
    assert_eq!(bounty, 1, "um marcador de recompensa");
}

const DANCERS: &str = "Flying\nWhen this creature enters, return an enchantment card from your graveyard to your hand or unlock a locked door of a Room you control.\nEerie — Whenever an enchantment you control enters and whenever you fully unlock a Room, create a 3/1 white Spirit creature token with flying.";

/// Ghostly Dancers: o ramo "unlock a locked door of a Room you control" não
/// tem alvo — a Room é escolhida na resolução. Relato: escolheu destrancar e
/// nada aconteceu.
#[test]
fn ghostly_dancers_unlocks_the_door_of_a_room() {
    use engine::game::scenario_db::GameScenarioDbExt;
    use engine::types::mana::{ManaType, ManaUnit};

    let Some(db) = crate::support::shared_card_db() else {
        return;
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let room = scenario.add_real_card(P0, "Walk-In Closet", Zone::Hand, db);
    let dancers = scenario
        .add_creature_to_hand_from_oracle(P0, "Ghostly Dancers", 2, 5, DANCERS)
        .id();
    scenario.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Green, room, false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);
    runner.cast(room).modal_back_face(false).resolve();
    drain(&mut runner);
    assert_eq!(zone(&runner, room), Some(Zone::Battlefield));
    let unlocks = |r: &GameRunner| r.state().objects[&room].room_unlocks;
    assert!(
        unlocks(&runner).is_some_and(|u| !u.right_unlocked),
        "premissa: a porta da direita trancada"
    );

    runner.cast(dancers).resolve();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ChooseOneOfBranch { .. } => {
                runner
                    .act(GameAction::ChooseBranch { index: 1 })
                    .expect("destrancar");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    assert!(
        unlocks(&runner).is_some_and(|u| u.left_unlocked && u.right_unlocked),
        "as duas portas destrancadas: {:?} / {:?}",
        unlocks(&runner),
        runner.state().waiting_for
    );
}
