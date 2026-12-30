//! Cartas da fila de cobertura do motor (bloco R, 17/12/2026, sessão
//! manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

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
// Loamcrafter Faun — "When this creature enters, you may discard one or more
// land cards. When you do, return up to that many target nonland permanent
// cards from your graveyard to your hand." O "one or more" não era lido.
// ---------------------------------------------------------------------------

const FAUN: &str = "When this creature enters, you may discard one or more land cards. When you do, return up to that many target nonland permanent cards from your graveyard to your hand.";

/// Conjura a Faun com 2 terrenos e 1 mágica na mão e 3 permanentes no
/// cemitério; descarta `discard` terrenos (0 = recusa). Devolve quantas
/// cartas do cemitério voltaram para a mão.
fn faun_returns(discard: usize) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let faun = s
        .add_creature_to_hand_from_oracle(P0, "Loamcrafter Faun", 4, 4, FAUN)
        .with_mana_cost(free())
        .id();
    let lands: Vec<ObjectId> = (0..2)
        .map(|i| s.add_land_to_hand(P0, &format!("Terreno {i}")).id())
        .collect();
    s.add_creature_to_hand(P0, "Criatura na mão", 1, 1);
    let grave: Vec<ObjectId> = (0..3)
        .map(|i| {
            s.add_creature_to_graveyard(P0, &format!("Morta {i}"), 2, 2)
                .id()
        })
        .collect();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, faun), "conjura");
    for _ in 0..40 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            if st.stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let actions = engine::ai_support::legal_actions(st);
        let pick = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept, .. } if *accept == (discard > 0)))
            .or_else(|| {
                actions.iter().find(|a| matches!(a, GameAction::SelectCards { cards }
                    if cards.len() == discard && cards.iter().all(|c| lands.contains(c))))
            })
            .or_else(|| {
                actions
                    .iter()
                    .filter(|a| matches!(a, GameAction::SelectTargets { .. }))
                    .max_by_key(|a| match a {
                        GameAction::SelectTargets { targets } => targets.len(),
                        _ => 0,
                    })
            })
            .or_else(|| actions.first())
            .cloned()
            .expect("an action");
        runner.act(pick).expect("ação aceita");
    }
    let st = runner.state();
    let discarded = lands
        .iter()
        .filter(|l| st.objects[*l].zone == Zone::Graveyard)
        .count();
    assert_eq!(discarded, discard, "descartou o pedido");
    grave
        .iter()
        .filter(|g| st.objects[*g].zone == Zone::Hand)
        .count()
}

#[test]
fn loamcrafter_faun_returns_up_to_the_number_discarded() {
    assert_eq!(faun_returns(2), 2);
    assert_eq!(faun_returns(1), 1);
}

#[test]
fn loamcrafter_faun_declining_returns_nothing() {
    assert_eq!(faun_returns(0), 0);
}

#[test]
fn loamcrafter_faun_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Loamcrafter Faun",
        &[],
        &["Creature"],
        &["Satyr", "Druid"],
        FAUN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Odric, Blood-Cursed — "When Odric enters, create X Blood tokens, where X is
// the number of abilities from among flying, first strike, double strike,
// deathtouch, haste, hexproof, indestructible, lifelink, menace, reach,
// trample, and vigilance found among creatures you control. (Count each
// ability only once.)"
// ---------------------------------------------------------------------------

const ODRIC: &str = "When Odric enters, create X Blood tokens, where X is the number of abilities from among flying, first strike, double strike, deathtouch, haste, hexproof, indestructible, lifelink, menace, reach, trample, and vigilance found among creatures you control. (Count each ability only once.)";

fn odric_blood(creatures: &[&[Keyword]]) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for (i, kws) in creatures.iter().enumerate() {
        let mut b = s.add_creature(P0, &format!("Criatura {i}"), 2, 2);
        for kw in kws.iter() {
            b.with_keyword(kw.clone());
        }
    }
    // Uma criatura do oponente com toque mortífero não conta ("you control").
    s.add_creature(P1, "Do oponente", 2, 2)
        .with_keyword(Keyword::Deathtouch);
    let odric = s
        .add_creature_to_hand_from_oracle(P0, "Odric", 3, 3, ODRIC)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, odric), "conjura");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Blood" && o.controller == P0)
        .count()
}

#[test]
fn odric_counts_each_listed_ability_once() {
    // voar (duas vezes), atropelar e ímpeto = 3 habilidades distintas.
    assert_eq!(
        odric_blood(&[
            &[Keyword::Flying, Keyword::Trample],
            &[Keyword::Flying, Keyword::Haste],
        ]),
        3
    );
}

#[test]
fn odric_ignores_unlisted_abilities_and_opponents() {
    assert_eq!(odric_blood(&[&[Keyword::Defender], &[]]), 0);
}

#[test]
fn odric_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Odric, Blood-Cursed",
        &[],
        &["Legendary", "Creature"],
        &["Vampire", "Soldier"],
        ODRIC,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Fumiko the Lowblood — "Fumiko the Lowblood has bushido X, where X is the
// number of attacking creatures." O bushido com X calculado virava bushido 1.
// ---------------------------------------------------------------------------

const FUMIKO: &str = "Fumiko the Lowblood has bushido X, where X is the number of attacking creatures. (Whenever this creature blocks or becomes blocked, it gets +X/+X until end of turn.)\nCreatures your opponents control attack each combat if able.";

/// Fumiko ataca (com `extra` atacantes a mais); o oponente a bloqueia se
/// `blocked`. Devolve a maior força que ela teve no combate.
fn fumiko_power(extra: usize, blocked: bool) -> i32 {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let fumiko = s
        .add_creature_from_oracle(P0, "Fumiko the Lowblood", 3, 2, FUMIKO)
        .id();
    let others: Vec<ObjectId> = (0..extra)
        .map(|i| s.add_creature(P0, &format!("Atacante {i}"), 1, 1).id())
        .collect();
    let blocker = s.add_creature(P1, "Bloqueador", 0, 10).id();
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("passa");
    let mut best = power_of(&runner, fumiko);
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain {
            return best;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: std::iter::once(fumiko)
                    .chain(others.iter().copied())
                    .map(|id| (id, AttackTarget::Player(P1)))
                    .collect(),
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: if blocked {
                    vec![(blocker, fumiko)]
                } else {
                    vec![]
                },
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("an action"),
        };
        runner.act(action).expect("ação aceita");
        best = best.max(power_of(&runner, fumiko));
    }
    panic!("não chegou à fase principal pós-combate");
}

#[test]
fn fumiko_bushido_is_the_number_of_attacking_creatures() {
    // Fumiko + 2 atacantes = 3 atacando → 3 + 3 = 6.
    assert_eq!(fumiko_power(2, true), 6);
    // Sozinha → bushido 1.
    assert_eq!(fumiko_power(0, true), 4);
}

#[test]
fn fumiko_unblocked_gets_nothing() {
    assert_eq!(fumiko_power(2, false), 3);
}

#[test]
fn fumiko_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Fumiko the Lowblood",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Samurai"],
        FUMIKO,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Underdark Rift — "{5}, {T}, Exile Underdark Rift: Roll a d10. Put target
// artifact, creature, or planeswalker into its owner's library just beneath
// the top X cards of that library, where X is the result." O "where X is the
// result" não ligava o X ao dado.
// ---------------------------------------------------------------------------

