//! Cobertura da faixa C (mec33): uma escavação ("Look at the top N cards …
//! You may put a creature card from among them onto the battlefield") seguida
//! de um marcador de entrada condicionado à própria carta escolhida ("If that
//! card has mana value 3 or less, it enters with three additional +1/+1
//! counters on it"). O marcador faz parte de como a carta entra (CR 614.1c +
//! CR 614.12), e a condição lê a carta como ela existiria no campo de batalha
//! (CR 614.12; valor de mana pela CR 202.3).
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner::cast(..).resolve()` e a escolha real `SelectCards`), com a mana
//! exata, e tem casos de controle em que a condição não vale.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Turntimber Symbiosis {4}{G}{G}{G} (face da frente) — texto Oracle literal
/// (Scryfall).
const TURNTIMBER_SYMBIOSIS: &str = "Look at the top seven cards of your library. You may \
     put a creature card from among them onto the battlefield. If that card has mana value \
     3 or less, it enters with three additional +1/+1 counters on it. Put the rest on the \
     bottom of your library in a random order.";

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

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

struct Setup {
    runner: GameRunner,
    /// Criatura de valor de mana 2 ({1}{G}).
    small: ObjectId,
    /// Criatura de valor de mana 4 ({3}{G}).
    big: ObjectId,
    /// As sete cartas olhadas, do topo para baixo.
    looked_at: Vec<ObjectId>,
    /// Carta abaixo das sete, que nunca se move.
    deep: ObjectId,
}

/// P0 conjura Turntimber Symbiosis com as sete cartas do topo contendo uma
/// criatura de valor de mana 2 e uma de valor de mana 4. Para na escolha.
fn cast_symbiosis() -> Setup {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P1, &["Island"; 8]);
    // Pilha de P0, montada de baixo para cima: cada inclusão vai para o topo.
    let deep = s.add_card_to_library_top(P0, "Forest Funda");
    let mut looked_at = Vec::new();
    for i in 0..5 {
        looked_at.push(s.add_card_to_library_top(P0, &format!("Forest {i}")));
    }
    let big = s
        .add_creature_to_library_top(P0, "Gigante", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    looked_at.push(big);
    let small = s
        .add_creature_to_library_top(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    looked_at.push(small);
    looked_at.reverse();

    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Turntimber Symbiosis", false, TURNTIMBER_SYMBIOSIS)
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Green; 3],
        })
        .id();
    s.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]); 7],
    );
    let mut runner = s.build();
    let outcome = runner.cast(spell).resolve();
    match outcome.final_waiting_for() {
        WaitingFor::DigChoice {
            player,
            cards,
            selectable_cards,
            keep_count,
            up_to,
            kept_destination,
            ..
        } => {
            assert_eq!(*player, P0);
            assert_eq!(
                cards.as_slice(),
                looked_at.as_slice(),
                "olha as sete do topo"
            );
            assert_eq!(*keep_count, 1, "uma criatura");
            assert!(*up_to, "\"You may\" — pôr a criatura é opcional");
            assert_eq!(*kept_destination, Some(Zone::Battlefield));
            let mut selectable = selectable_cards.clone();
            selectable.sort();
            let mut creatures = vec![small, big];
            creatures.sort();
            assert_eq!(
                selectable, creatures,
                "só as criaturas podem ser escolhidas"
            );
        }
        other => panic!("esperava a escolha da escavação, veio {other:?}"),
    }
    Setup {
        runner,
        small,
        big,
        looked_at,
        deep,
    }
}

/// O resto (as seis cartas não escolhidas) vai para o fundo; a carta abaixo
/// das sete fica no topo e a resolução termina.
fn assert_rest_on_bottom(setup: &Setup, kept: Option<ObjectId>) {
    let state = setup.runner.state();
    let library: Vec<ObjectId> = state.players[P0.0 as usize]
        .library
        .iter()
        .copied()
        .collect();
    assert_eq!(
        library.first(),
        Some(&setup.deep),
        "a carta funda sobe ao topo"
    );
    let mut rest: Vec<ObjectId> = setup
        .looked_at
        .iter()
        .copied()
        .filter(|id| Some(*id) != kept)
        .collect();
    rest.sort();
    let mut bottom: Vec<ObjectId> = library[1..].to_vec();
    bottom.sort();
    assert_eq!(bottom, rest, "o resto vai para o fundo do grimório");
    assert!(state.stack.is_empty(), "a resolução termina");
    assert!(
        matches!(state.waiting_for, WaitingFor::Priority { .. }),
        "a prioridade volta, veio {:?}",
        state.waiting_for
    );
}

#[test]
fn turntimber_symbiosis_parses_without_gaps() {
    let gaps = gaps("Turntimber Symbiosis", &["Sorcery"], TURNTIMBER_SYMBIOSIS);
    assert!(gaps.is_empty(), "lacunas: {gaps:?}");
}

#[test]
fn turntimber_symbiosis_small_creature_enters_with_three_counters() {
    let mut setup = cast_symbiosis();
    let small = setup.small;
    setup
        .runner
        .act(GameAction::SelectCards { cards: vec![small] })
        .expect("escolhe a criatura de valor de mana 2");
    assert_eq!(setup.runner.state().objects[&small].zone, Zone::Battlefield);
    assert_eq!(setup.runner.state().objects[&small].controller, P0);
    assert_eq!(
        plus_counters(&setup.runner, small),
        3,
        "valor de mana 3 ou menos: entra com três marcadores +1/+1"
    );
    assert_eq!(
        setup.runner.state().objects[&setup.big].zone,
        Zone::Library,
        "a outra criatura não entra"
    );
    assert_rest_on_bottom(&setup, Some(small));
}

/// Controle: a criatura de valor de mana 4 entra sem marcadores.
#[test]
fn turntimber_symbiosis_big_creature_enters_without_counters() {
    let mut setup = cast_symbiosis();
    let big = setup.big;
    setup
        .runner
        .act(GameAction::SelectCards { cards: vec![big] })
        .expect("escolhe a criatura de valor de mana 4");
    assert_eq!(setup.runner.state().objects[&big].zone, Zone::Battlefield);
    assert_eq!(
        plus_counters(&setup.runner, big),
        0,
        "valor de mana 4: nenhum marcador"
    );
    assert_eq!(
        setup.runner.state().objects[&setup.small].zone,
        Zone::Library
    );
    assert_rest_on_bottom(&setup, Some(big));
}

/// Controle: sem escolher criatura, nada entra e as sete vão para o fundo.
#[test]
fn turntimber_symbiosis_may_decline() {
    let mut setup = cast_symbiosis();
    setup
        .runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("não escolhe criatura");
    for id in [setup.small, setup.big] {
        assert_eq!(setup.runner.state().objects[&id].zone, Zone::Library);
        assert_eq!(plus_counters(&setup.runner, id), 0);
    }
    assert_rest_on_bottom(&setup, None);
}
