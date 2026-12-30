//! Cobertura da faixa C (mec36): jogar do cemitério com condição ou custo
//! próprio.
//!
//! - Brokkos, Apex of Forever: "You may cast this card from your graveyard
//!   using its mutate ability." é uma permissão de cemitério que só admite a
//!   conjuração por mutação (CR 118.9b + CR 702.140a). Com uma criatura
//!   não-Humana sua em jogo, Brokkos sai do cemitério pelo custo de mutação e
//!   se funde a ela (CR 702.140c); sem essa criatura, não há conjuração, nem
//!   pelo custo impresso.
//! - Ninja Teen: no nível 3, "Creature cards in your graveyard have sneak
//!   {3}{B}" e "You may cast creature spells from your graveyard using their
//!   sneak abilities" deixam conjurar a criatura do cemitério por sneak na
//!   etapa de declaração de bloqueadores, devolvendo um atacante não bloqueado
//!   (CR 702.190a + CR 118.9b); ela entra virada e atacando (CR 702.190b).
//! - Risen Executioner: "You may cast this creature from your graveyard if you
//!   pay {1} more to cast it for each other creature card in your graveyard"
//!   é a permissão do cemitério mais um aumento de custo que vale só para a
//!   conjuração vinda do cemitério (CR 601.2a + CR 601.2f).
//! - Glimpse the Cosmos: "As long as you control a Giant, you may cast this
//!   card from your graveyard by paying {U} rather than paying its mana cost"
//!   é a permissão condicional com custo alternativo (CR 118.9 + CR 601.2a),
//!   e a carta conjurada assim vai para o exílio (CR 614.1a).
//! - Eye of Duskmantle: joga terrenos e conjura mágicas entre as cartas do
//!   cemitério que foram vigiadas neste turno (CR 701.25a), e cada mágica
//!   conjurada assim custa vida igual ao valor de mana em vez da mana
//!   (CR 118.9 + CR 119.4).
//! - Serra Paragon: uma vez em cada turno seu, joga um terreno ou conjura um
//!   permanente de valor até 3 do cemitério, e ele ganha "quando for para o
//!   cemitério vindo do campo, exile-o e você ganha 2 de vida"
//!   (CR 601.2a + CR 305.1 + CR 611.3d).
//! - The Eighth Doctor: a mesma permissão para terreno ou permanente histórico,
//!   e o objeto ganha "se fosse sair do campo, exile-o em vez disso"
//!   (CR 611.3d + CR 614.1a).
//!
//! Cada teste joga a carta pelo caminho de produção (`GameScenario` +
//! `GameRunner`), com casos de controle.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::{AlternativeCastDecision, GameAction};
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const BROKKOS: &str = "Mutate {2}{U/B}{G}{G} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\nTrample\nYou may cast this card from your graveyard using its mutate ability.";

const LIBRARY: [&str; 4] = ["Forest A", "Forest B", "Forest C", "Forest D"];

fn add_mana(runner: &mut GameRunner, mana: ManaType, count: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..count {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

/// Brokkos no cemitério de P0, com {2}{B}{G}{G} na reserva (paga a mutação,
/// não o custo impresso {2}{B}{G}{U}). `host` põe em jogo uma criatura
/// não-Humana de P0 para receber a mutação.
fn brokkos_setup(host: bool) -> (GameRunner, ObjectId, Option<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    let host_id = host.then(|| {
        scenario
            .add_creature(P0, "Grizzly Bears", 2, 2)
            .with_subtypes(vec!["Bear"])
            .id()
    });
    let mut builder = scenario.add_creature_to_graveyard(P0, "Brokkos, Apex of Forever", 6, 6);
    builder.with_mana_cost(ManaCost::Cost {
        shards: vec![
            ManaCostShard::Black,
            ManaCostShard::Green,
            ManaCostShard::Blue,
        ],
        generic: 2,
    });
    builder.with_subtypes(vec!["Nightmare", "Beast", "Elemental"]);
    builder.from_oracle_text_with_keywords(&["Mutate", "Trample"], BROKKOS);
    let brokkos = builder.id();
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Black, 1);
    add_mana(&mut runner, ManaType::Green, 2);
    add_mana(&mut runner, ManaType::Colorless, 2);
    (runner, brokkos, host_id)
}

/// Lacunas de cobertura da face montada a partir do texto Oracle.
fn gaps_of(name: &str, types: &[&str], subtypes: &[&str], oracle: &str) -> Vec<String> {
    gaps_of_with_keywords(name, &[], types, subtypes, oracle)
}

/// `gaps_of` com as palavras-chave do MTGJSON da carta.
fn gaps_of_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|t| t.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: parsed.extracted_keywords.clone(),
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

fn offered_cast(runner: &GameRunner, id: ObjectId) -> Option<GameAction> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(
            |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id),
        )
}

