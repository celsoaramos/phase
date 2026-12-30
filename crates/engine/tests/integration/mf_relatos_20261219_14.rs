//! Relatos da mesa de 19/12/2026 (rodada das 14h UTC).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use engine::game::combat::AttackTarget;

const DESERT_WARFARE: &str = "At the beginning of combat on your turn, if you control five or more Deserts, create that many 1/1 red, green, and white Sand Warrior creature tokens. They gain haste.";

fn sand_warriors_after_combat_begins(deserts: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Desert Warfare", DESERT_WARFARE);
    for i in 0..deserts {
        scenario
            .add_land(P0, &format!("Desert {i}"))
            .with_subtypes(vec!["Desert"]);
    }
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::BeginCombat);
    runner.advance_until_stack_empty();
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Sand Warrior")
        .count()
}

/// Desert Warfare: "that many" é o número de Desertos que o "if" contou
/// (CR 603.4). O gatilho de fase não tem quantidade de evento, e o "that many"
/// ficava ligado a ela: zero fichas com cinco Desertos. Relato: cinco Desertos
/// no começo do combate e nenhum Sand Warrior.
#[test]
fn desert_warfare_creates_one_token_per_desert() {
    assert_eq!(sand_warriors_after_combat_begins(5), 5, "cinco Desertos");
    assert_eq!(sand_warriors_after_combat_begins(6), 6, "seis Desertos");
}

/// Controle: abaixo de cinco o gatilho não faz nada.
#[test]
fn desert_warfare_needs_five_deserts() {
    assert_eq!(sand_warriors_after_combat_begins(4), 0);
}

const OZAI: &str = "Trample, firebending 4, haste\nIf you would lose unspent mana, that mana becomes red instead.\nOzai has flying and indestructible as long as you have six or more unspent mana.";
const BULK_UP: &str = "Double target creature's power until end of turn.";

/// Ozai, the Phoenix King: a mana do firebending (que some no fim do combate)
/// vira vermelha e fica (CR 500.5 + CR 614.1a), inclusive depois de gastar parte
/// dela numa mágica, até o turno seguinte. Relato: as manas vermelhas do
/// firebending sumiram.
#[test]
fn ozai_keeps_unspent_firebending_mana_into_the_next_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ozai = scenario
        .add_creature(P0, "Ozai, the Phoenix King", 4, 4)
        .from_oracle_text_with_keywords(&["trample", "firebending", "haste"], OZAI)
        .id();
    let bulk_up = scenario
        .add_spell_to_hand_from_oracle(P0, "Bulk Up", true, BULK_UP)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let mut runner = scenario.build();

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ozai, AttackTarget::Player(P1))])
        .expect("Ozai attacks");
    runner.advance_until_stack_empty();
    let pool = |r: &engine::game::scenario::GameRunner| {
        r.state().players[P0.0 as usize]
            .mana_pool
            .count_color(ManaType::Red)
    };
    assert_eq!(pool(&runner), 4, "firebending 4");

    runner.cast(bulk_up).target_object(ozai).resolve();
    assert_eq!(pool(&runner), 2, "Bulk Up paid from the pool");

    let advance = |r: &mut engine::game::scenario::GameRunner, phase: Phase| {
        for _ in 0..64 {
            if r.state().phase == phase {
                return;
            }
            let action = match r.state().waiting_for {
                WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                    assignments: vec![],
                },
                _ => GameAction::PassPriority,
            };
            r.act(action).expect("advance");
        }
        panic!("did not reach {phase:?}");
    };
    advance(&mut runner, Phase::PostCombatMain);
    assert_eq!(pool(&runner), 2, "after end of combat");
    advance(&mut runner, Phase::End);
    assert_eq!(pool(&runner), 2, "end step");
    advance(&mut runner, Phase::Upkeep);
    assert_eq!(runner.state().active_player, P1);
    assert_eq!(pool(&runner), 2, "opponent's upkeep");
}
