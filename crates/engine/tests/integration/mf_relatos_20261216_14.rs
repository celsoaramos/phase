//! Relatos da mesa de 16/12/2026 (rodada das 14h UTC).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::zones::create_object;
use engine::types::actions::GameAction;
use engine::types::game_state::{ExileLink, ExileLinkKind};
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const GODSEND: &str = "Equipped creature gets +3/+3.\n\
Whenever equipped creature blocks or becomes blocked by one or more creatures, you may exile one of those creatures.\n\
Your opponents can't cast spells with the same name as a card exiled with Godsend.\n\
Equip {3}";

fn castable(runner: &GameRunner, id: ObjectId) -> bool {
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == id))
}

/// Godsend: "Your opponents can't cast spells with the same name as a card
/// exiled with Godsend." Com nada exilado o oponente conjura tudo; com uma
/// carta exilada, só a de mesmo nome é proibida (CR 101.2 + CR 201.2). O
/// relato: a Godsend do robô, sem exílio nenhum, travou a mão do jogador.
#[test]
fn godsend_only_prohibits_names_it_exiled() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let godsend = scenario
        .add_artifact_from_oracle(P1, "Godsend", GODSEND)
        .id();
    let divination = scenario
        .add_spell_to_hand_from_oracle(P0, "Divination", false, "Draw two cards.")
        .id();
    let opt = scenario
        .add_spell_to_hand_from_oracle(P0, "Opt", true, "Draw a card.")
        .id();
    let mut runner = scenario.build();

    assert!(
        castable(&runner, divination),
        "nada exilado: Divination sai"
    );
    assert!(castable(&runner, opt), "nada exilado: Opt sai");

    let state = runner.state_mut();
    let card_id = CardId(state.next_object_id);
    let exiled = create_object(state, card_id, P0, "Divination".to_string(), Zone::Exile);
    state.exile_links.push(ExileLink {
        exiled_id: exiled,
        source_id: godsend,
        kind: ExileLinkKind::TrackedBySource,
        supplier: None,
    });

    assert!(
        !castable(&runner, divination),
        "Divination exilada com a Godsend: a de mesmo nome não sai"
    );
    assert!(castable(&runner, opt), "Opt tem outro nome: sai");
}

/// O dono da Godsend não é afetado ("your opponents").
#[test]
fn godsend_does_not_restrict_its_controller() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Godsend", GODSEND);
    let opt = scenario
        .add_spell_to_hand_from_oracle(P0, "Opt", true, "Draw a card.")
        .id();
    let runner = scenario.build();
    assert!(castable(&runner, opt));
}

fn green(n: usize, src: ObjectId) -> Vec<engine::types::mana::ManaUnit> {
    use engine::types::mana::{ManaType, ManaUnit};
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Green, src, false, vec![]))
        .collect()
}

