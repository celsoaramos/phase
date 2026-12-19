//! Cobertura do motor, bloco mec5 (sessão manual de 19/12/2026): cartas que
//! ficaram bloqueadas nos blocos anteriores. Cada correção tem um teste que
//! joga a carta e um caso de controle. As rolagens usam o RNG semeado do jogo
//! e as expectativas são lidas dos eventos `DieRolled` / `DieRollIgnored`.
#![allow(dead_code, unused_imports)]

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

/// Responde os prompts com a primeira ação legal e passa a prioridade até a
/// pilha esvaziar.
fn drive(runner: &mut GameRunner) -> Vec<GameEvent> {
    let mut events = Vec::new();
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            let result = runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            events.extend(result.events);
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.first().cloned() else {
            break;
        };
        let result = runner.act(action).expect("responde o prompt");
        events.extend(result.events);
    }
    events
}

fn clear_sickness(runner: &mut GameRunner, id: ObjectId) {
    let turn = runner.state().turn_number;
    let obj = runner.state_mut().objects.get_mut(&id).unwrap();
    obj.summoning_sick = false;
    obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

// ---------------------------------------------------------------------------
// Iron Mastiff: "roll a d20 for each player being attacked and ignore all but
// the highest roll" (CR 706.6) seguido da tabela de resultados (CR 706.2).
// ---------------------------------------------------------------------------

const IRON_MASTIFF: &str = "Whenever this creature attacks, roll a d20 for each player being attacked and ignore all but the highest roll.\n1—9 | This creature deals damage equal to its power to you.\n10—19 | This creature deals damage equal to its power to defending player.\n20 | This creature deals damage equal to its power to each opponent.";

struct MastiffAttack {
    kept: Vec<u8>,
    ignored: Vec<u8>,
    life: Vec<i32>,
}

/// Iron Mastiff (4/4) ataca P1; com `players == 3`, outra criatura ataca P2,
/// então dois jogadores estão sendo atacados.
fn mastiff_attack(players: u8, seed: u64) -> MastiffAttack {
    let mut s = GameScenario::new_n_player(players, 7);
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    if players == 3 {
        s.with_library_top(P2, &["Swamp", "Swamp"]);
    }
    let mastiff = s
        .add_creature_from_oracle(P0, "Iron Mastiff", 4, 4, IRON_MASTIFF)
        .id();
    let other = s.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let mut runner = s.build();
    clear_sickness(&mut runner, mastiff);
    clear_sickness(&mut runner, other);
    runner.advance_to_combat();
    let mut attacks = vec![(mastiff, AttackTarget::Player(P1))];
    if players == 3 {
        attacks.push((other, AttackTarget::Player(P2)));
    }
    runner.state_mut().rng = GameRng::seed_from_u64(seed);
    runner
        .declare_attackers(&attacks)
        .expect("declara os ataques");
    let events = drive(&mut runner);
    let kept = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DieRolled {
                sides: 20,
                result: Some(r),
                ..
            } => Some(*r),
            _ => None,
        })
        .collect();
    let ignored = events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DieRollIgnored {
                sides: 20, result, ..
            } => Some(*result),
            _ => None,
        })
        .collect();
    let life = (0..players).map(|p| life(&runner, PlayerId(p))).collect();
    MastiffAttack {
        kept,
        ignored,
        life,
    }
}

/// A vida esperada de cada jogador pela tabela, dado o resultado mantido.
fn expected_life(players: u8, kept: u8) -> Vec<i32> {
    let mut life = vec![20; players as usize];
    match kept {
        1..=9 => life[0] -= 4,
        10..=19 => life[1] -= 4,
        _ => life.iter_mut().skip(1).for_each(|l| *l -= 4),
    }
    life
}

/// CR 706.6: atacando dois jogadores, o Mastiff rola dois d20 e só a maior
/// rolagem fica; a tabela aplica esse resultado.
#[test]
fn iron_mastiff_keeps_only_the_highest_of_one_d20_per_attacked_player() {
    let mut low_and_high = false;
    for seed in 0..30 {
        let attack = mastiff_attack(3, seed);
        assert_eq!(attack.kept.len(), 1, "semente {seed}: um resultado mantido");
        assert_eq!(
            attack.ignored.len(),
            1,
            "semente {seed}: uma rolagem ignorada"
        );
        assert!(
            attack.ignored[0] <= attack.kept[0],
            "semente {seed}: a ignorada ({}) não passa da mantida ({})",
            attack.ignored[0],
            attack.kept[0]
        );
        assert_eq!(
            attack.life,
            expected_life(3, attack.kept[0]),
            "semente {seed}: tabela aplicada ao resultado {}",
            attack.kept[0]
        );
        if (1..=9).contains(&attack.kept[0]) || (10..=19).contains(&attack.kept[0]) {
            low_and_high = true;
        }
    }
    assert!(low_and_high, "alguma semente cai na tabela de 1 a 19");
}

/// Controle: atacando um só jogador, rola um d20 e nada é ignorado.
#[test]
fn iron_mastiff_rolls_a_single_d20_against_one_player() {
    let mut bands = [false; 2];
    for seed in 0..30 {
        let attack = mastiff_attack(2, seed);
        assert_eq!(attack.kept.len(), 1, "semente {seed}: um d20 rolado");
        assert!(attack.ignored.is_empty(), "semente {seed}: nada ignorado");
        assert_eq!(
            attack.life,
            expected_life(2, attack.kept[0]),
            "semente {seed}: tabela aplicada ao resultado {}",
            attack.kept[0]
        );
        bands[usize::from(attack.kept[0] >= 10)] = true;
    }
    assert!(bands[0] && bands[1], "as duas faixas da tabela aparecem");
}
