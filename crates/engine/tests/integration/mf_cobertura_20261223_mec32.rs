//! Cobertura da faixa C (mec32): um parágrafo condicional separado (palavra de
//! habilidade) que só diz como entra a criatura movida pelo parágrafo anterior
//! ("that creature enters with two additional +1/+1 counters on it"). O
//! marcador faz parte da entrada (CR 614.1c + CR 614.12) e a condição é lida
//! durante a resolução (CR 608.2c).
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::cast(..).resolve()`), com a mana exata, e tem casos de controle
//! em que a condição não vale.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

/// Lacunas de cobertura da face montada a partir do texto Oracle.
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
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

/// Necromantic Summons {4}{B} — texto Oracle literal (Scryfall).
const NECROMANTIC_SUMMONS: &str = "Put target creature card from a graveyard onto the \
     battlefield under your control.\nSpell mastery — If there are two or more instant \
     and/or sorcery cards in your graveyard, that creature enters with two additional \
     +1/+1 counters on it.";

/// P0 conjura Necromantic Summons mirando um Urso 2/2 no cemitério de P1.
/// `spells` diz quantas mágicas instantâneas/feitiços cada jogador tem no
/// cemitério antes do cast. Devolve o runner e o Urso.
fn cast_summons(spells: &[(PlayerId, usize)]) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    for &(player, n) in spells {
        for i in 0..n {
            s.add_spell_to_graveyard(player, "Choque", i % 2 == 0);
        }
    }
    let bear = s.add_creature_to_graveyard(P1, "Urso", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Necromantic Summons", false, NECROMANTIC_SUMMONS)
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Black],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]); 5],
    );
    let mut runner = s.build();
    let outcome = runner.cast(spell).target_object(bear).resolve();
    assert_eq!(
        outcome.zone_of(bear),
        Zone::Battlefield,
        "o Urso entra no campo de batalha"
    );
    assert_eq!(
        runner.state().objects[&bear].controller,
        P0,
        "o Urso entra sob o controle de quem conjurou"
    );
    (runner, bear)
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn necromantic_summons_with_spell_mastery_enters_with_two_counters() {
    // Uma instantânea e um feitiço no cemitério de quem conjura: spell mastery.
    let (runner, bear) = cast_summons(&[(P0, 2)]);
    assert_eq!(plus_counters(&runner, bear), 2);
}

#[test]
fn necromantic_summons_without_spell_mastery_enters_without_counters() {
    // Controle: só uma mágica no cemitério de quem conjura.
    let (runner, bear) = cast_summons(&[(P0, 1)]);
    assert_eq!(plus_counters(&runner, bear), 0);
}

#[test]
fn necromantic_summons_ignores_spells_in_the_opponents_graveyard() {
    // Controle: "your graveyard" — as mágicas do oponente não contam.
    let (runner, bear) = cast_summons(&[(P0, 1), (P1, 3)]);
    assert_eq!(plus_counters(&runner, bear), 0);
}

#[test]
fn mec32_cards_parse_without_gaps() {
    assert_eq!(
        gaps("Necromantic Summons", &["Sorcery"], NECROMANTIC_SUMMONS),
        Vec::<String>::new()
    );
}
