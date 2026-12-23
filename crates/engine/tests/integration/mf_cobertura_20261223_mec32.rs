//! Cobertura da faixa C (mec32): um parágrafo condicional separado (palavra de
//! habilidade) que só diz como entra a criatura movida pelo parágrafo anterior
//! ("that creature enters with two additional +1/+1 counters on it"). O
//! marcador faz parte da entrada (CR 614.1c + CR 614.12) e a condição é lida
//! durante a resolução (CR 608.2c).
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::cast(..).resolve()`), com a mana exata, e tem casos de controle
//! em que a condição não vale.
//!
//! Gorm the Great: dois requisitos de bloqueio sobre o mesmo atacante ("must be
//! blocked if able" e "must be blocked by two or more creatures if able"); o
//! defensor obedece o máximo deles que conseguir (CR 509.1c).

use engine::game::combat::{validate_blockers_for_player, AttackTarget};
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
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

/// Gorm the Great {3}{G} 2/7 — texto Oracle literal (Scryfall).
const GORM: &str = "Partner with Virtus the Veiled (When this creature enters, target player \
     may put Virtus into their hand from their library, then shuffle.)\nVigilance\nGorm must \
     be blocked if able, and Gorm must be blocked by two or more creatures if able.";

/// P0 ataca P1 com Gorm; P1 tem `defenders` criaturas desviradas 1/1.
/// Devolve o runner na declaração de bloqueadores, Gorm e os defensores.
fn gorm_attacks(defenders: usize) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let gorm = s
        .add_creature_from_oracle(P0, "Gorm the Great", 2, 7, GORM)
        .id();
    let blockers: Vec<ObjectId> = (0..defenders)
        .map(|_| s.add_creature(P1, "Soldado", 1, 1).id())
        .collect();
    let mut runner = s.build();
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { .. } => break,
            _ => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("passar a prioridade até declarar atacantes");
            }
        }
    }
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(gorm, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("Gorm ataca");
    for _ in 0..32 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            _ => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("passar a prioridade até declarar bloqueadores");
            }
        }
    }
    (runner, gorm, blockers)
}

#[test]
fn gorm_must_be_blocked_by_two_creatures_when_two_can_block() {
    let (runner, gorm, b) = gorm_attacks(3);
    let state = runner.state();
    // CR 509.1c: os dois requisitos podem ser obedecidos ao mesmo tempo.
    assert!(validate_blockers_for_player(state, P1, &[]).is_err());
    assert!(
        validate_blockers_for_player(state, P1, &[(b[0], gorm)]).is_err(),
        "um bloqueador só obedece um dos dois requisitos"
    );
    assert!(validate_blockers_for_player(state, P1, &[(b[0], gorm), (b[1], gorm)]).is_ok());
    assert!(
        validate_blockers_for_player(state, P1, &[(b[0], gorm), (b[1], gorm), (b[2], gorm)])
            .is_ok()
    );

    // A declaração de verdade segue a mesma regra.
    let mut runner = runner;
    assert!(runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(b[0], gorm)],
        })
        .is_err());
    runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(b[0], gorm), (b[1], gorm)],
        })
        .expect("dois bloqueadores obedecem os dois requisitos");
}

#[test]
fn gorm_with_a_single_possible_blocker_needs_only_that_blocker() {
    // Controle: com uma só criatura capaz de bloquear, ela tem de bloquear
    // (o primeiro requisito), e isso basta.
    let (runner, gorm, b) = gorm_attacks(1);
    let state = runner.state();
    assert!(validate_blockers_for_player(state, P1, &[]).is_err());
    assert!(validate_blockers_for_player(state, P1, &[(b[0], gorm)]).is_ok());

    let mut runner = runner;
    assert!(runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![],
        })
        .is_err());
    runner
        .act(GameAction::DeclareBlockers {
            assignments: vec![(b[0], gorm)],
        })
        .expect("o único bloqueador possível basta");
}

/// Gorm montado pelo construtor de faces da base de cartas, com as palavras-chave
/// do MTGJSON ("Partner with" vira o gatilho de entrada sintetizado).
fn gorm_face() -> engine::types::card::CardFace {
    use engine::database::mtgjson::{AtomicCard, AtomicIdentifiers, SetRelatedCards};
    let card = AtomicCard {
        name: "Gorm the Great".to_string(),
        mana_cost: Some("{3}{G}".to_string()),
        colors: vec!["G".to_string()],
        color_identity: vec!["G".to_string()],
        power: Some("2".to_string()),
        toughness: Some("7".to_string()),
        loyalty: None,
        defense: None,
        text: Some(GORM.to_string()),
        layout: "normal".to_string(),
        type_line: Some("Legendary Creature — Giant Warrior".to_string()),
        types: vec!["Creature".to_string()],
        subtypes: vec!["Giant".to_string(), "Warrior".to_string()],
        supertypes: vec!["Legendary".to_string()],
        keywords: Some(vec![
            "Partner".to_string(),
            "Partner with".to_string(),
            "Vigilance".to_string(),
        ]),
        side: None,
        face_name: None,
        mana_value: 4.0,
        legalities: Default::default(),
        leadership_skills: None,
        printings: Vec::new(),
        rulings: Vec::new(),
        is_game_changer: false,
        identifiers: AtomicIdentifiers {
            scryfall_oracle_id: Some("gorm-oracle".to_string()),
            scryfall_id: Some("gorm-face".to_string()),
        },
        foreign_data: Vec::new(),
        related_cards: SetRelatedCards::default(),
    };
    engine::database::synthesis::build_oracle_face(&card, Some("gorm-oracle".to_string()))
}

#[test]
fn gorm_card_parses_without_gaps() {
    let face = gorm_face();
    assert_eq!(
        engine::game::coverage::card_face_gaps(&face),
        Vec::<String>::new()
    );
    let minimums: Vec<u32> = face
        .static_abilities
        .iter()
        .filter_map(|s| match s.mode {
            engine::types::statics::StaticMode::MustBeBlocked {
                by: None,
                min_blockers,
            } => Some(min_blockers),
            _ => None,
        })
        .collect();
    assert_eq!(minimums, vec![1, 2]);
}