fn cast_from_graveyard(runner: &mut GameRunner, id: ObjectId) -> Result<WaitingFor, String> {
    let card_id = runner.state().objects[&id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|r| r.waiting_for)
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn brokkos_graveyard_permission_parses_as_a_mutate_only_permission() {
    let parsed = engine::parser::parse_oracle_text(
        BROKKOS,
        "Brokkos, Apex of Forever",
        &["Mutate".to_string(), "Trample".to_string()],
        &["Legendary".to_string(), "Creature".to_string()],
        &[
            "Nightmare".to_string(),
            "Beast".to_string(),
            "Elemental".to_string(),
        ],
    );
    let permission = parsed
        .statics
        .iter()
        .find(|s| format!("{:?}", s.mode).contains("GraveyardCastPermission"))
        .expect("the graveyard permission must parse");
    assert!(
        format!("{:?}", permission.mode).contains("required_cast_keyword: Some(Mutate)"),
        "the permission admits only the mutate cast: {:?}",
        permission.mode
    );
    assert!(
        !format!("{:?}", parsed.abilities).contains("Unimplemented"),
        "nothing is left unparsed: {:?}",
        parsed.abilities
    );
}

/// CR 702.140a + CR 118.9b: com uma criatura não-Humana sua em jogo, Brokkos
/// é conjurado do cemitério pelo custo de mutação e se funde a ela.
#[test]
fn brokkos_is_cast_from_the_graveyard_for_its_mutate_cost() {
    let (mut runner, brokkos, host) = brokkos_setup(true);
    let host = host.unwrap();
    assert!(
        offered_cast(&runner, brokkos).is_some(),
        "the mutate cast from the graveyard is offered"
    );
    let mut waiting = cast_from_graveyard(&mut runner, brokkos).expect("the cast is accepted");
    for _ in 0..12 {
        waiting = match waiting {
            WaitingFor::AlternativeCastChoice { .. } => {
                runner
                    .act(GameAction::ChooseAlternativeCast {
                        choice: AlternativeCastDecision::Alternative,
                    })
                    .expect("mutate is chosen")
                    .waiting_for
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(host)),
                    })
                    .expect("the host is the mutate target")
                    .waiting_for
            }
            WaitingFor::MutateMergeChoice { .. } => {
                runner
                    .act(GameAction::ChooseMutateMergeSide {
                        side: engine::game::merge::MergeSide::Top,
                    })
                    .expect("Brokkos goes on top")
                    .waiting_for
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                break;
            }
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("priority passes")
                    .waiting_for
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
    }
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        0,
        "the mutate cost {{2}}{{B}}{{G}}{{G}} was paid"
    );
    let merged = &runner.state().objects[&host].merged_components;
    assert!(
        merged.contains(&brokkos),
        "Brokkos mutated onto the host: {merged:?}"
    );
    assert_eq!(runner.state().objects[&host].power, Some(6));
    assert_ne!(runner.state().objects[&brokkos].zone, Zone::Graveyard);
}

