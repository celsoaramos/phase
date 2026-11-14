//! Robô que segura permanente de motor na própria fase principal (MagicFinder, 08/12/2026).
//!
//! Medido em 3.611 partidas contra gente (doc `mesa-ia-estrategia-2026-10.md` §16): nas
//! rodadas 4–6 o robô termina o turno com mana e um permanente não-criatura conjurável na
//! mão (Lightning Greaves, Skullclamp, Herald's Horn, Phyrexian Arena…) em 1.203 turnos;
//! com o campo parelho, esses turnos vêm de partidas que ele vence 10 pontos a menos.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use phase_ai::choose_action;
use phase_ai::config::{create_config, AiDifficulty, Platform};
use rand::rngs::SmallRng;
use rand::SeedableRng;

fn cost(generic: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic,
    }
}

/// Turno 9 (pesos do meio do jogo), fase principal do P0, com dois corpos de cada lado.
fn board(phase: Phase, lands: usize) -> GameScenario {
    let mut s = GameScenario::new();
    s.at_phase(phase);
    for _ in 0..lands {
        s.add_basic_land(P0, ManaColor::Green);
    }
    for _ in 0..4 {
        s.add_basic_land(P1, ManaColor::Red);
    }
    s.add_creature(P0, "Grizzly Bears", 2, 2);
    s.add_creature(P0, "Elvish Warrior", 2, 3);
    s.add_creature(P1, "Hill Giant", 3, 3);
    s.add_creature(P1, "Gray Ogre", 2, 2);
    s
}

fn own_priority(runner: &mut GameRunner, phase: Phase) {
    let st = runner.state_mut();
    st.turn_number = 9;
    st.phase = phase;
    st.active_player = P0;
    st.priority_player = P0;
    st.waiting_for = WaitingFor::Priority { player: P0 };
}

fn choose(runner: &GameRunner) -> GameAction {
    let config = create_config(AiDifficulty::VeryHard, Platform::Wasm);
    let mut rng = SmallRng::seed_from_u64(7);
    choose_action(runner.state(), P0, &config, &mut rng).expect("ação")
}

fn casts(action: &GameAction, id: ObjectId) -> bool {
    matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id)
}

fn with_card(
    phase: Phase,
    lands: usize,
    add: impl FnOnce(&mut GameScenario) -> ObjectId,
) -> (GameRunner, ObjectId) {
    let mut s = board(phase, lands);
    let id = add(&mut s);
    let mut runner = s.build();
    own_priority(&mut runner, phase);
    (runner, id)
}

fn greaves(s: &mut GameScenario) -> ObjectId {
    s.add_artifact_to_hand_from_oracle(
        P0,
        "Lightning Greaves",
        "Equipped creature has haste and shroud.\nEquip {0}",
    )
    .with_subtypes(vec!["Equipment"])
    .with_mana_cost(cost(2))
    .id()
}

fn skullclamp(s: &mut GameScenario) -> ObjectId {
    s.add_artifact_to_hand_from_oracle(P0, "Skullclamp", "Equipped creature gets +1/-1.\nWhenever equipped creature dies, draw two cards.\nEquip {1}")
        .with_subtypes(vec!["Equipment"])
        .with_mana_cost(cost(1))
        .id()
}

fn arena(s: &mut GameScenario) -> ObjectId {
    s.add_spell_to_hand_from_oracle(
        P0,
        "Phyrexian Arena",
        false,
        "At the beginning of your upkeep, you draw a card and you lose 1 life.",
    )
    .as_enchantment()
    .with_mana_cost(cost(3))
    .id()
}

fn reducer(s: &mut GameScenario) -> ObjectId {
    s.add_artifact_to_hand_from_oracle(
        P0,
        "Cost Reducer",
        "Creature spells you cast cost {1} less to cast.",
    )
    .with_mana_cost(cost(3))
    .id()
}

#[test]
fn casts_engine_permanents_in_own_main_phase() {
    let mut misses = Vec::new();
    for phase in [Phase::PreCombatMain, Phase::PostCombatMain] {
        for (name, add) in [
            (
                "Lightning Greaves",
                greaves as fn(&mut GameScenario) -> ObjectId,
            ),
            ("Skullclamp", skullclamp),
            ("Phyrexian Arena", arena),
            ("redutor de custo", reducer),
        ] {
            let (runner, id) = with_card(phase, 4, add);
            let action = choose(&runner);
            if !casts(&action, id) {
                misses.push(format!("{phase:?}: {name} → {action:?}"));
            }
        }
    }
    assert!(
        misses.is_empty(),
        "deveria conjurar:\n{}",
        misses.join("\n")
    );
}

fn pass_is_kept(runner: &GameRunner) -> bool {
    let config = create_config(AiDifficulty::VeryHard, Platform::Wasm);
    phase_ai::score_candidates(runner.state(), P0, &config)
        .iter()
        .any(|(action, _)| matches!(action, GameAction::PassPriority))
}

#[test]
fn own_main_with_an_engine_permanent_drops_the_pass() {
    let (runner, _) = with_card(Phase::PostCombatMain, 4, greaves);
    assert!(
        !pass_is_kept(&runner),
        "passar com Greaves e mana sobrando sai das candidatas"
    );
}

#[test]
fn keeps_mana_up_for_an_instant_that_the_permanent_would_strand() {
    // 3 terrenos: Phyrexian Arena (3) deixaria a instantânea de 2 sem mana. Segurar a mana
    // continua sendo escolha da busca.
    let (runner, _) = with_card(Phase::PostCombatMain, 3, |s| {
        s.add_spell_to_hand_from_oracle(P0, "Counterspell", true, "Counter target spell.")
            .with_mana_cost(cost(2));
        arena(s)
    });
    assert!(pass_is_kept(&runner));
    // Com mana para os dois, a Arena sai.
    let (runner, _) = with_card(Phase::PostCombatMain, 5, |s| {
        s.add_spell_to_hand_from_oracle(P0, "Counterspell", true, "Counter target spell.")
            .with_mana_cost(cost(2));
        arena(s)
    });
    assert!(!pass_is_kept(&runner));
}

#[test]
fn second_copy_of_a_controlled_legendary_is_not_forced() {
    let (runner, _) = with_card(Phase::PostCombatMain, 4, |s| {
        s.add_artifact_from_oracle(
            P0,
            "Shadowspear",
            "Equipped creature gets +1/+1 and has trample and lifelink.\nEquip {2}",
        );
        s.add_artifact_to_hand_from_oracle(
            P0,
            "Shadowspear",
            "Equipped creature gets +1/+1 and has trample and lifelink.\nEquip {2}",
        )
        .as_legendary()
        .with_mana_cost(cost(1))
        .id()
    });
    // a cópia em campo também é lendária
    let mut runner = runner;
    let field: Vec<ObjectId> = runner.state().battlefield.iter().copied().collect();
    for id in field {
        let o = runner.state_mut().objects.get_mut(&id).unwrap();
        if o.name == "Shadowspear" {
            o.card_types
                .supertypes
                .push(engine::types::card_type::Supertype::Legendary);
        }
    }
    assert!(pass_is_kept(&runner));
}

#[test]
fn opponent_turn_is_untouched() {
    let (mut runner, _) = with_card(Phase::PostCombatMain, 4, greaves);
    let st = runner.state_mut();
    st.active_player = P1;
    assert!(pass_is_kept(&runner));
}