const UNDERDARK_RIFT: &str = "{T}: Add {C}.\n{5}, {T}, Exile Underdark Rift: Roll a d10. Put target artifact, creature, or planeswalker into its owner's library just beneath the top X cards of that library, where X is the result. Activate only as a sorcery.";

/// Ativa a Underdark Rift na criatura do oponente (grimório de 12). Devolve
/// (resultado do dado, cartas acima da criatura no grimório do dono).
fn underdark_rift() -> (usize, usize) {
    use engine::types::events::GameEvent;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..12).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P1, &refs);
    let rift = s
        .add_land_from_oracle(P0, "Underdark Rift", UNDERDARK_RIFT)
        .id();
    let victim = s.add_creature(P1, "Vítima", 3, 3).id();
    let mut runner = s.build();
    let index = runner.state().objects[&rift]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("RollDie"))
        .expect("a habilidade do dado");
    give_mana(&mut runner, &[ManaType::Colorless; 5]);
    let mut events = Vec::new();
    let r = runner
        .act(GameAction::ActivateAbility {
            source_id: rift,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    events.extend(r.events);
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(victim)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        events.extend(runner.act(action).expect("ação aceita").events);
    }
    let rolled = events
        .iter()
        .find_map(|e| match e {
            GameEvent::DieRolled {
                result, sides: 10, ..
            } => result.map(usize::from),
            _ => None,
        })
        .expect("rolou o d10");
    let library = &runner.state().players[1].library;
    let above = library
        .iter()
        .position(|id| *id == victim)
        .expect("a criatura foi para o grimório do dono");
    (rolled, above)
}

#[test]
fn underdark_rift_puts_it_beneath_the_rolled_number_of_cards() {
    let (rolled, above) = underdark_rift();
    assert!((1..=10).contains(&rolled));
    assert_eq!(above, rolled, "X = o resultado do dado");
}

#[test]
fn underdark_rift_has_no_gap() {
    let gaps = gaps_with_subtypes("Underdark Rift", &[], &["Land"], &[], UNDERDARK_RIFT);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// In Search of Greatness — "you may cast a permanent spell from your hand with
// mana value equal to 1 plus the greatest mana value among other permanents
// you control without paying its mana cost." O "plus <maior valor>" caía e
// sobrava "valor de mana igual a 1".
// ---------------------------------------------------------------------------

const IN_SEARCH: &str = "At the beginning of your upkeep, you may cast a permanent spell from your hand with mana value equal to 1 plus the greatest mana value among other permanents you control without paying its mana cost. If you don't, scry 1.";

/// Com o encantamento (valor 3) e outra permanente de valor 2 no campo, e na
/// mão as criaturas de `hand_mvs`, passa à manutenção seguinte e tenta
/// conjurar cada uma. Devolve os valores de mana que entraram no campo.
fn in_search_cast(hand_mvs: &[u32]) -> Vec<u32> {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..10).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P0, &refs);
    s.with_library_top(P1, &refs);
    s.add_enchantment_from_oracle(P0, "In Search of Greatness", IN_SEARCH)
        .with_mana_cost(ManaCost::generic(3));
    s.add_creature(P0, "Outra", 1, 1)
        .with_mana_cost(ManaCost::generic(2));
    let hand: Vec<(ObjectId, u32)> = hand_mvs
        .iter()
        .map(|&mv| {
            let mut b = s.add_creature_to_hand(P0, &format!("Valor {mv}"), 2, 2);
            b.with_mana_cost(ManaCost::generic(mv));
            (b.id(), mv)
        })
        .collect();
    let mut runner = s.build();
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let st = runner.state();
        if st.turn_number > start
            && st.active_player == P0
            && st.phase == Phase::Upkeep
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => {
                let legal = engine::ai_support::legal_actions(st);
                // Prefere a ação que escolhe uma carta da mão (a de maior valor).
                let pick = hand.iter().rev().find_map(|(id, _)| {
                    legal
                        .iter()
                        .find(|a| format!("{a:?}").contains(&format!("{id:?}")))
                        .cloned()
                });
                pick.unwrap_or_else(|| legal.into_iter().next().expect("ação"))
            }
        };
        if runner.act(action.clone()).is_err() {
            let fallback = engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .expect("ação");
            runner.act(fallback).expect("ação aceita");
        }
    }
    hand.iter()
        .filter(|(id, _)| runner.state().objects[id].zone == Zone::Battlefield)
        .map(|(_, mv)| *mv)
        .collect()
}

#[test]
fn in_search_of_greatness_casts_the_one_above_the_greatest() {
    // Maior entre as OUTRAS permanentes = 2 → valor 3 (não 4: o próprio
    // encantamento, de valor 3, não conta).
    assert_eq!(in_search_cast(&[3, 4]), vec![3]);
}

#[test]
fn in_search_of_greatness_ignores_other_values() {
    assert_eq!(in_search_cast(&[1, 4]), Vec::<u32>::new());
}

#[test]
fn in_search_of_greatness_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "In Search of Greatness",
        &[],
        &["Enchantment"],
        &[],
        IN_SEARCH,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Grandeur com vírgula no nome — "Discard another card named Page, Loose
// Leaf: …". O custo era cortado na vírgula do próprio nome e o pedaço
// "Loose Leaf" ficava sem leitura. Vale para Baru, Skoa, Korlash, Linessa,
// Oriss.
// ---------------------------------------------------------------------------

const PAGE: &str = "{T}: Add {C}.\nGrandeur — Discard another card named Page, Loose Leaf: Reveal cards from the top of your library until you reveal an instant or sorcery card. Put that card into your hand and the rest on the bottom of your library in a random order.";
const BARU: &str = "Whenever a Forest enters, green creatures you control get +1/+1 and gain trample until end of turn.\nGrandeur — Discard another card named Baru, Fist of Krosa: Create an X/X green Wurm creature token, where X is the number of lands you control.";