/// Controle: sem criatura não-Humana para receber a mutação, a permissão não
/// admite nenhuma conjuração, nem pelo custo impresso.
#[test]
fn brokkos_without_a_mutate_host_stays_in_the_graveyard() {
    let (mut runner, brokkos, _) = brokkos_setup(false);
    add_mana(&mut runner, ManaType::Blue, 1);
    assert!(offered_cast(&runner, brokkos).is_none());
    assert!(cast_from_graveyard(&mut runner, brokkos).is_err());
    assert_eq!(runner.state().objects[&brokkos].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].mana_pool.total(), 6);
}

const NINJA_TEEN: &str = "(Gain the next level as a sorcery to add its ability.)\nWhenever a creature you control leaves the battlefield, each opponent loses 1 life.\n{1}{B}: Level 2\nCreatures you control get +1/+0 and have menace.\n{B}: Level 3\nCreature cards in your graveyard have sneak {3}{B}.\nYou may cast creature spells from your graveyard using their sneak abilities.";

/// Ninja Teen em `level` no campo de P0, uma criatura atacante de P0 não
/// bloqueada na etapa de declaração de bloqueadores, um Ogro {2}{R}{R} no
/// cemitério de P0 e {3}{B} na reserva.
fn ninja_teen_setup(level: u8) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::DeclareBlockers);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    // O subtipo Class liga cada habilidade ao seu nível (CR 716.2a).
    let teen = {
        let mut builder = scenario.add_enchantment_from_oracle(P0, "Ninja Teen", "");
        builder.with_subtypes(vec!["Class"]);
        builder.from_oracle_text(NINJA_TEEN);
        builder.id()
    };
    let attacker = scenario.add_creature(P0, "Sneaky Scout", 1, 1).id();
    let ogre = scenario
        .add_creature_to_graveyard(P0, "Graveyard Ogre", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red, ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&teen)
        .unwrap()
        .class_level = Some(level);
    runner.state_mut().phase = Phase::DeclareBlockers;
    runner.state_mut().active_player = P0;
    runner.state_mut().priority_player = P0;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    runner
        .state_mut()
        .objects
        .get_mut(&attacker)
        .unwrap()
        .tapped = true;
    runner.state_mut().combat = Some(engine::game::combat::CombatState {
        attackers: vec![engine::game::combat::AttackerInfo::attacking_player(
            attacker, P1,
        )],
        ..Default::default()
    });
    engine::game::layers::flush_layers(runner.state_mut());
    add_mana(&mut runner, ManaType::Black, 1);
    add_mana(&mut runner, ManaType::Colorless, 3);
    (runner, ogre, attacker)
}

fn offered_sneak(runner: &GameRunner, spell: ObjectId) -> Option<GameAction> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|action| {
            matches!(action, GameAction::CastSpellAsSneak { hand_object, .. } if *hand_object == spell)
        })
}

#[test]
fn ninja_teen_parses_without_gaps() {
    let found = gaps_of("Ninja Teen", &["Enchantment"], &["Class"], NINJA_TEEN);
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 702.190a + CR 118.9b: no nível 3, um card de criatura do cemitério tem
/// sneak {3}{B} e pode ser conjurado do cemitério por ele, devolvendo um
/// atacante não bloqueado; entra virado e atacando (CR 702.190b).
#[test]
fn ninja_teen_level_3_sneaks_a_creature_from_the_graveyard() {
    let (mut runner, ogre, attacker) = ninja_teen_setup(3);
    let action = offered_sneak(&runner, ogre).expect("the graveyard sneak cast is offered");
    runner.act(action).expect("the sneak cast is accepted");
    assert_eq!(runner.state().objects[&attacker].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&ogre].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    // O gatilho do Ninja Teen (a criatura devolvida saiu do campo) resolve
    // antes, por cima do Ogro.
    let p1_life = runner.state().players[1].life;
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[1].life, p1_life - 1);
    let ogre_obj = &runner.state().objects[&ogre];
    assert_eq!(ogre_obj.zone, Zone::Battlefield);
    assert!(ogre_obj.tapped, "a sneaked permanent enters tapped");
    assert!(
        runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|combat| combat.attackers.iter().any(|a| a.object_id == ogre)),
        "and attacking"
    );
}

