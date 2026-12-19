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

const LUCK_BOBBLEHEAD: &str = "{T}: Add one mana of any color.\n{1}, {T}: Roll X six-sided dice, where X is the number of Bobbleheads you control. Create a tapped Treasure token for each even result. If you rolled 6 exactly seven times, you win the game.";

/// Semente cujas sete primeiras rolagens de d6 dão 6.
const SEVEN_SIXES_SEED: u64 = 312_598;

struct BobbleheadResult {
    rolls: Vec<u8>,
    treasures: Vec<bool>,
    winner: Option<Option<PlayerId>>,
}

/// Ativa a habilidade de rolar do Luck Bobblehead controlando `bobbleheads`
/// Bobbleheads no total.
fn luck_bobblehead(seed: u64, bobbleheads: usize) -> BobbleheadResult {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let luck = s
        .add_artifact_from_oracle(P0, "Luck Bobblehead", LUCK_BOBBLEHEAD)
        .with_subtypes(vec!["Bobblehead"])
        .id();
    for i in 1..bobbleheads {
        s.add_artifact_from_oracle(P0, &format!("Bobblehead {i}"), "")
            .with_subtypes(vec!["Bobblehead"]);
    }
    let mut runner = s.build();
    let index = runner.state().objects[&luck]
        .abilities
        .iter()
        .position(|a| matches!(*a.effect, Effect::RollDie { .. }))
        .expect("a habilidade de rolar foi lida");
    give_mana(&mut runner, P0, &[ManaType::Colorless]);
    runner.state_mut().rng = GameRng::seed_from_u64(seed);
    runner
        .act(GameAction::ActivateAbility {
            source_id: luck,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa a rolagem");
    let events = drive(&mut runner, |_, _| None);
    let treasures = battlefield_named(&runner, P0, "Treasure")
        .iter()
        .map(|id| runner.state().objects[id].tapped)
        .collect();
    let winner = match runner.state().waiting_for {
        WaitingFor::GameOver { winner } => Some(winner),
        _ => None,
    };
    BobbleheadResult {
        rolls: d6_results(&events),
        treasures,
        winner,
    }
}

/// CR 706.4 + CR 111.1: rola um dado por Bobblehead e cria um Tesouro virado
/// por resultado par; sem sete 6, o jogo continua.
#[test]
fn luck_bobblehead_makes_a_tapped_treasure_for_each_even_result() {
    let mut seen = Vec::new();
    for seed in 0..12 {
        let r = luck_bobblehead(seed + 1, 3);
        assert_eq!(r.rolls.len(), 3, "semente {seed}: um dado por Bobblehead");
        let evens = r.rolls.iter().filter(|&&x| x % 2 == 0).count();
        assert_eq!(
            r.treasures.len(),
            evens,
            "semente {seed}: um Tesouro por par em {:?}",
            r.rolls
        );
        assert!(r.treasures.iter().all(|&t| t), "os Tesouros entram virados");
        assert_eq!(r.winner, None, "três dados nunca dão sete 6");
        seen.push(evens);
    }
    assert!(seen.iter().any(|&e| e > 0) && seen.iter().any(|&e| e < 3));
}

/// CR 104.2b: com sete Bobbleheads e sete 6, o controlador vence o jogo.
#[test]
fn luck_bobblehead_wins_when_it_rolls_six_exactly_seven_times() {
    let r = luck_bobblehead(SEVEN_SIXES_SEED, 7);
    assert_eq!(r.rolls, vec![6; 7], "a semente rola sete 6");
    assert_eq!(r.treasures.len(), 7, "sete pares: sete Tesouros");
    assert_eq!(r.winner, Some(Some(P0)), "sete 6: você vence o jogo");
}

/// Controle: sete dados sem sete 6 não vencem.
#[test]
fn luck_bobblehead_does_not_win_without_seven_sixes() {
    let r = luck_bobblehead(1, 7);
    assert_eq!(r.rolls.len(), 7);
    assert_ne!(r.rolls, vec![6; 7], "a semente de controle não rola sete 6");
    assert_eq!(r.winner, None, "sem sete 6 o jogo continua");
}

const CELEBR_8000: &str = "At the beginning of combat on your turn, roll two six-sided dice. For each result of 1, this creature gets +1/+1 until end of turn. For each other result, it gains the indicated ability until end of turn. If you rolled doubles, it also gains double strike until end of turn.\n• 2 — menace\n• 3 — vigilance\n• 4 — lifelink\n• 5 — flying\n• 6 — indestructible";

/// CR 706.4 + CR 706.5: no início do combate, Celebr-8000 ganha +1/+1 por 1,
/// a habilidade indicada por cada outro resultado e golpe duplo só com
/// dobrado.
#[test]
fn celebr_8000_gets_the_indicated_bonus_for_each_result() {
    let faces = [
        (2, Keyword::Menace),
        (3, Keyword::Vigilance),
        (4, Keyword::Lifelink),
        (5, Keyword::Flying),
        (6, Keyword::Indestructible),
    ];
    let (mut doubles, mut singles, mut ones) = (false, false, false);
    for seed in 0..40 {
        let mut s = GameScenario::new();
        s.at_phase(Phase::PreCombatMain);
        s.with_library_top(P0, &["Island", "Island"]);
        s.with_library_top(P1, &["Forest", "Forest"]);
        let robot = s
            .add_creature_from_oracle(P0, "Celebr-8000", 3, 3, CELEBR_8000)
            .id();
        let mut runner = s.build();
        runner.state_mut().rng = GameRng::seed_from_u64(seed);
        let mut events = runner.advance_to_phase_collecting_events(Phase::BeginCombat);
        events.extend(drive(&mut runner, |_, _| None));
        let rolls = d6_results(&events);
        assert_eq!(rolls.len(), 2, "semente {seed}: dois dados");
        let obj = &runner.state().objects[&robot];
        let count_ones = rolls.iter().filter(|&&r| r == 1).count() as i32;
        assert_eq!(
            (obj.power, obj.toughness),
            (Some(3 + count_ones), Some(3 + count_ones)),
            "semente {seed}: +1/+1 por 1 em {rolls:?}"
        );
        for (face, kw) in &faces {
            assert_eq!(
                obj.has_keyword(kw),
                rolls.contains(face),
                "semente {seed}: {kw:?} só se rolou {face} em {rolls:?}"
            );
        }
        let is_double = rolls[0] == rolls[1];
        assert_eq!(
            obj.has_keyword(&Keyword::DoubleStrike),
            is_double,
            "semente {seed}: golpe duplo só com dobrado em {rolls:?}"
        );
        doubles |= is_double;
        singles |= !is_double;
        ones |= count_ones > 0;
    }
    assert!(
        doubles && singles && ones,
        "a varredura cobre dobrado, não dobrado e 1"
    );
}
