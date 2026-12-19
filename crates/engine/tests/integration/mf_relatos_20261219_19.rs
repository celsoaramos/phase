//! Relatos da mesa de 19/12/2026 (rodada das 19h UTC).

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::object_data::AttachTarget;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const GALEA: &str = "Vigilance\nYou may look at the top card of your library any time.\nYou may cast Aura and Equipment spells from the top of your library. When you cast an Equipment spell this way, it gains \"When this Equipment enters, attach it to target creature you control.\"";
const BASILISK_COLLAR: &str = "Equipped creature has deathtouch and lifelink.\nEquip {2}";

fn galea_and_collar_on_top() -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let galea = scenario
        .add_creature_from_oracle(P0, "Galea, Kindler of Hope", 4, 4, GALEA)
        .id();
    let collar = scenario
        .add_artifact_to_hand_from_oracle(P0, "Basilisk Collar", BASILISK_COLLAR)
        .with_subtypes(vec!["Equipment"])
        .with_mana_cost(ManaCost::generic(1))
        .id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        let player = state.players.iter_mut().find(|p| p.id == P0).unwrap();
        player.hand.retain(|id| *id != collar);
        player.library.retain(|id| *id != collar);
        player.library.push_front(collar);
        state.objects.get_mut(&collar).unwrap().zone = Zone::Library;
    }
    (runner, galea, collar)
}

/// Galea, Kindler of Hope: o Equipamento conjurado do topo do grimório ganha
/// "quando entra, anexe-o a uma criatura alvo que você controla" (CR 601.2i:
/// o gatilho de conjuração vê a mágica conjurada desta forma; CR 611.3d: a
/// habilidade dada à mágica continua no permanente). Relato: Basilisk Collar
/// conjurado do topo entrou solto e o jogador pagou o equipar.
#[test]
fn galea_equipment_cast_from_library_attaches_on_entry() {
    let (mut runner, galea, collar) = galea_and_collar_on_top();
    runner.cast(collar).resolve();
    runner.advance_until_stack_empty();
    let obj = &runner.state().objects[&collar];
    assert_eq!(obj.zone, Zone::Battlefield, "o Collar entrou");
    assert_eq!(
        obj.attached_to,
        Some(AttachTarget::Object(galea)),
        "o Collar se anexa à Galea sem pagar o equipar"
    );
}

const ELEMENTAL_TEACHINGS: &str = "Search your library for up to four land cards with different names and reveal them. An opponent chooses two of those cards. Put the chosen cards into your graveyard and the rest onto the battlefield tapped, then shuffle.";

/// Elemental Teachings: o oponente escolhe dois dos terrenos achados; esses vão
/// para o cemitério e só o resto entra no campo, virado (CR 608.2c). Relato: os
/// quatro terrenos entravam no campo, e depois da escolha os quatro ficavam.
#[test]
fn elemental_teachings_opponent_picks_two_for_the_graveyard() {
    use engine::game::scenario::P1;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let teachings = scenario
        .add_spell_to_hand_from_oracle(P0, "Elemental Teachings", true, ELEMENTAL_TEACHINGS)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let lands: Vec<ObjectId> = ["Plains", "Island", "Swamp", "Mountain"]
        .iter()
        .map(|n| scenario.add_land_to_library_top(P0, n).id())
        .collect();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = scenario.build();
    let _ = runner.cast(teachings).commit();
    runner.resolve_top();
    let WaitingFor::SearchChoice { player, .. } = runner.state().waiting_for.clone() else {
        panic!("busca esperada, veio {:?}", runner.state().waiting_for);
    };
    assert_eq!(player, P0);
    runner
        .act(GameAction::SelectCards {
            cards: lands.clone(),
        })
        .expect("os quatro terrenos");
    for l in &lands {
        assert_eq!(
            runner.state().objects[l].zone,
            Zone::Library,
            "nada sai do grimório antes da escolha do oponente"
        );
    }
    let WaitingFor::ChooseFromZoneChoice { player, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "escolha do oponente esperada, veio {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P1);
    let chosen = vec![lands[0], lands[1]];
    runner
        .act(GameAction::SelectCards {
            cards: chosen.clone(),
        })
        .expect("o oponente escolhe dois");
    runner.advance_until_stack_empty();
    for l in &lands {
        let o = &runner.state().objects[l];
        if chosen.contains(l) {
            assert_eq!(
                o.zone,
                Zone::Graveyard,
                "{} escolhido vai ao cemitério",
                o.name
            );
        } else {
            assert_eq!(o.zone, Zone::Battlefield, "{} entra no campo", o.name);
            assert!(o.tapped, "{} entra virado", o.name);
        }
    }
}

const KAMBAL: &str = "Whenever one or more tokens your opponents control enter, for each of them, create a tapped token that's a copy of it. This ability triggers only once each turn.\nWhenever one or more tokens you control enter, each opponent loses 1 life and you gain 1 life.";
const RAISE_THE_ALARM: &str = "Create two 1/1 white Soldier creature tokens.";

fn kambal_copies_after_opponent_creates_soldiers() -> usize {
    use engine::game::scenario::P1;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P1, "Kambal, Profiteering Mayor", 2, 2, KAMBAL);
    let alarm = scenario
        .add_spell_to_hand_from_oracle(P0, "Raise the Alarm", true, RAISE_THE_ALARM)
        .with_mana_cost(ManaCost::generic(1))
        .id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = scenario.build();
    runner.cast(alarm).resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(
        state
            .battlefield
            .iter()
            .filter(|id| state.objects[id].name == "Soldier" && state.objects[id].controller == P0)
            .count(),
        2,
        "P0 criou dois Soldiers"
    );
    state
        .battlefield
        .iter()
        .filter(|id| {
            let o = &state.objects[id];
            o.name == "Soldier" && o.controller == P1 && o.tapped
        })
        .count()
}

/// Kambal, Profiteering Mayor: "for each of them" cria UMA cópia virada para
/// CADA ficha do lote (CR 603.2c: o gatilho "one or more" vê o lote inteiro;
/// CR 707.2). Relato: o oponente criou três fichas de uma vez e o Kambal fez
/// uma cópia só.
#[test]
fn kambal_copies_each_token_of_the_batch() {
    assert_eq!(kambal_copies_after_opponent_creates_soldiers(), 2);
}
