//! Cobertura do motor, bloco mec4 (sessão manual de 19/12/2026): cartas de
//! dado que ficaram bloqueadas no bloco anterior. Cada correção tem um teste
//! que joga a carta e um caso de controle. As rolagens usam o RNG semeado do
//! jogo e as expectativas são lidas dos eventos `DieRolled`.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::GameRng;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn give_mana(runner: &mut GameRunner, player: PlayerId, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// Responde os prompts com `pick` (ou a primeira ação legal) e passa a
/// prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) -> Vec<GameEvent> {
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
            if std::env::var("MF_DEBUG").is_ok() {
                println!("PASS EVENTS {:?}", result.events);
            }
            events.extend(result.events);
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}\nACTIONS {actions:?}");
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        let result = runner.act(action).expect("responde o prompt");
        if std::env::var("MF_DEBUG").is_ok() {
            println!("EVENTS {:?}", result.events);
        }
        events.extend(result.events);
    }
    events
}

// ---------------------------------------------------------------------------
// Dados: a lista de resultados da rolagem (CR 706.4), lida por "para cada
// resultado diferente", "para cada resultado par/de N" e "se você rolou
// dobrado / N exatamente M vezes".
// ---------------------------------------------------------------------------

use engine::types::ability::Effect;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Os resultados de d6 rolados, na ordem, lidos dos eventos.
fn d6_results(events: &[GameEvent]) -> Vec<u8> {
    events
        .iter()
        .filter_map(|e| match e {
            GameEvent::DieRolled {
                sides: 6,
                result: Some(r),
                ..
            } => Some(*r),
            _ => None,
        })
        .collect()
}

fn distinct(results: &[u8]) -> usize {
    let mut seen = results.to_vec();
    seen.sort_unstable();
    seen.dedup();
    seen.len()
}

fn battlefield_named(runner: &GameRunner, owner: PlayerId, name: &str) -> Vec<ObjectId> {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == owner && o.name == name)
        .map(|o| o.id)
        .collect()
}

const CIRCUITS_ACT: &str = "Roll three six-sided dice. For each different result, create a 1/1 white Clown Robot artifact creature token.";

/// Circuits Act com o RNG na semente `seed`: os três resultados e quantos
/// Clown Robots entraram.
fn circuits_act(seed: u64) -> (Vec<u8>, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Circuits Act", false, CIRCUITS_ACT)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.state_mut().rng = GameRng::seed_from_u64(seed);
    cast(&mut runner, spell).expect("lança Circuits Act");
    let events = drive(&mut runner, |_, _| None);
    let tokens = battlefield_named(&runner, P0, "Clown Robot").len();
    (d6_results(&events), tokens)
}

/// CR 706.4: Circuits Act cria um Clown Robot por resultado DIFERENTE; com
/// resultados repetidos (controle) cria menos de três.
#[test]
fn circuits_act_creates_one_robot_per_different_result() {
    let mut seen = Vec::new();
    for seed in 0..24 {
        let (rolls, tokens) = circuits_act(seed);
        assert_eq!(rolls.len(), 3, "semente {seed}: três dados rolados");
        assert_eq!(
            tokens,
            distinct(&rolls),
            "semente {seed}: um robô por resultado diferente de {rolls:?}"
        );
        seen.push(tokens);
    }
    assert!(seen.contains(&3), "algum caso sem repetição: três robôs");
    assert!(
        seen.iter().any(|&t| t < 3),
        "controle: com resultado repetido saem menos de três robôs"
    );
}