/// Ativa o Grandeur de `name` tendo na mão uma carta chamada `in_hand`.
/// Devolve se a ativação foi aceita, e o runner depois de resolver.
fn grandeur(
    name: &str,
    oracle: &str,
    in_hand: &str,
    setup: impl FnOnce(&mut GameScenario),
) -> (bool, GameRunner, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    setup(&mut s);
    let source = s.add_creature_from_oracle(P0, name, 2, 2, oracle).id();
    let copy = s.add_creature_to_hand(P0, in_hand, 2, 2).id();
    let mut runner = s.build();
    let index = runner.state().objects[&source]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Discard"))
        .expect("a habilidade de Grandeur");
    let accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok();
    if accepted {
        for _ in 0..40 {
            let st = runner.state();
            if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
                break;
            }
            let action = match &st.waiting_for {
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                _ => engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("ação"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    (accepted, runner, copy)
}

#[test]
fn page_loose_leaf_grandeur_finds_the_instant() {
    let mut instant = ObjectId(0);
    let (accepted, runner, copy) = grandeur("Page, Loose Leaf", PAGE, "Page, Loose Leaf", |s| {
        instant = s.add_spell_to_library_top(P0, "Mágica", true).id();
        s.add_land_to_library_top(P0, "Terreno A");
        s.add_land_to_library_top(P0, "Terreno B");
    });
    assert!(accepted, "descarta a outra Page");
    assert_eq!(runner.state().objects[&copy].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&instant].zone, Zone::Hand);
}

#[test]
fn page_loose_leaf_grandeur_needs_a_card_with_its_name() {
    let (accepted, runner, copy) = grandeur("Page, Loose Leaf", PAGE, "Loose Leaf", |_| {});
    assert!(!accepted, "carta de outro nome não paga o custo");
    assert_eq!(runner.state().objects[&copy].zone, Zone::Hand);
}

#[test]
fn baru_grandeur_makes_a_wurm_the_size_of_your_lands() {
    let (accepted, runner, _) = grandeur("Baru, Fist of Krosa", BARU, "Baru, Fist of Krosa", |s| {
        for i in 0..3 {
            s.add_land(P0, &format!("Terra {i}"));
        }
    });
    assert!(accepted);
    let wurm = runner
        .state()
        .objects
        .values()
        .find(|o| o.zone == Zone::Battlefield && o.name.contains("Wurm"))
        .map(|o| o.id)
        .expect("criou o Wurm");
    assert_eq!(power_of(&runner, wurm), 3);
}

#[test]
fn grandeur_comma_names_have_no_gap() {
    for (name, oracle) in [("Page, Loose Leaf", PAGE), ("Baru, Fist of Krosa", BARU)] {
        let gaps = gaps_with_subtypes(name, &[], &["Legendary", "Creature"], &[], oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}

const SKOA: &str = "When Skoa enters, it deals 4 damage to any target.\nGrandeur — Discard another card named Skoa, Embermage, Sacrifice two Mountains: Skoa deals 4 damage to any target.";

/// Skoa com `mountains` Montanhas: descarta a outra Skoa, sacrifica duas e
/// causa 4 ao oponente. Devolve (aceita, vida do oponente, Montanhas no campo).
fn skoa(mountains: usize) -> (bool, i32, usize) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for _ in 0..mountains {
        s.add_basic_land(P0, ManaColor::Red);
    }
    let source = s
        .add_creature_from_oracle(P0, "Skoa, Embermage", 4, 4, SKOA)
        .id();
    s.add_creature_to_hand(P0, "Skoa, Embermage", 4, 4);
    let mut runner = s.build();
    let index = runner.state().objects[&source]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Discard"))
        .expect("a habilidade de Grandeur");
    let accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok();
    if accepted {
        for _ in 0..40 {
            let st = runner.state();
            if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
                break;
            }
            let action = match &st.waiting_for {
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                },
                _ => engine::ai_support::legal_actions(st)
                    .into_iter()
                    .next()
                    .expect("ação"),
            };
            runner.act(action).expect("ação aceita");
        }
    }
    let lands = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Mountain")
        .count();
    (accepted, runner.state().players[1].life, lands)
}

#[test]
fn skoa_grandeur_discards_sacrifices_two_mountains_and_deals_four() {
    assert_eq!(skoa(3), (true, 16, 1));
}

#[test]
fn skoa_grandeur_needs_two_mountains() {
    let (accepted, life, lands) = skoa(1);
    assert!(
        !accepted || (life == 20 && lands == 1),
        "{accepted} {life} {lands}"
    );
}

#[test]
fn skoa_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Skoa, Embermage",
        &[],
        &["Legendary", "Creature"],
        &[],
        SKOA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Nelly Borca, Impulsive Accuser — "Whenever one or more creatures an opponent
// controls deal combat damage to one or more of your opponents, you and the
// controller of those creatures each draw a card." O "controller of those
// creatures" não tinha leitura.
// ---------------------------------------------------------------------------

const NELLY: &str = "Vigilance\nWhenever Nelly Borca attacks, suspect target creature. Then goad all suspected creatures. (A suspected creature has menace and can't block.)\nWhenever one or more creatures an opponent controls deal combat damage to one or more of your opponents, you and the controller of those creatures each draw a card.";

/// Mesa de três: no turno do jogador 1, a criatura dele ataca `defender`.
/// Devolve quantas cartas cada jogador comprou.
fn nelly_draws(defender: engine::types::player::PlayerId) -> [usize; 3] {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerId;
    let mut s = GameScenario::new_n_player(3, 7);
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..6).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    for p in 0..3u8 {
        s.with_library_top(PlayerId(p), &refs);
    }
    s.add_creature_from_oracle(P0, "Nelly Borca", 3, 3, NELLY);
    let attacker = s.add_creature(P1, "Atacante", 2, 2).id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let hands = |r: &GameRunner| [0, 1, 2].map(|p| r.state().players[p].hand.len());
    let before = hands(&runner);
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(attacker, AttackTarget::Player(defender))],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let after = hands(&runner);
    [0, 1, 2].map(|p| after[p] - before[p])
}

#[test]
fn nelly_borca_you_and_the_attacking_controller_draw() {
    use engine::types::player::PlayerId;
    // O jogador 1 bate no jogador 2 (oponente da Nelly): Nelly e o 1 compram.
    assert_eq!(nelly_draws(PlayerId(2)), [1, 1, 0]);
}

#[test]
fn nelly_borca_damage_to_you_draws_nothing() {
    assert_eq!(nelly_draws(P0), [0, 0, 0]);
}

#[test]
fn nelly_borca_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Nelly Borca, Impulsive Accuser",
        &["Vigilance"],
        &["Legendary", "Creature"],
        &["Human", "Detective"],
        NELLY,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Etrata, the Silencer — "That player loses the game if they own three or more
// exiled cards with hit counters on them." O "if they own …" caía e o primeiro
// golpe já fazia o jogador perder.
// ---------------------------------------------------------------------------

const ETRATA: &str = "Etrata can't be blocked.\nWhenever Etrata deals combat damage to a player, exile target creature that player controls and put a hit counter on that card. That player loses the game if they own three or more exiled cards with hit counters on them. Etrata's owner shuffles Etrata into their library.";

/// Etrata bate no oponente que já tem `already` cartas exiladas com marcador
/// de golpe. Devolve se o oponente perdeu.
fn etrata_hit(already: usize) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..4).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P0, &refs);
    s.with_library_top(P1, &refs);
    let etrata = s
        .add_creature_from_oracle(P0, "Etrata, the Silencer", 3, 5, ETRATA)
        .id();
    let victim = s.add_creature(P1, "Vítima", 2, 2).id();
    for i in 0..already {
        let id = s
            .add_creature_to_exile(P1, &format!("Golpeado {i}"), 1, 1)
            .id();
        s.with_counter(id, CounterType::Generic("hit".into()), 1);
    }
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("passa");
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain || st.players[1].is_eliminated {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(etrata, AttackTarget::Player(P1))],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(victim)),
                }
            }
            WaitingFor::GameOver { .. } => break,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        if runner.act(action).is_err() {
            break;
        }
    }
    assert_eq!(
        runner.state().objects[&victim].zone,
        Zone::Exile,
        "a vítima foi exilada"
    );
    runner.state().players[1].is_eliminated
        || matches!(runner.state().waiting_for, WaitingFor::GameOver { .. })
}

#[test]
fn etrata_third_hit_makes_the_player_lose() {
    assert!(etrata_hit(2));
}

#[test]
fn etrata_first_hit_does_not_end_the_game() {
    assert!(!etrata_hit(0));
}

#[test]
fn etrata_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Etrata, the Silencer",
        &[],
        &["Legendary", "Creature"],
        &["Vampire", "Assassin"],
        ETRATA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// The Millennium Calendar — "Whenever you untap one or more permanents during