/// Controle: no nível 1 o card do cemitério não tem sneak nem permissão, e não
/// sai do cemitério.
#[test]
fn ninja_teen_level_1_leaves_the_graveyard_creature_alone() {
    let (mut runner, ogre, attacker) = ninja_teen_setup(1);
    assert!(offered_sneak(&runner, ogre).is_none());
    let card_id = runner.state().objects[&ogre].card_id;
    assert!(runner
        .act(GameAction::CastSpellAsSneak {
            hand_object: ogre,
            card_id,
            creature_to_return: attacker,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
    assert_eq!(runner.state().objects[&ogre].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&attacker].zone, Zone::Battlefield);
}

const RISEN_EXECUTIONER: &str = "This creature can't block.\nOther Zombie creatures you control get +1/+1.\nYou may cast this creature from your graveyard if you pay {1} more to cast it for each other creature card in your graveyard.";

/// Risen Executioner ({2}{B}{B}) no cemitério de P0 com `others` outros cards
/// de criatura no cemitério e `mana` manas pretas na reserva.
fn risen_setup(zone: Zone, others: usize, mana: usize) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    for index in 0..others {
        scenario.add_creature_to_graveyard(P0, &format!("Dead Bear {index}"), 2, 2);
    }
    let mut builder = match zone {
        Zone::Graveyard => scenario.add_creature_to_graveyard(P0, "Risen Executioner", 4, 3),
        _ => scenario.add_creature_to_hand(P0, "Risen Executioner", 4, 3),
    };
    builder.with_mana_cost(ManaCost::Cost {
        shards: vec![ManaCostShard::Black, ManaCostShard::Black],
        generic: 2,
    });
    builder.with_subtypes(vec!["Zombie", "Warrior"]);
    builder.from_oracle_text(RISEN_EXECUTIONER);
    let risen = builder.id();
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Black, mana);
    (runner, risen)
}

#[test]
fn risen_executioner_parses_without_gaps() {
    let found = gaps_of(
        "Risen Executioner",
        &["Creature"],
        &["Zombie", "Warrior"],
        RISEN_EXECUTIONER,
    );
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 601.2a + CR 601.2f: do cemitério, com dois outros cards de criatura
/// lá, custa {2}{B}{B} + {2} = 6 manas.
#[test]
fn risen_executioner_is_cast_from_the_graveyard_paying_one_more_per_other_creature() {
    let (mut runner, risen) = risen_setup(Zone::Graveyard, 2, 5);
    assert!(
        offered_cast(&runner, risen).is_none(),
        "5 mana does not pay {{2}}{{B}}{{B}} plus {{2}}"
    );
    add_mana(&mut runner, ManaType::Black, 1);
    assert!(offered_cast(&runner, risen).is_some());
    cast_from_graveyard(&mut runner, risen).expect("the graveyard cast is accepted");
    assert_eq!(runner.state().objects[&risen].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&risen].zone, Zone::Battlefield);
}

/// Controle: da mão o aumento não vale; com os mesmos dois cards de criatura
/// no cemitério, custa só {2}{B}{B}.
#[test]
fn risen_executioner_from_hand_pays_only_its_mana_cost() {
    let (mut runner, risen) = risen_setup(Zone::Hand, 2, 4);
    cast_from_graveyard(&mut runner, risen).expect("the hand cast is accepted");
    assert_eq!(runner.state().objects[&risen].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
}

const GLIMPSE_THE_COSMOS: &str = "Look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.\nAs long as you control a Giant, you may cast this card from your graveyard by paying {U} rather than paying its mana cost. If you cast this card this way and it would be put into your graveyard, exile it instead.";

/// Glimpse the Cosmos ({1}{U}) no cemitério de P0, com um Giant em campo se
/// `giant`, e {U} mais um incolor na reserva.
fn glimpse_setup(giant: bool) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    if giant {
        scenario
            .add_creature(P0, "Hill Giant", 3, 3)
            .with_subtypes(vec!["Giant"]);
    } else {
        scenario
            .add_creature(P0, "Grizzly Bears", 2, 2)
            .with_subtypes(vec!["Bear"]);
    }
    let glimpse = {
        let mut builder = scenario.add_spell_to_graveyard(P0, "Glimpse the Cosmos", false);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        });
        builder.from_oracle_text(GLIMPSE_THE_COSMOS);
        builder.id()
    };
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Blue, 1);
    add_mana(&mut runner, ManaType::Colorless, 1);
    (runner, glimpse)
}

