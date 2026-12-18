//! Cobertura do motor, bloco S (sessão manual de 18/12/2026): cartas dos decks
//! dos influencers. Cada correção tem um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..24 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        // "Up to N" card choices: take as many as allowed.
        let widest = actions
            .iter()
            .filter_map(|a| match a {
                GameAction::SelectCards { cards } => Some((cards.len(), a.clone())),
                _ => None,
            })
            .max_by_key(|(len, _)| *len)
            .map(|(_, a)| a);
        let Some(action) = widest.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

fn hand_size(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
}

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}


fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}


// ---------------------------------------------------------------------------
// Vortex Elemental — "{U}: Put this creature and each creature blocking or
// blocked by it on top of their owners' libraries, then those players shuffle."
// ---------------------------------------------------------------------------

const VORTEX: &str = "{U}: Put this creature and each creature blocking or blocked by it on top of their owners' libraries, then those players shuffle.\n{3}{U}{U}: Target creature blocks this creature this turn if able.";

fn pass_to_blockers(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passa até a declaração de bloqueio");
    }
}

/// A Vortex ataca; com `blocked`, a criatura do oponente a bloqueia. Ativa o
/// {U} e devolve as zonas da Vortex, do bloqueador e de uma criatura parada.
fn vortex_activation(blocked: bool) -> (Zone, Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let vortex = s
        .add_creature_from_oracle(P0, "Vortex Elemental", 0, 1, VORTEX)
        .id();
    let blocker = s.add_creature(P1, "Bloqueador", 2, 2).id();
    let bystander = s.add_creature(P1, "Parada", 2, 2).id();
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(vortex, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declara o ataque");
    pass_to_blockers(&mut runner);
    let blocks: Vec<(ObjectId, ObjectId)> = if blocked {
        vec![(blocker, vortex)]
    } else {
        vec![]
    };
    runner.declare_blockers(&blocks).expect("declara o bloqueio");
    give_mana(&mut runner, &[ManaType::Blue]);
    let index = runner.state().objects[&vortex]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Library"))
        .expect("a habilidade de {U}");
    runner
        .act(GameAction::ActivateAbility {
            source_id: vortex,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("resolve");
    }
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    (zone(vortex), zone(blocker), zone(bystander))
}

/// CR 509.1g + CR 701.24c: bloqueada, a Vortex e o bloqueador voltam ao
/// grimório de cada dono; a criatura fora do combate fica.
#[test]
fn vortex_elemental_takes_its_blocker_to_the_library() {
    assert_eq!(
        vortex_activation(true),
        (Zone::Library, Zone::Library, Zone::Battlefield)
    );
}

/// Controle: sem bloqueio, só a Vortex sai.
#[test]
fn vortex_elemental_unblocked_leaves_alone() {
    assert_eq!(
        vortex_activation(false),
        (Zone::Library, Zone::Battlefield, Zone::Battlefield)
    );
}