// your untap step, put that many time counters on ~." A carta jogava; o aviso
// de quantidade engolida vinha do "Double the number of time counters" (o
// verificador só isentava "+1/+1 counters").
// ---------------------------------------------------------------------------

const CALENDAR: &str = "Whenever you untap one or more permanents during your untap step, put that many time counters on The Millennium Calendar.\n{2}, {T}: Double the number of time counters on The Millennium Calendar.\nWhen there are 1,000 or more time counters on The Millennium Calendar, sacrifice it and each opponent loses 1,000 life.";

/// Passa até a manutenção seguinte com `tapped` permanentes viradas.
/// Devolve os marcadores de tempo da Calendar.
fn calendar_time_counters(tapped_count: usize) -> u32 {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..6).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P0, &refs);
    s.with_library_top(P1, &refs);
    let cal = s
        .add_artifact_from_oracle(P0, "The Millennium Calendar", CALENDAR)
        .id();
    let tapped: Vec<ObjectId> = (0..tapped_count)
        .map(|i| s.add_creature(P0, &format!("Virada {i}"), 1, 1).id())
        .collect();
    let mut runner = s.build();
    for id in &tapped {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let st = runner.state();
        if st.turn_number > start + 1
            && st.active_player == P0
            && st.phase == Phase::Upkeep
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação");
    }
    runner.state().objects[&cal]
        .counters
        .get(&CounterType::Time)
        .copied()
        .unwrap_or(0)
}

#[test]
fn millennium_calendar_counts_the_permanents_untapped() {
    assert_eq!(calendar_time_counters(3), 3);
}

#[test]
fn millennium_calendar_nothing_tapped_adds_nothing() {
    assert_eq!(calendar_time_counters(0), 0);
}

#[test]
fn millennium_calendar_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "The Millennium Calendar",
        &[],
        &["Legendary", "Artifact"],
        &[],
        CALENDAR,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Woolly Razorback — "As long as ~ has an ice counter on it, prevent all combat
// damage it would deal and it has defender." A conjunção fazia a frase toda
// cair (a prevenção recusa o "and it has").
// ---------------------------------------------------------------------------

const RAZORBACK: &str = "This creature enters with three ice counters on it.\nAs long as this creature has an ice counter on it, prevent all combat damage it would deal and it has defender.\nWhenever this creature blocks, remove an ice counter from it.";

/// O atacante 2/2 do jogador 1 é bloqueado pela Razorback com `ice` marcadores
/// de gelo. Devolve se o atacante morreu.
fn razorback_block_kills(ice: u32) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let razorback = s
        .add_creature_from_oracle(P0, "Woolly Razorback", 7, 7, RAZORBACK)
        .id();
    s.with_counter(razorback, CounterType::Generic("ice".into()), ice);
    let attacker = s.add_creature(P1, "Atacante", 2, 2).id();
    let mut runner = s.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(attacker, AttackTarget::Player(P0))],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![(razorback, attacker)],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    runner.state().objects[&attacker].zone != Zone::Battlefield
}

#[test]
fn woolly_razorback_with_ice_deals_no_combat_damage() {
    assert!(
        !razorback_block_kills(2),
        "com gelo restante, o dano é prevenido"
    );
}

#[test]
fn woolly_razorback_last_ice_counter_removed_deals_damage() {
    assert!(
        razorback_block_kills(1),
        "o bloqueio tira o último marcador e o dano passa"
    );
}

#[test]
fn woolly_razorback_with_ice_has_defender() {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let id = s
        .add_creature_from_oracle(P0, "Woolly Razorback", 7, 7, RAZORBACK)
        .id();
    s.with_counter(id, CounterType::Generic("ice".into()), 1);
    let mut runner = s.build();
    runner.act(GameAction::PassPriority).expect("passa");
    assert!(runner.state().objects[&id]
        .keywords
        .contains(&Keyword::Defender));
}

#[test]
fn woolly_razorback_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Woolly Razorback",
        &[],
        &["Creature"],
        &["Boar", "Beast"],
        RAZORBACK,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Karai, Future of the Foot — "If her sneak cost was paid this turn, instead
// return that card to the battlefield." A carta jogava (a condição compara o
// turno); o aviso de "neste turno" engolido era falso.
// ---------------------------------------------------------------------------

const KARAI: &str = "Sneak {2}{W}{B} (You may cast this spell for {2}{W}{B} if you also return an unblocked attacker you control to hand during the declare blockers step. She enters tapped and attacking.)\nWhenever Karai deals combat damage to a player, return target creature card from your graveyard to your hand. If her sneak cost was paid this turn, instead return that card to the battlefield.";

/// Karai ataca com o sneak marcado no turno `sneak_turn_offset` atrás (None =
/// sem sneak). Devolve a zona da criatura do cemitério depois do combate.
fn karai_returns_to(sneak_turn_offset: Option<u32>) -> Zone {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::{CastVariantPaid, TargetRef};
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let karai = s
        .add_creature_from_oracle(P0, "Karai, Future of the Foot", 3, 3, KARAI)
        .id();
    let dead = s.add_creature_to_graveyard(P0, "Morta", 2, 2).id();
    let mut runner = s.build();
    if let Some(back) = sneak_turn_offset {
        let turn = runner.state().turn_number - back;
        runner
            .state_mut()
            .objects
            .get_mut(&karai)
            .unwrap()
            .cast_variant_paid = Some((CastVariantPaid::Sneak, turn));
    }
    runner.act(GameAction::PassPriority).expect("passa");
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![(karai, AttackTarget::Player(P1))],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(dead)),
                }
            }
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    runner.state().objects[&dead].zone
}

#[test]
fn karai_sneak_this_turn_returns_to_the_battlefield() {
    assert_eq!(karai_returns_to(Some(0)), Zone::Battlefield);
}

#[test]
fn karai_sneak_on_an_earlier_turn_returns_to_hand() {
    assert_eq!(karai_returns_to(Some(1)), Zone::Hand);
    assert_eq!(karai_returns_to(None), Zone::Hand);
}

#[test]
fn karai_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Karai, Future of the Foot",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Ninja"],
        KARAI,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Jaya Ballard — "−8: You get an emblem with "You may cast instant and
// sorcery spells from your graveyard. If a spell cast this way would be put
// into your graveyard, exile it instead."" O emblema já guardava o exílio; o
// verificador não olhava as estáticas do emblema e marcava a lacuna.
// ---------------------------------------------------------------------------

const JAYA: &str = "+1: Add {R}{R}{R}. Spend this mana only to cast instant or sorcery spells.\n+1: Discard up to three cards, then draw that many cards.\n−8: You get an emblem with \"You may cast instant and sorcery spells from your graveyard. If a spell cast this way would be put into your graveyard, exile it instead.\"";