#[test]
fn glimpse_the_cosmos_parses_without_gaps() {
    let found = gaps_of("Glimpse the Cosmos", &["Sorcery"], &[], GLIMPSE_THE_COSMOS);
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 118.9 + CR 601.2a: com um Giant, conjura do cemitério pagando {U} em vez
/// de {1}{U} (sobra o incolor); resolve, põe uma das três cartas do topo na mão
/// e vai para o exílio em vez do cemitério (CR 614.1a).
#[test]
fn glimpse_the_cosmos_is_cast_from_the_graveyard_for_u_with_a_giant() {
    let (mut runner, glimpse) = glimpse_setup(true);
    assert!(offered_cast(&runner, glimpse).is_some());
    let hand_before = runner.state().players[0].hand.len();
    cast_from_graveyard(&mut runner, glimpse).expect("the graveyard cast is accepted");
    assert_eq!(runner.state().objects[&glimpse].zone, Zone::Stack);
    assert_eq!(
        runner.state().players[0].mana_pool.total(),
        1,
        "only {{U}} was paid"
    );
    runner.resolve_top();
    let WaitingFor::DigChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "Glimpse looks at the top three: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(cards.len(), 3);
    runner
        .act(GameAction::SelectCards {
            cards: vec![cards[0]],
        })
        .expect("keep one card");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 1);
    assert_eq!(runner.state().objects[&glimpse].zone, Zone::Exile);
}

/// Controle: sem um Giant a permissão não vale, e o Glimpse fica no cemitério.
#[test]
fn glimpse_the_cosmos_without_a_giant_stays_in_the_graveyard() {
    let (mut runner, glimpse) = glimpse_setup(false);
    assert!(offered_cast(&runner, glimpse).is_none());
    assert!(cast_from_graveyard(&mut runner, glimpse).is_err());
    assert_eq!(runner.state().objects[&glimpse].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].mana_pool.total(), 2);
}

const EYE_OF_DUSKMANTLE: &str = "Flying, lifelink\nYou may play lands and cast spells from among cards in your graveyard you've surveilled this turn. If you cast a spell this way, you pay life equal to its mana value rather than paying its mana cost.";

/// Eye of Duskmantle em campo; no topo do grimório de P0 uma feitiçaria de
/// valor de mana 3 ("Draw a card.") sobre um Swamp; na mão "Surveil 2." por
/// {B}; no cemitério outra feitiçaria de valor 3 que não foi vigiada; {B} na
/// reserva. Devolve (runner, surveil, vigiada, terreno, antiga).
fn eye_setup() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    scenario
        .add_creature(P0, "Eye of Duskmantle", 3, 8)
        .with_subtypes(vec!["Eye"])
        .from_oracle_text_with_keywords(&["Flying", "Lifelink"], EYE_OF_DUSKMANTLE);
    let land = scenario.add_land_to_library_top(P0, "Swamp").id();
    let watched = {
        let mut builder = scenario.add_spell_to_library_top(P0, "Watched Thought", false);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 2,
        });
        builder.from_oracle_text("Draw a card.");
        builder.id()
    };
    let old = {
        let mut builder = scenario.add_spell_to_graveyard(P0, "Old Thought", false);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 2,
        });
        builder.from_oracle_text("Draw a card.");
        builder.id()
    };
    let surveil = {
        let mut builder =
            scenario.add_spell_to_hand_from_oracle(P0, "Surveil Probe", false, "Surveil 2.");
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 0,
        });
        builder.id()
    };
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Black, 1);
    (runner, surveil, watched, land, old)
}

