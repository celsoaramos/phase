//! Cobertura (faixa C, bloco mec29): cada carta é jogada pelo motor com um
//! caso de controle.
//!
//! - **Venser, Visionary Traveler**: "Each nontoken creature you control that
//!   wasn't cast from your hand enters with two additional +1/+1 counters on
//!   it" lê a origem de conjuração da criatura que entra (CR 601.2a, CR 400.3,
//!   CR 614.12).
//! - **Wheel of Sun and Moon**: um card que iria para o cemitério do jogador
//!   encantado é revelado e posto no fundo do grimório dele (CR 303.4m,
//!   CR 701.20a, CR 614.1a).
//! - **Desertion**: a mágica de artefato ou criatura anulada entra no campo
//!   sob o controle de quem anulou em vez de ir para o cemitério (CR 701.6a,
//!   CR 614.1a, CR 110.2).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;
use engine::types::TargetRef;

/// Lacunas de cobertura da face montada a partir do texto Oracle.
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

const VENSER: &str = "Each nontoken creature you control that wasn't cast from your hand enters with two additional +1/+1 counters on it.\n+1: Exile up to one other target permanent you control. At the beginning of the next end step, return that card to the battlefield under its owner's control.\n\u{2212}2: For each opponent, return up to one target nonland permanent that player controls to its owner's hand.\nVenser, Visionary Traveler can be your commander.";

struct VenserBoard {
    runner: GameRunner,
    from_hand: ObjectId,
    in_graveyard: ObjectId,
    reanimate: ObjectId,
}

/// P0 controla o Venser e tem na mão uma criatura 2/2 e "Return target
/// creature card from your graveyard to the battlefield."; no cemitério, uma
/// criatura 3/3.
fn venser_board() -> VenserBoard {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    s.add_planeswalker_from_oracle(P0, "Venser, Visionary Traveler", "Venser", 4, VENSER);
    let from_hand = s
        .add_creature_to_hand(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::zero())
        .id();
    let in_graveyard = s.add_creature_to_graveyard(P0, "Defunto", 3, 3).id();
    let reanimate = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Reanimar",
            false,
            "Return target creature card from your graveyard to the battlefield.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    VenserBoard {
        runner: s.build(),
        from_hand,
        in_graveyard,
        reanimate,
    }
}

fn cast(runner: &mut GameRunner, spell: ObjectId, target: Option<ObjectId>) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura");
    for _ in 0..20 {
        let st = runner.state();
        match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: target.map(TargetRef::Object),
                    })
                    .expect("alvo");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    panic!("a pilha não esvaziou");
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// Reanimada, a criatura não foi conjurada da mão e entra com dois marcadores.
#[test]
fn venser_gives_two_counters_to_a_creature_not_cast_from_hand() {
    let mut b = venser_board();
    cast(&mut b.runner, b.reanimate, Some(b.in_graveyard));
    assert_eq!(
        b.runner.state().objects[&b.in_graveyard].zone,
        Zone::Battlefield
    );
    assert_eq!(plus_counters(&b.runner, b.in_graveyard), 2);
}

/// Controle: conjurada da mão, a criatura entra sem marcadores.
#[test]
fn venser_gives_nothing_to_a_creature_cast_from_hand() {
    let mut b = venser_board();
    cast(&mut b.runner, b.from_hand, None);
    assert_eq!(
        b.runner.state().objects[&b.from_hand].zone,
        Zone::Battlefield
    );
    assert_eq!(plus_counters(&b.runner, b.from_hand), 0);
}

const WHEEL_OF_SUN_AND_MOON: &str = "Enchant player\nIf a card would be put into enchanted player's graveyard from anywhere, instead that card is revealed and put on the bottom of that player's library.";