/// Com (`emblem`) ou sem o −8 da Jaya, tenta conjurar uma instantânea do
/// cemitério. Devolve (conjurou, zona final da instantânea).
fn jaya_emblem_cast(emblem: bool) -> (bool, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let names: Vec<String> = (0..4).map(|i| format!("G{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    s.with_library_top(P0, &refs);
    let jaya = s
        .add_planeswalker_from_oracle(P0, "Jaya Ballard", "Jaya", 8, JAYA)
        .id();
    let instant = s
        .add_spell_to_graveyard(P0, "Instantânea", true)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if emblem {
        let index = runner.state().objects[&jaya]
            .abilities
            .iter()
            .position(|a| format!("{a:?}").contains("CreateEmblem"))
            .expect("o −8");
        runner
            .act(GameAction::ActivateAbility {
                source_id: jaya,
                ability_index: index,
                payment_mode: Default::default(),
            })
            .expect("ativa o −8");
        runner.advance_until_stack_empty();
    }
    let cast = try_cast(&mut runner, instant);
    if cast {
        runner.advance_until_stack_empty();
    }
    (cast, runner.state().objects[&instant].zone)
}

#[test]
fn jaya_emblem_casts_from_graveyard_and_exiles() {
    assert_eq!(jaya_emblem_cast(true), (true, Zone::Exile));
}

#[test]
fn jaya_without_emblem_cannot_cast_from_graveyard() {
    assert_eq!(jaya_emblem_cast(false), (false, Zone::Graveyard));
}

#[test]
fn jaya_ballard_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Jaya Ballard",
        &[],
        &["Legendary", "Planeswalker"],
        &["Jaya"],
        JAYA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Grell Philosopher — "… each Horror you control gains all activated abilities
// of target artifact an opponent controls until end of turn. You may spend
// blue mana as though it were mana of any color to activate those abilities."
// A permissão de gasto já era guardada; o aviso de "you may" engolido era falso.
// ---------------------------------------------------------------------------

const GRELL: &str = "Aberrant Tinkering — When this creature enters and at the beginning of your upkeep, each Horror you control gains all activated abilities of target artifact an opponent controls until end of turn. You may spend blue mana as though it were mana of any color to activate those abilities.";

/// Grell entra com o artefato do oponente "{R}: You gain 1 life." em campo e
/// uma Ilha. Devolve (vida ganha pela Grell usando a Ilha, a criatura comum
/// ganhou a habilidade).
fn grell_borrows() -> (i32, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_artifact_from_oracle(P1, "Talismã", "{R}: You gain 1 life.");
    s.add_basic_land(P0, engine::types::mana::ManaColor::Blue);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let grell = s
        .add_creature_to_hand_from_oracle(P0, "Grell Philosopher", 1, 4, GRELL)
        .with_subtypes(vec!["Horror"])
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, grell), "conjura");
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let bear_has = runner.state().objects[&bear]
        .abilities
        .iter()
        .any(|a| format!("{a:?}").contains("GainLife"));
    let life = runner.state().players[0].life;
    let index = runner.state().objects[&grell]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("GainLife"))
        .expect("a Grell ganhou a habilidade do artefato");
    runner
        .act(GameAction::ActivateAbility {
            source_id: grell,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa pagando com a Ilha");
    runner.advance_until_stack_empty();
    (runner.state().players[0].life - life, bear_has)
}

#[test]
fn grell_pays_the_borrowed_ability_with_blue() {
    assert_eq!(grell_borrows(), (1, false));
}

#[test]
fn grell_philosopher_has_no_gap() {
    let gaps = gaps_with_subtypes("Grell Philosopher", &[], &["Creature"], &["Horror"], GRELL);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Nephalia Academy — "If a spell or ability an opponent controls causes you
// to discard a card, you may reveal that card and put it on top of your library
// instead of putting it anywhere else." Era lida como uma mágica solta, sem
// substituição: o descarte ia para o cemitério.
// ---------------------------------------------------------------------------

const NEPHALIA: &str = "If a spell or ability an opponent controls causes you to discard a card, you may reveal that card and put it on top of your library instead of putting it anywhere else.\n{T}: Add {C}.";

/// P0 conjura "Target player discards a card." mirando `victim`, que controla
/// a Nephalia Academy e tem uma carta na mão. Devolve a zona da carta e se ela
/// ficou no topo do grimório.
fn nephalia_discard(victim: engine::types::player::PlayerId) -> (Zone, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_land_from_oracle(victim, "Nephalia Academy", NEPHALIA);
    let card = s.add_creature_to_hand(victim, "Carta", 1, 1).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Descarte", false, "Target player discards a card.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.cast(spell).target_player(victim).commit();
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::ReplacementChoice { candidates, .. } => {
                let index = candidates
                    .iter()
                    .position(|c| c.description != "Decline")
                    .expect("aceitar a Nephalia");
                runner
                    .act(GameAction::ChooseReplacement { index })
                    .expect("aceita");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => answer_prompts(&mut runner),
        }
    }
    let st = runner.state();
    let zone = st.objects[&card].zone;
    // `library[0]` é o topo (convenção de `zones.rs`).
    let on_top = st.players[victim.0 as usize].library.front() == Some(&card);
    (zone, on_top)
}

#[test]
fn nephalia_puts_the_opponent_discard_on_top() {
    assert_eq!(nephalia_discard(P1), (Zone::Library, true));
}

#[test]
fn nephalia_ignores_your_own_discard() {
    assert_eq!(nephalia_discard(P0).0, Zone::Graveyard);
}

#[test]
fn nephalia_academy_has_no_gap() {
    let gaps = gaps_with_subtypes("Nephalia Academy", &[], &["Land"], &[], NEPHALIA);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Draco — "At the beginning of your upkeep, sacrifice this creature unless you
// pay {10}. This cost is reduced by {2} for each basic land type among lands
// you control." A redução sumia: o custo ficava fixo em {10}.
// ---------------------------------------------------------------------------

const DRACO: &str = "Domain — This spell costs {2} less to cast for each basic land type among lands you control.\nFlying\nDomain — At the beginning of your upkeep, sacrifice this creature unless you pay {10}. This cost is reduced by {2} for each basic land type among lands you control.";

/// Manutenção de P0 com o Draco e os terrenos básicos `lands`. P0 tenta pagar.
/// Devolve (o Draco ficou, terrenos virados).
fn draco_upkeep(lands: &[engine::types::mana::ManaColor]) -> (bool, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::Untap);
    s.with_library_top(P0, &["Filler", "Filler"]);
    s.with_library_top(P1, &["Filler", "Filler"]);
    let ids: Vec<_> = lands.iter().map(|c| s.add_basic_land(P0, *c)).collect();
    let draco = s.add_creature_from_oracle(P0, "Draco", 9, 9, DRACO).id();
    let mut runner = s.build();
    runner.pass_both_players();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::UnlessPayment { .. } => {
                if runner.act(GameAction::PayUnlessCost { pay: true }).is_err() {
                    runner
                        .act(GameAction::PayUnlessCost { pay: false })
                        .expect("recusa");
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => answer_prompts(&mut runner),
        }
    }
    let st = runner.state();
    let tapped = ids.iter().filter(|id| st.objects[id].tapped).count();
    (st.objects[&draco].zone == Zone::Battlefield, tapped)
}

#[test]
fn draco_upkeep_costs_two_with_four_basic_types() {
    use engine::types::mana::ManaColor;
    let lands = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
    ];
    // {10} − 4×{2} = {2}: paga com dois terrenos e o Draco fica.
    assert_eq!(draco_upkeep(&lands), (true, 2));
}

#[test]
fn draco_upkeep_with_one_basic_type_is_too_expensive() {
    use engine::types::mana::ManaColor;
    let lands = [ManaColor::White; 4];
    // {10} − {2} = {8} com quatro Planícies: não paga e sacrifica.
    assert_eq!(draco_upkeep(&lands).0, false);
}