/// Conjura "Surveil 2." e põe as duas cartas olhadas no cemitério (CR 701.25a).
fn surveil_both_into_graveyard(runner: &mut GameRunner, surveil: ObjectId) {
    let card_id = runner.state().objects[&surveil].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: surveil,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Surveil Probe is cast from hand");
    runner.resolve_top();
    let WaitingFor::SurveilChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!("surveil asks: {:?}", runner.state().waiting_for);
    };
    assert_eq!(cards.len(), 2);
    runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("both cards go to the graveyard");
    runner.advance_until_stack_empty();
}

#[test]
fn eye_of_duskmantle_parses_without_gaps() {
    let found = gaps_of_with_keywords(
        "Eye of Duskmantle",
        &["Flying", "Lifelink"],
        &["Creature"],
        &["Eye"],
        EYE_OF_DUSKMANTLE,
    );
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 701.25a + CR 118.9 + CR 119.4: a feitiçaria vigiada neste turno é
/// conjurada do cemitério pagando 3 de vida (seu valor de mana) e nenhuma
/// mana; o terreno vigiado é jogado do cemitério (CR 305.1).
#[test]
fn eye_of_duskmantle_casts_a_surveilled_spell_for_life_and_plays_the_land() {
    let (mut runner, surveil, watched, land, _old) = eye_setup();
    surveil_both_into_graveyard(&mut runner, surveil);
    assert_eq!(runner.state().objects[&watched].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&land].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    let life_before = runner.state().players[0].life;
    let hand_before = runner.state().players[0].hand.len();

    assert!(offered_cast(&runner, watched).is_some());
    cast_from_graveyard(&mut runner, watched).expect("the graveyard cast is accepted");
    assert_eq!(
        runner.state().objects[&watched].zone,
        Zone::Stack,
        "{:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().players[0].life, life_before - 3);
    runner.resolve_top();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 1);

    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the surveilled land is played from the graveyard");
    assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    assert_eq!(
        runner.state().players[0].life,
        life_before - 3,
        "playing the land costs no life"
    );
}

/// Controle: uma carta que já estava no cemitério, sem ser vigiada, não pode
/// ser conjurada pelo Eye.
#[test]
fn eye_of_duskmantle_ignores_a_card_that_was_not_surveilled() {
    let (mut runner, surveil, _watched, _land, old) = eye_setup();
    surveil_both_into_graveyard(&mut runner, surveil);
    assert!(offered_cast(&runner, old).is_none());
    assert!(cast_from_graveyard(&mut runner, old).is_err());
    assert_eq!(runner.state().objects[&old].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].life, 20);
}

/// Controle: a marca vale só no turno em que a carta foi vigiada.
#[test]
fn eye_of_duskmantle_mark_expires_with_the_turn() {
    let (mut runner, surveil, watched, _land, _old) = eye_setup();
    surveil_both_into_graveyard(&mut runner, surveil);
    assert!(offered_cast(&runner, watched).is_some());
    runner.state_mut().turn_number += 1;
    assert!(offered_cast(&runner, watched).is_none());
}

const SERRA_PARAGON: &str = "Flying\nOnce during each of your turns, you may play a land from your graveyard or cast a permanent spell with mana value 3 or less from your graveyard. If you do, it gains \"When this permanent is put into a graveyard from the battlefield, exile it and you gain 2 life.\"";

/// Serra Paragon em campo; no cemitério de P0 um Plains, Grizzly Bears ({1}{G}),
/// um Hill Giant de valor 4 ({3}{R}) e um Shock instantâneo ({R}); na mão
/// "Destroy target permanent." por {0}; {G} e um incolor na reserva.
/// Devolve (runner, plains, bears, giant, shock, destroy).
fn paragon_setup() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    scenario
        .add_creature(P0, "Serra Paragon", 3, 4)
        .with_subtypes(vec!["Angel"])
        .from_oracle_text_with_keywords(&["Flying"], SERRA_PARAGON);
    let plains = scenario.add_land_to_graveyard(P0, "Plains").id();
    let bears = scenario
        .add_creature_to_graveyard(P0, "Grizzly Bears", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let giant = scenario
        .add_creature_to_graveyard(P0, "Hill Giant", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 3,
        })
        .id();
    let shock = {
        let mut builder = scenario.add_spell_to_graveyard(P0, "Shock", true);
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        });
        builder.from_oracle_text("Shock deals 2 damage to any target.");
        builder.id()
    };
    let destroy = {
        let mut builder = scenario.add_spell_to_hand_from_oracle(
            P0,
            "Unmake Probe",
            true,
            "Destroy target permanent.",
        );
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        builder.id()
    };
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Green, 1);
    add_mana(&mut runner, ManaType::Colorless, 1);
    (runner, plains, bears, giant, shock, destroy)
}

