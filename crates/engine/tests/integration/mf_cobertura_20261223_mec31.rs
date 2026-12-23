//! Cobertura da faixa C (mec31): cartas que devolvem uma criatura ao campo de
//! batalha e, conforme uma condição sobre o próprio feitiço ou sobre o jogo,
//! fazem essa criatura entrar com marcadores adicionais (CR 614.1c + CR 614.12).
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::cast(..).resolve()`), com o pagamento exato da mana, e tem um
//! caso de controle em que a condição não vale.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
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

fn pool(payment: &[(ManaType, usize)]) -> Vec<ManaUnit> {
    payment
        .iter()
        .flat_map(|(kind, n)| vec![ManaUnit::new(*kind, ObjectId(0), false, vec![]); *n])
        .collect()
}

/// Vigor Mortis {2}{B}{B} — texto Oracle literal (Scryfall).
const VIGOR_MORTIS: &str = "Return target creature card from your graveyard to the battlefield. \
                            If {G} was spent to cast this spell, that creature enters with an \
                            additional +1/+1 counter on it.";

/// P0 conjura Vigor Mortis pagando exatamente `payment`, mirando um Urso 2/2
/// no próprio cemitério. Devolve o runner e o Urso.
fn cast_vigor_mortis(payment: &[(ManaType, usize)]) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let bear = s.add_creature_to_graveyard(P0, "Urso", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Vigor Mortis", false, VIGOR_MORTIS)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
        })
        .id();
    s.with_mana_pool(P0, pool(payment));
    let mut runner = s.build();
    let outcome = runner.cast(spell).target_object(bear).resolve();
    assert_eq!(
        outcome.zone_of(bear),
        Zone::Battlefield,
        "o Urso volta ao campo de batalha"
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
fn vigor_mortis_with_green_spent_returns_creature_with_an_additional_counter() {
    // {G} paga uma parte do genérico: o Urso entra com um marcador +1/+1.
    let (runner, bear) = cast_vigor_mortis(&[
        (ManaType::Black, 2),
        (ManaType::Green, 1),
        (ManaType::Colorless, 1),
    ]);
    assert_eq!(plus_counters(&runner, bear), 1);
    assert_eq!(runner.state().objects[&bear].controller, P0);
}

#[test]
fn vigor_mortis_without_green_returns_creature_without_counters() {
    // Controle: sem {G} gasto, o Urso volta sem marcador.
    let (runner, bear) = cast_vigor_mortis(&[(ManaType::Black, 2), (ManaType::Colorless, 2)]);
    assert_eq!(plus_counters(&runner, bear), 0);
}

#[test]
fn mec31_cards_parse_without_gaps() {
    assert_eq!(
        gaps("Vigor Mortis", &["Sorcery"], VIGOR_MORTIS),
        Vec::<String>::new()
    );
}