#[test]
fn draco_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Draco",
        &["Flying"],
        &["Artifact", "Creature"],
        &["Dragon"],
        DRACO,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Khârn the Betrayer — "If damage would be dealt to Khârn the Betrayer,
// prevent that damage and an opponent of your choice gains control of it." /
// "When you lose control of Khârn the Betrayer, draw two cards."
// ---------------------------------------------------------------------------

const KHARN: &str = "Berzerker — Khârn the Betrayer attacks or blocks each combat if able.\nSigil of Corruption — When you lose control of Khârn the Betrayer, draw two cards.\nThe Betrayer — If damage would be dealt to Khârn the Betrayer, prevent that damage and an opponent of your choice gains control of it.";

/// P0 conjura "~ deals 3 damage to any target." em `target` (o Khârn ou o
/// oponente). Devolve (controlador do Khârn, dano marcado nele, cartas
/// compradas por P0).
fn kharn_takes_damage(hit_kharn: bool) -> (engine::types::player::PlayerId, u32, usize) {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["C1", "C2", "C3"]);
    let kharn = s
        .add_creature_from_oracle(P0, "Khârn the Betrayer", 5, 1, KHARN)
        .id();
    let bolt = s
        .add_spell_to_hand_from_oracle(P0, "Raio", true, "Raio deals 3 damage to any target.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let hand = hand_size(&runner, P0);
    let card_id = runner.state().objects[&bolt].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        let target = if hit_kharn {
            TargetRef::Object(kharn)
        } else {
            TargetRef::Player(P1)
        };
        runner
            .act(GameAction::SelectTargets {
                targets: vec![target],
            })
            .expect("alvo");
    }
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let st = runner.state();
    // A mão perdeu o Raio (−1).
    let drawn = hand_size(&runner, P0) + 1 - hand;
    (
        st.objects[&kharn].controller,
        st.objects[&kharn].damage_marked,
        drawn,
    )
}

#[test]
fn kharn_prevents_the_damage_and_changes_hands() {
    assert_eq!(kharn_takes_damage(true), (P1, 0, 2));
}

#[test]
fn kharn_stays_when_the_damage_goes_elsewhere() {
    assert_eq!(kharn_takes_damage(false), (P0, 0, 0));
}

#[test]
fn kharn_the_betrayer_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Khârn the Betrayer",
        &[],
        &["Legendary", "Creature"],
        &["Astartes", "Berserker"],
        KHARN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Diligent Farmhand — "If this card is in a graveyard, effects from spells
// named Muscle Burst count it as a card named Muscle Burst." O motor já
// contava o apelido; a cobertura marcava a estática como desconhecida.
// ---------------------------------------------------------------------------

const FARMHAND: &str = "{1}{G}, Sacrifice this creature: Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.\nIf this card is in a graveyard, effects from spells named Muscle Burst count it as a card named Muscle Burst.";
const MUSCLE_BURST: &str = "Target creature gets +X/+X until end of turn, where X is 3 plus the number of cards named Muscle Burst in all graveyards.";

/// Muscle Burst num 1/1 com (ou sem) a Diligent Farmhand no cemitério.
/// Devolve o poder final.
fn muscle_burst_power(farmhand_in_graveyard: bool) -> i32 {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "Urso", 1, 1).id();
    if farmhand_in_graveyard {
        s.add_creature_to_graveyard(P0, "Diligent Farmhand", 1, 1)
            .from_oracle_text(FARMHAND);
    } else {
        s.add_creature_to_graveyard(P0, "Outra", 1, 1);
    }
    let burst = s
        .add_spell_to_hand_from_oracle(P0, "Muscle Burst", true, MUSCLE_BURST)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&burst].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: burst,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(bear)],
            })
            .expect("alvo");
    }
    runner.advance_until_stack_empty();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&bear].power.unwrap_or_default()
}

#[test]
fn farmhand_counts_as_muscle_burst_in_the_graveyard() {
    // 1 + (3 + 1 Farmhand) = 5.
    assert_eq!(muscle_burst_power(true), 5);
    // Controle: sem a Farmhand, 1 + 3 = 4.
    assert_eq!(muscle_burst_power(false), 4);
}

#[test]
fn diligent_farmhand_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Diligent Farmhand",
        &[],
        &["Creature"],
        &["Human", "Druid"],
        FARMHAND,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Crypsis — "Target creature you control gains protection from creatures your
// opponents control until end of turn. Untap it." A qualidade "criaturas que
// os oponentes controlam" era recusada e a proteção não fazia nada.
// ---------------------------------------------------------------------------

const CRYPSIS: &str = "Target creature you control gains protection from creatures your opponents control until end of turn. Untap it.";

/// O Urso de P0 (com ou sem a Crypsis) ataca; P1 tenta bloquear com o Ogro.
/// Devolve (o bloqueio foi aceito, vida de P1 depois do combate).
fn crypsis_block(cast: bool) -> (bool, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let bear = s.add_creature(P0, "Urso", 2, 2).id();
    let ogre = s.add_creature(P1, "Ogro", 3, 3).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Crypsis", true, CRYPSIS)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if cast {
        let card_id = runner.state().objects[&spell].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: spell,
                card_id,
                targets: Vec::new(),
                payment_mode: Default::default(),
            })
            .expect("conjura");
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) {
            runner
                .act(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(bear)],
                })
                .expect("alvo");
        }
        runner.advance_until_stack_empty();
    }
    let life = runner.state().players[1].life;
    runner.act(GameAction::PassPriority).expect("passa");
    let mut blocked = false;
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![(bear, AttackTarget::Player(P1))],
                        bands: vec![],
                    })
                    .expect("ataca");
            }
            WaitingFor::DeclareBlockers { .. } => {
                let tried = runner.act(GameAction::DeclareBlockers {
                    assignments: vec![(ogre, bear)],
                });
                blocked = tried.is_ok();
                if !blocked {
                    runner
                        .act(GameAction::DeclareBlockers {
                            assignments: vec![],
                        })
                        .expect("sem bloqueio");
                }
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => answer_prompts(&mut runner),
        }
    }
    (blocked, life - runner.state().players[1].life)
}

#[test]
fn crypsis_keeps_opponent_creatures_from_blocking() {
    assert_eq!(crypsis_block(true), (false, 2));
}

#[test]
fn without_crypsis_the_ogre_blocks() {
    assert_eq!(crypsis_block(false), (true, 0));
}

#[test]
fn crypsis_has_no_gap() {
    let gaps = gaps_with_subtypes("Crypsis", &[], &["Instant"], &[], CRYPSIS);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Jace Reawakened — "You can't cast Jace Reawakened during your first, second,
// or third turns of the game." A restrição já era lida; a contagem de linhas
// não trocava o nome da carta por "~" e acusava a linha como perdida.
// ---------------------------------------------------------------------------

const JACE_REAWAKENED: &str = "You can't cast Jace Reawakened during your first, second, or third turns of the game.\n[+1]: Draw a card, then discard a card.\n[+1]: You may exile a nonland card with mana value 3 or less from your hand. If you do, it becomes plotted.\n[−6]: Until end of turn, whenever you cast a spell, copy it. You may choose new targets for the copy.";

/// Tenta conjurar o Jace no turno `turns_taken` do jogador.
fn jace_castable(turns_taken: u32) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jace = s
        .add_spell_to_hand_from_oracle(P0, "Jace Reawakened", false, JACE_REAWAKENED)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner.state_mut().players[0].turns_taken = turns_taken;
    try_cast(&mut runner, jace)
}