/// Bello, Bard of the Brambles: "During your turn, each non-Equipment artifact
/// and non-Aura enchantment you control with mana value 4 or greater is a 4/4
/// Elemental creature…". Walk-In Closet ({2}{G}) sozinha tem valor 3; com
/// Forgotten Cellar ({3}{G}{G}) destrancada a Room vale 8 (CR 709.5: no campo
/// a Room soma as portas destrancadas) e vira 4/4. Relato de 16/12/2026.
#[test]
fn bello_animates_room_after_second_door_unlocks() {
    use engine::game::game_object::RoomDoor;
    use engine::game::scenario_db::GameScenarioDbExt;
    use engine::types::card_type::CoreType;

    let Some(db) = crate::support::shared_card_db() else {
        return;
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_real_card(P0, "Bello, Bard of the Brambles", Zone::Battlefield, db);
    let room = scenario.add_real_card(P0, "Walk-In Closet", Zone::Hand, db);
    scenario.with_mana_pool(P0, green(3, room));
    let mut runner = scenario.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);
    runner.cast(room).modal_back_face(false).resolve();

    let is_creature = |runner: &GameRunner| {
        runner.state().objects[&room]
            .card_types
            .core_types
            .contains(&CoreType::Creature)
    };
    assert_eq!(runner.state().objects[&room].zone, Zone::Battlefield);
    assert!(
        !is_creature(&runner),
        "só Walk-In Closet: valor 3, não anima"
    );

    runner.state_mut().players[0].mana_pool.clear();
    let pool = green(5, room);
    for unit in pool {
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    runner
        .act(GameAction::UnlockRoomDoor {
            object_id: room,
            door: RoomDoor::Right,
        })
        .expect("destrancar Forgotten Cellar");
    for _ in 0..16 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    let obj = &runner.state().objects[&room];
    assert!(
        obj.room_unlocks
            .map(|u| u.left_unlocked && u.right_unlocked)
            == Some(true),
        "premissa: as duas portas destrancadas"
    );
    assert!(
        is_creature(&runner),
        "as duas portas destrancadas: valor 8, Bello faz dela uma 4/4"
    );
}

/// Staff Room: "Whenever a creature you control deals combat damage to a
/// player, turn that creature face up or put a +1/+1 counter on it." "That
/// creature" é quem causou o dano (CR 603.2); o ramo de virar para cima
/// apontava para um alvo que o gatilho não tem e não fazia nada.
#[test]
fn staff_room_turn_face_up_branch_names_the_damage_dealer() {
    let text = "Whenever a creature you control deals combat damage to a player, turn that creature face up or put a +1/+1 counter on it.";
    let parsed = engine::parser::parse_oracle_text(
        text,
        "Staff Room",
        &[],
        &["Enchantment".to_string()],
        &["Room".to_string()],
    );
    let trigger = parsed.triggers.first().expect("um gatilho");
    let json = serde_json::to_string(&trigger.execute).unwrap();
    assert!(
        json.contains(r#""type":"TurnFaceUp","target":{"type":"TriggeringSource"}"#),
        "virar para cima mira quem causou o dano: {json}"
    );
}

/// Tragic Slip: morbid conta ficha que morreu (CR 700.4 + CR 111.7: a ficha vai
/// ao cemitério antes de deixar de existir). Jogada marcada de 16/12/2026.
#[test]
fn tragic_slip_morbid_counts_a_dead_token() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let token = scenario.add_creature(P0, "Saproling", 1, 1).id();
    let atarka = scenario.add_creature(P1, "Atarka", 6, 4).id();
    let slip = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Tragic Slip",
            true,
            "Target creature gets -1/-1 until end of turn.\nMorbid — That creature gets -13/-13 until end of turn instead if a creature died this turn.",
        )
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    runner
        .state_mut()
        .objects
        .get_mut(&token)
        .unwrap()
        .damage_marked = 5;
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    assert!(!runner
        .state()
        .objects
        .get(&token)
        .is_some_and(|o| o.zone == Zone::Battlefield));
    runner.cast(slip).target_object(atarka).resolve();
    assert_ne!(
        runner.state().objects.get(&atarka).map(|o| o.zone),
        Some(Zone::Battlefield),
        "morbid: -13/-13 mata a Atarka"
    );
}

/// Rite of Replication ({2}{U}{U}, kicker {5}): com 5 Ilhas e Caged Sun (azul)
/// há 10 manas — o reforço tem de ser oferecido. Relato de 16/12/2026: "não
/// consegui pagar o custo adicional".
fn rite_kicker_offered(islands: usize, caged_sun: bool) -> bool {
    use engine::game::scenario_db::GameScenarioDbExt;
    use engine::types::ability::ChosenAttribute;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::ManaColor;

    let db = crate::support::shared_card_db().expect("fixture");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..islands {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    let sun = caged_sun.then(|| scenario.add_real_card(P0, "Caged Sun", Zone::Battlefield, db));
    scenario.add_creature(P0, "Bear", 2, 2);
    let rite = scenario.add_real_card(P0, "Rite of Replication", Zone::Hand, db);
    let mut runner = scenario.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);
    if let Some(sun) = sun {
        runner
            .state_mut()
            .objects
            .get_mut(&sun)
            .unwrap()
            .chosen_attributes
            .push(ChosenAttribute::Color(ManaColor::Blue));
    }
    let card_id = runner.state().objects[&rite].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: rite,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjurar");
    for _ in 0..4 {
        match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => return true,
            WaitingFor::TargetSelection { .. } => {
                runner.choose_first_legal_target().expect("alvo");
            }
            _ => return false,
        }
    }
    false
}

#[test]
fn rite_of_replication_kicker_offered_with_nine_islands() {
    if crate::support::shared_card_db().is_none() {
        return;
    }
    assert!(rite_kicker_offered(9, false));
}

#[test]
fn rite_of_replication_kicker_offered_with_caged_sun_mana() {
    if crate::support::shared_card_db().is_none() {
        return;
    }
    assert!(
        rite_kicker_offered(5, true),
        "5 Ilhas + Caged Sun = 10 manas"
    );
}