/// P0 controla a Wheel of Sun and Moon encantando P1 e tem na mão "Destroy
/// target creature."; cada jogador tem uma criatura. Devolve o jogo, a
/// remoção, a criatura de P0 e a de P1.
fn wheel_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let wheel = s
        .add_enchantment_from_oracle(P0, "Wheel of Sun and Moon", WHEEL_OF_SUN_AND_MOON)
        .with_subtypes(vec!["Aura"])
        .id();
    let mine = s.add_creature(P0, "Minha", 2, 2).id();
    let theirs = s.add_creature(P1, "Dele", 2, 2).id();
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Remoção", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&wheel)
        .unwrap()
        .attached_to = Some(engine::game::game_object::AttachTarget::Player(P1));
    (runner, kill, mine, theirs)
}

/// A criatura de P1 destruída vai para o fundo do grimório de P1 (CR 303.4m,
/// CR 614.1a).
#[test]
fn wheel_puts_the_enchanted_players_card_on_the_bottom_of_their_library() {
    let (mut runner, kill, _mine, theirs) = wheel_board();
    cast(&mut runner, kill, Some(theirs));
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Library);
    assert_eq!(runner.state().players[1].library.last(), Some(&theirs));
}

/// Controle: P0 não está encantado, e a criatura dele vai para o cemitério.
#[test]
fn wheel_leaves_other_players_cards_alone() {
    let (mut runner, kill, mine, _theirs) = wheel_board();
    cast(&mut runner, kill, Some(mine));
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
}

const DESERTION: &str = "Counter target spell. If an artifact or creature spell is countered this way, put that card onto the battlefield under your control instead of into its owner's graveyard.";

/// P0 conjura `spell` (de graça); P1 responde com Desertion mirando essa
/// mágica, e a pilha resolve.
fn desertion_against(creature: bool) -> (GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1] {
        s.with_library_top(p, &["Island"; 5]);
    }
    let spell = if creature {
        s.add_creature_to_hand(P0, "Urso", 2, 2)
            .with_mana_cost(ManaCost::zero())
            .id()
    } else {
        s.add_spell_to_hand_from_oracle(P0, "Faísca", true, "You gain 1 life.")
            .with_mana_cost(ManaCost::zero())
            .id()
    };
    let desertion = s
        .add_spell_to_hand_from_oracle(P1, "Desertion", true, DESERTION)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = s.build();
    runner.cast(spell).commit();
    let on_stack = runner.state().stack.back().expect("mágica de P0").id;
    engine::game::engine::apply_as_current_for_simulation(
        runner.state_mut(),
        GameAction::PassPriority,
    )
    .expect("P0 passa");
    runner.cast(desertion).target_object(on_stack).commit();
    runner.resolve_top();
    (runner, spell)
}

/// A criatura anulada entra no campo sob o controle de P1, sem passar pelo
/// cemitério de P0 (CR 701.6a, CR 614.1a, CR 110.2).
#[test]
fn desertion_steals_a_countered_creature_spell() {
    let (runner, bear) = desertion_against(true);
    let obj = &runner.state().objects[&bear];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert_eq!(obj.controller, P1);
    assert_eq!(obj.owner, P0);
    assert!(runner.state().players[0].graveyard.is_empty());
    assert!(runner.state().stack.is_empty());
}

/// Controle: uma instantânea anulada vai para o cemitério do dono.
#[test]
fn desertion_sends_a_countered_instant_to_its_owners_graveyard() {
    let (runner, spark) = desertion_against(false);
    assert_eq!(runner.state().objects[&spark].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].life, 20);
}

/// As três cartas do bloco saem sem lacuna de cobertura.
#[test]
fn mec29_cards_have_no_coverage_gaps() {
    for (name, keywords, types, subtypes, oracle) in [
        (
            "Venser, Visionary Traveler",
            &[][..],
            &["Planeswalker"][..],
            &["Venser"][..],
            VENSER,
        ),
        (
            "Wheel of Sun and Moon",
            &["Enchant"][..],
            &["Enchantment"][..],
            &["Aura"][..],
            WHEEL_OF_SUN_AND_MOON,
        ),
        ("Desertion", &[][..], &["Instant"][..], &[][..], DESERTION),
    ] {
        let gaps = gaps_with_subtypes(name, keywords, types, subtypes, oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}