#[test]
fn jace_reawakened_waits_until_your_fourth_turn() {
    assert!(!jace_castable(3), "no terceiro turno não pode");
    assert!(jace_castable(4), "no quarto turno pode");
}

#[test]
fn jace_reawakened_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Jace Reawakened",
        &[],
        &["Legendary", "Planeswalker"],
        &["Jace"],
        JACE_REAWAKENED,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Belt of Giant Strength — "Equip {10}. This ability costs {X} less to
// activate, where X is the power of the creature it targets." A redução não
// era lida e o custo do equipar virava duas lacunas.
// ---------------------------------------------------------------------------

const BELT: &str = "Equipped creature has base power and toughness 10/10.\nEquip {10}. This ability costs {X} less to activate, where X is the power of the creature it targets.";

/// Com quatro Florestas, tenta equipar o Belt numa criatura `power`/`power`.
/// Devolve (equipou, terrenos virados).
fn belt_equip(power: i32) -> (bool, usize) {
    belt_equip_text(power, BELT)
}

fn belt_equip_text(power: i32, text: &str) -> (bool, usize) {
    use engine::types::ability::TargetRef;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lands: Vec<_> = (0..4)
        .map(|_| s.add_basic_land(P0, ManaColor::Green))
        .collect();
    let creature = s.add_creature(P0, "Alvo", power, power).id();
    let belt = s
        .add_artifact_from_oracle(P0, "Belt of Giant Strength", text)
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = s.build();
    let index = runner.state().objects[&belt]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Attach"))
        .expect("o equipar");
    let activated = runner
        .act(GameAction::ActivateAbility {
            source_id: belt,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok();
    let mut ok = activated;
    if ok
        && matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
    {
        ok = runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(creature)],
            })
            .is_ok();
    }
    if ok {
        runner.advance_until_stack_empty();
    }
    let st = runner.state();
    let equipped = matches!(st.objects[&belt].attached_to, Some(engine::types::object_data::AttachTarget::Object(id)) if id == creature);
    let tapped = lands.iter().filter(|id| st.objects[id].tapped).count();
    (equipped, tapped)
}

#[test]
fn belt_costs_four_on_a_six_power_creature() {
    assert_eq!(belt_equip(6), (true, 4));
}

#[test]
fn belt_is_too_expensive_on_a_one_power_creature() {
    assert_eq!(belt_equip(1).0, false);
}

#[test]
fn belt_of_giant_strength_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Belt of Giant Strength",
        &[],
        &["Artifact"],
        &["Equipment"],
        BELT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Master of Predicaments — "choose a card in your hand. That player guesses
// whether the card's mana value is greater than 4. If the player guessed
// wrong, you may cast the card without paying its mana cost." "That player",
// "the card's" e "If the player guessed" não eram lidos (o chute nem
// acontecia) e "cast the card" virava "lance qualquer carta".
// ---------------------------------------------------------------------------

const MASTER_OF_PREDICAMENTS: &str = "Whenever this creature deals combat damage to a player, choose a card in your hand. That player guesses whether the card's mana value is greater than 4. If the player guessed wrong, you may cast the card without paying its mana cost.";

/// O Master ataca P1 com um Colosso (valor de mana 6) na mão de P0; P1 chuta
/// `guess`. Devolve (quem chutou, o Colosso entrou no campo).
fn master_guess(guess: &str) -> (Option<engine::types::player::PlayerId>, bool) {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let master = s
        .add_creature_from_oracle(P0, "Master of Predicaments", 2, 2, MASTER_OF_PREDICAMENTS)
        .id();
    let colossus = s
        .add_spell_to_hand_from_oracle(P0, "Colosso", false, "")
        .id();
    let mut runner = s.build();
    {
        let obj = runner.state_mut().objects.get_mut(&colossus).unwrap();
        obj.card_types.core_types = vec![engine::types::card_type::CoreType::Creature];
        obj.power = Some(6);
        obj.toughness = Some(6);
        obj.base_power = Some(6);
        obj.base_toughness = Some(6);
        obj.mana_cost = engine::types::mana::ManaCost::generic(6);
    }
    runner.act(GameAction::PassPriority).expect("passa");
    let mut guesser = None;
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![(master, AttackTarget::Player(P1))],
                        bands: vec![],
                    })
                    .expect("ataca");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("sem bloqueio");
            }
            WaitingFor::OpponentGuess { player, .. } => {
                guesser = Some(player);
                runner
                    .act(GameAction::ChooseOption {
                        choice: guess.to_string(),
                    })
                    .expect("chuta");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let accept = actions
                    .iter()
                    .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
                    .cloned();
                let Some(a) = accept.or_else(|| actions.into_iter().next()) else {
                    break;
                };
                runner.act(a).expect("responde");
            }
        }
    }
    let on_battlefield = runner.state().objects[&colossus].zone == Zone::Battlefield;
    (guesser, on_battlefield)
}

#[test]
fn master_of_predicaments_casts_on_a_wrong_guess() {
    assert_eq!(master_guess("not greater"), (Some(P1), true));
}

#[test]
fn master_of_predicaments_keeps_the_card_on_a_right_guess() {
    assert_eq!(master_guess("greater"), (Some(P1), false));
}

#[test]
fn master_of_predicaments_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Master of Predicaments",
        &["Flying"],
        &["Creature"],
        &["Sphinx"],
        MASTER_OF_PREDICAMENTS,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Dovin Baan — [−7]: emblema com "Your opponents can't untap more than two
// permanents during their untap steps." O "Your opponents" não era lido (só
// "Players") e o teto de desvirar não lia emblemas na zona de comando.
// ---------------------------------------------------------------------------

const DOVIN_EMBLEM: &str = "You get an emblem with \"Your opponents can't untap more than two permanents during their untap steps.\"";

/// P0 (com ou sem o emblema) passa o turno; P1 tem quatro terrenos virados. No
/// turno seguinte de P0, quatro terrenos dele também estavam virados.
/// Devolve (terrenos de P1 desvirados, terrenos de P0 desvirados).
fn dovin_untaps(emblem: bool) -> (usize, usize) {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let theirs: Vec<_> = (0..4)
        .map(|_| s.add_basic_land(P1, ManaColor::Red))
        .collect();
    let mine: Vec<_> = (0..4)
        .map(|_| s.add_basic_land(P0, ManaColor::Blue))
        .collect();
    s.with_library_top(P0, &["Carta A", "Carta B", "Carta C"]);
    s.with_library_top(P1, &["Carta D", "Carta E", "Carta F"]);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Dovin Baan Emblem", false, DOVIN_EMBLEM)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if emblem {
        assert!(try_cast(&mut runner, spell), "conjura");
        runner.advance_until_stack_empty();
    }
    for id in theirs.iter().chain(mine.iter()) {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    let untapped = |runner: &GameRunner, ids: &[ObjectId]| {
        ids.iter()
            .filter(|id| !runner.state().objects[id].tapped)
            .count()
    };
    let mut theirs_count = None;
    for _ in 0..400 {
        let st = runner.state();
        if theirs_count.is_none() && st.active_player == P1 && st.phase == Phase::Upkeep {
            theirs_count = Some(untapped(&runner, &theirs));
            for id in &theirs {
                runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
            }
        }
        let st = runner.state();
        if theirs_count.is_some() && st.active_player == P0 && st.phase == Phase::Upkeep {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::ChooseUntapSubset { group, max, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: group.into_iter().take(max).collect(),
                    })
                    .expect("escolhe o que desvira");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let Some(a) = actions.into_iter().next() else {
                    break;
                };
                runner.act(a).expect("responde");
            }
        }
    }
    (theirs_count.unwrap_or(99), untapped(&runner, &mine))
}