/// Destrói `target` com a mágica de {0} da mão e resolve tudo.
fn destroy_with(runner: &mut GameRunner, destroy: ObjectId, target: ObjectId) {
    runner.cast(destroy).target_objects(&[target]).commit();
    runner.advance_until_stack_empty();
}

#[test]
fn serra_paragon_parses_without_gaps() {
    let found = gaps_of_with_keywords(
        "Serra Paragon",
        &["Flying"],
        &["Creature"],
        &["Angel"],
        SERRA_PARAGON,
    );
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 601.2a + CR 611.3d + CR 603.6c: Grizzly Bears é conjurado do cemitério
/// por {1}{G}; ao morrer, a habilidade que ganhou o exila e P0 ganha 2 de vida.
/// O uso do turno acaba: o Plains já não pode ser jogado.
#[test]
fn serra_paragon_casts_a_permanent_that_is_exiled_when_it_dies() {
    let (mut runner, plains, bears, _giant, _shock, destroy) = paragon_setup();
    assert!(offered_cast(&runner, bears).is_some());
    cast_from_graveyard(&mut runner, bears).expect("the graveyard cast is accepted");
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    runner.resolve_top();
    assert_eq!(runner.state().objects[&bears].zone, Zone::Battlefield);

    let card_id = runner.state().objects[&plains].card_id;
    assert!(
        runner
            .act(GameAction::PlayLand {
                object_id: plains,
                card_id,
            })
            .is_err(),
        "once during each turn: the slot is spent"
    );

    let life_before = runner.state().players[0].life;
    destroy_with(&mut runner, destroy, bears);
    assert_eq!(runner.state().objects[&bears].zone, Zone::Exile);
    assert_eq!(runner.state().players[0].life, life_before + 2);
}

/// CR 305.1 + CR 611.3d: o Plains é jogado do cemitério e também ganha a
/// habilidade: destruído, vai para o exílio e P0 ganha 2 de vida.
#[test]
fn serra_paragon_plays_a_land_that_gains_the_ability() {
    let (mut runner, plains, bears, _giant, _shock, destroy) = paragon_setup();
    let card_id = runner.state().objects[&plains].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: plains,
            card_id,
        })
        .expect("the land is played from the graveyard");
    assert_eq!(runner.state().objects[&plains].zone, Zone::Battlefield);
    assert!(
        offered_cast(&runner, bears).is_none(),
        "once during each turn: the slot is spent"
    );
    let life_before = runner.state().players[0].life;
    destroy_with(&mut runner, destroy, plains);
    assert_eq!(runner.state().objects[&plains].zone, Zone::Exile);
    assert_eq!(runner.state().players[0].life, life_before + 2);
}

/// Controle: valor de mana 4 e mágica que não é permanente não são
/// oferecidos; um permanente que não veio do Serra Paragon vai para o
/// cemitério normalmente.
#[test]
fn serra_paragon_controls() {
    let (mut runner, _plains, _bears, giant, shock, destroy) = paragon_setup();
    assert!(offered_cast(&runner, giant).is_none());
    assert!(offered_cast(&runner, shock).is_none());
    let paragon = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .find(|id| runner.state().objects[id].name == "Serra Paragon")
        .expect("Serra Paragon is on the battlefield");
    let life_before = runner.state().players[0].life;
    destroy_with(&mut runner, destroy, paragon);
    assert_eq!(runner.state().objects[&paragon].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[0].life, life_before);
}

