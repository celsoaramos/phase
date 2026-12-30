//! Cobertura do motor, rodada das 21h UTC de 19/12/2026: Ecstatic Beauty.
//! Cada correção tem um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Responde os prompts com `pick` (ou a primeira ação legal) e passa a
/// prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}\nACTIONS {actions:?}");
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        runner.act(action).expect("responde o prompt");
    }
}

fn face_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    }
}

fn gaps_with_keywords(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    engine::game::coverage::card_face_gaps(&face_with_keywords(name, keywords, types, oracle))
}

/// Uma mágica de P0 na mão, de custo zero, lida do texto Oracle.
fn free_spell(s: &mut GameScenario, name: &str, instant: bool, oracle: &str) -> ObjectId {
    let mut b = s.add_spell_to_hand_from_oracle(engine::game::scenario::P0, name, instant, oracle);
    b.with_mana_cost(ManaCost::Cost {
        shards: vec![],
        generic: 0,
    });
    b.id()
}

// ---------------------------------------------------------------------------
// Ecstatic Beauty
// ---------------------------------------------------------------------------

const ECSTATIC_BEAUTY: &str = "Exile the top three cards of your library. You may play those cards until end of turn. Put four time counters on each of those cards that has suspend.";

/// CR 702.62a: só a carta exilada que tem suspend recebe os quatro marcadores
/// de tempo; as outras exiladas ficam sem marcador (e jogáveis neste turno).
#[test]
fn ecstatic_beauty_puts_time_counters_only_on_cards_with_suspend() {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaCostShard;

    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    let plain = s.add_spell_to_library_top(P0, "Plain Spell", false).id();
    let suspended = {
        let mut b = s.add_spell_to_library_top(P0, "Suspend Spell", false);
        b.with_keyword(Keyword::Suspend {
            count: 3,
            cost: ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Red],
            },
        });
        b.id()
    };
    let other = s.add_spell_to_library_top(P0, "Other Spell", true).id();
    let beauty = free_spell(&mut s, "Ecstatic Beauty", false, ECSTATIC_BEAUTY);
    let mut runner = s.build();
    let _ = runner.cast(beauty).commit();
    drive(&mut runner, |_, _| None);
    let state = runner.state();
    let time = |id: ObjectId| {
        state.objects[&id]
            .counters
            .get(&CounterType::Time)
            .copied()
            .unwrap_or(0)
    };
    for id in [plain, suspended, other] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Exile,
            "as três do topo são exiladas"
        );
    }
    assert_eq!(
        time(suspended),
        4,
        "a carta com suspend recebe 4 marcadores"
    );
    assert_eq!(time(plain), 0, "controle: sem suspend, sem marcador");
    assert_eq!(time(other), 0, "controle: sem suspend, sem marcador");
}

/// Ecstatic Beauty não carrega mais lacuna de cobertura.
#[test]
fn ecstatic_beauty_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_keywords(
            "Ecstatic Beauty",
            &["Suspend"],
            &["Sorcery"],
            &format!("{ECSTATIC_BEAUTY}\nSuspend 4—{{R}}")
        ),
        Vec::<String>::new()
    );
}