#[test]
fn dovin_baan_emblem_caps_the_opponents_untap_at_two() {
    assert_eq!(dovin_untaps(true), (2, 4));
}

#[test]
fn without_the_emblem_everything_untaps() {
    assert_eq!(dovin_untaps(false), (4, 4));
}

// ---------------------------------------------------------------------------
// Dune Chanter — "Lands you control and land cards you own that aren't on the
// battlefield are Deserts in addition to their other types." O sujeito duplo
// (campo + cards fora do campo) não era lido e a linha inteira ficava de fora.
// ---------------------------------------------------------------------------

const DUNE_CHANTER: &str = "Reach\nLands you control and land cards you own that aren't on the battlefield are Deserts in addition to their other types.\nLands you control have \"{T}: Add one mana of any color.\"\n{T}: Mill two cards. You gain 1 life for each land card milled this way.";

/// Planície no campo, Floresta na mão e no cemitério (de P0) e Montanha de P1
/// no campo. Devolve quais delas são Desertos, nessa ordem.
fn dune_deserts(chanter: bool) -> [bool; 4] {
    use engine::game::zones::move_to_zone;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    if chanter {
        s.add_creature_from_oracle(P0, "Dune Chanter", 2, 3, DUNE_CHANTER);
    }
    let plains = s.add_basic_land(P0, ManaColor::White);
    let in_hand = s.add_basic_land(P0, ManaColor::Green);
    let in_yard = s.add_basic_land(P0, ManaColor::Green);
    let theirs = s.add_basic_land(P1, ManaColor::Red);
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        let mut events = Vec::new();
        move_to_zone(state, in_hand, Zone::Hand, &mut events);
        move_to_zone(state, in_yard, Zone::Graveyard, &mut events);
        state.layers_dirty.mark_full();
        engine::game::layers::evaluate_layers(state);
    }
    let desert = |id: ObjectId| {
        runner.state().objects[&id]
            .card_types
            .subtypes
            .iter()
            .any(|t| t == "Desert")
    };
    [
        desert(plains),
        desert(in_hand),
        desert(in_yard),
        desert(theirs),
    ]
}

#[test]
fn dune_chanter_makes_owned_lands_deserts_everywhere() {
    assert_eq!(dune_deserts(true), [true, true, true, false]);
}

#[test]
fn without_dune_chanter_no_land_is_a_desert() {
    assert_eq!(dune_deserts(false), [false, false, false, false]);
}

// ---------------------------------------------------------------------------
// Geyadrone Dihada — "Protection from permanents with corruption counters on
// them". A proteção era lida, mas o conferidor nunca lia marcador na fonte e a
// palavra-chave não fazia nada.
// ---------------------------------------------------------------------------

const GEYADRONE: &str = "Protection from permanents with corruption counters on them\n[+1]: Each opponent loses 2 life and you gain 2 life. Put a corruption counter on up to one other target creature or planeswalker.\n[−3]: Gain control of target creature or planeswalker until end of turn. Untap it and put a corruption counter on it. It gains haste until end of turn.\n[−7]: Gain control of each permanent with a corruption counter on it.";

/// O Atirador de P0 (com ou sem marcador de corrupção) tenta causar 2 de dano
/// na Geyadrone de P1. Devolve (o alvo foi aceito, lealdade depois).
fn geyadrone_ping(corrupted: bool) -> (bool, u32) {
    use engine::types::ability::TargetRef;
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let protection = engine::parser::parse_oracle_text(
        GEYADRONE,
        "Geyadrone Dihada",
        &["Protection".to_string()],
        &["Planeswalker".to_string()],
        &["Dihada".to_string()],
    )
    .extracted_keywords
    .into_iter()
    .find(|k| matches!(k, engine::types::keywords::Keyword::Protection(_)))
    .expect("a proteção é lida");
    let walker = s
        .add_planeswalker_from_oracle(P1, "Geyadrone Dihada", "Dihada", 4, GEYADRONE)
        .with_keyword(protection)
        .id();
    let shooter = s
        .add_creature_from_oracle(
            P0,
            "Atirador",
            1,
            1,
            "{T}: This creature deals 2 damage to any target.",
        )
        .id();
    let mut runner = s.build();
    runner
        .state_mut()
        .objects
        .get_mut(&shooter)
        .unwrap()
        .summoning_sick = false;
    if corrupted {
        runner
            .state_mut()
            .objects
            .get_mut(&shooter)
            .unwrap()
            .counters
            .insert(CounterType::Generic("corruption".to_string()), 1);
    }
    let index = runner.state().objects[&shooter]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("DealDamage"))
        .expect("a habilidade");
    let mut accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: shooter,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok();
    if accepted
        && matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
    {
        accepted = runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(walker)],
            })
            .is_ok();
    }
    if accepted {
        runner.advance_until_stack_empty();
    }
    let loyalty = runner.state().objects[&walker].loyalty.unwrap_or(0);
    (accepted, loyalty)
}

#[test]
fn geyadrone_is_protected_from_a_corrupted_source() {
    assert_eq!(geyadrone_ping(true), (false, 4));
}

#[test]
fn geyadrone_takes_damage_from_a_clean_source() {
    assert_eq!(geyadrone_ping(false), (true, 2));
}

// ---------------------------------------------------------------------------
// Narset Transcendent — [−2]: "When you next cast an instant or sorcery spell
// from your hand this turn, it gains rebound." O "from your hand" não era lido
// e o gatilho inteiro ficava de fora.
// ---------------------------------------------------------------------------

const NARSET_MINUS_TWO: &str =
    "When you next cast an instant or sorcery spell from your hand this turn, it gains rebound.";

/// P0 (com ou sem o −2 da Narset) lança da mão uma instantânea de ganhar vida.
/// Devolve a zona em que ela termina.
fn narset_rebound(armed: bool) -> Zone {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let minus_two = s
        .add_spell_to_hand_from_oracle(P0, "Narset Minus Two", false, NARSET_MINUS_TWO)
        .with_mana_cost(free())
        .id();
    let instant = s
        .add_spell_to_hand_from_oracle(P0, "Vida", true, "You gain 3 life.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    if armed {
        assert!(try_cast(&mut runner, minus_two), "o −2");
        runner.advance_until_stack_empty();
    }
    assert!(try_cast(&mut runner, instant), "a instantânea");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[0].life, 23, "a instantânea resolveu");
    runner.state().objects[&instant].zone
}

#[test]
fn narset_minus_two_gives_rebound_to_the_next_spell_from_hand() {
    assert_eq!(narset_rebound(true), Zone::Exile);
}

#[test]
fn without_narset_the_instant_goes_to_the_graveyard() {
    assert_eq!(narset_rebound(false), Zone::Graveyard);
}