const THE_EIGHTH_DOCTOR: &str = "When The Eighth Doctor enters, mill three cards.\nOnce during each of your turns, you may play a historic land or cast a historic permanent spell from your graveyard. If you do, it gains \"If this permanent would leave the battlefield, exile it instead of putting it anywhere else.\"";

/// The Eighth Doctor em campo; no cemitério de P0 um terreno lendário, um
/// Plains comum e um artefato de {1}; na mão "Destroy target permanent." por
/// {0}; um incolor na reserva. Devolve (runner, lendário, plains, artefato, destroy).
fn eighth_doctor_setup() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        for name in LIBRARY {
            scenario.add_card_to_library_top(player, name);
        }
    }
    scenario
        .add_creature(P0, "The Eighth Doctor", 3, 3)
        .as_legendary()
        .from_oracle_text(THE_EIGHTH_DOCTOR);
    let legendary_land = {
        let mut builder = scenario.add_land_to_graveyard(P0, "Probe Legendary Ruins");
        builder.as_legendary();
        builder.id()
    };
    let plains = scenario.add_land_to_graveyard(P0, "Plains").id();
    let artifact = scenario
        .add_artifact_to_graveyard(P0, "Probe Trinket")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        })
        .id();
    let destroy = {
        let mut builder = scenario.add_spell_to_hand_from_oracle(
            P0,
            "Unmake Probe",
            true,
            "Destroy target permanent.",
        );
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        builder.id()
    };
    let mut runner = scenario.build();
    add_mana(&mut runner, ManaType::Colorless, 1);
    (runner, legendary_land, plains, artifact, destroy)
}

#[test]
fn the_eighth_doctor_parses_without_gaps() {
    let found = gaps_of_with_keywords(
        "The Eighth Doctor",
        &[],
        &["Creature"],
        &["Time Lord", "Doctor"],
        THE_EIGHTH_DOCTOR,
    );
    assert!(found.is_empty(), "lacunas: {found:?}");
}

/// CR 305.1 + CR 611.3d + CR 614.1a: o terreno lendário é jogado do cemitério
/// e ganha a substituição: destruído, vai para o exílio em vez do cemitério.
#[test]
fn the_eighth_doctor_plays_a_historic_land_that_is_exiled_instead() {
    let (mut runner, legendary_land, _plains, artifact, destroy) = eighth_doctor_setup();
    let card_id = runner.state().objects[&legendary_land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: legendary_land,
            card_id,
        })
        .expect("the historic land is played from the graveyard");
    assert_eq!(
        runner.state().objects[&legendary_land].zone,
        Zone::Battlefield
    );
    assert!(
        offered_cast(&runner, artifact).is_none(),
        "once during each turn: the slot is spent"
    );
    destroy_with(&mut runner, destroy, legendary_land);
    assert_eq!(runner.state().objects[&legendary_land].zone, Zone::Exile);
}

/// CR 601.2a + CR 611.3d + CR 614.1a: o artefato é conjurado do cemitério e,
/// destruído, vai para o exílio.
#[test]
fn the_eighth_doctor_casts_a_historic_permanent_that_is_exiled_instead() {
    let (mut runner, _legendary_land, _plains, artifact, destroy) = eighth_doctor_setup();
    cast_from_graveyard(&mut runner, artifact).expect("the graveyard cast is accepted");
    runner.resolve_top();
    assert_eq!(runner.state().objects[&artifact].zone, Zone::Battlefield);
    destroy_with(&mut runner, destroy, artifact);
    assert_eq!(runner.state().objects[&artifact].zone, Zone::Exile);
}

/// Controle: um terreno que não é histórico não pode ser jogado do cemitério.
#[test]
fn the_eighth_doctor_refuses_a_nonhistoric_land() {
    let (mut runner, _legendary_land, plains, _artifact, _destroy) = eighth_doctor_setup();
    let card_id = runner.state().objects[&plains].card_id;
    assert!(runner
        .act(GameAction::PlayLand {
            object_id: plains,
            card_id,
        })
        .is_err());
    assert_eq!(runner.state().objects[&plains].zone, Zone::Graveyard);
}
