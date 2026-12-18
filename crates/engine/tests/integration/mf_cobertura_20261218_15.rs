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

// ---------------------------------------------------------------------------
// Oath of Druids — "The first player may reveal cards … until they reveal a
// creature card. If the first player does, that player puts that card onto the
// battlefield and all other cards revealed this way into their graveyard."
// ---------------------------------------------------------------------------

const OATH: &str = "At the beginning of each player's upkeep, that player chooses target player who controls more creatures than they do and is their opponent. The first player may reveal cards from the top of their library until they reveal a creature card. If the first player does, that player puts that card onto the battlefield and all other cards revealed this way into their graveyard.";

/// P0 tem o Oath e duas criaturas; P1 tem `p1_creatures`. Joga até a compra de
/// P1 (respondendo `accept` ao "may reveal") e devolve as zonas da criatura e
/// dos dois terrenos de cima do grimório de P1, e o dono do controle da criatura.
fn oath_upkeep(p1_creatures: usize, accept: bool) -> (Zone, Zone, Zone, Option<engine::types::player::PlayerId>) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Oath of Druids", OATH);
    s.add_creature(P0, "Urso A", 2, 2);
    s.add_creature(P0, "Urso B", 2, 2);
    for i in 0..p1_creatures {
        s.add_creature(P1, &format!("Lobo {i}"), 2, 2);
    }
    s.with_library_top(P0, &["Carta 1", "Carta 2", "Carta 3"]);
    s.add_card_to_library_top(P1, "Fundo 1");
    s.add_card_to_library_top(P1, "Fundo 2");
    let creature = s.add_creature_to_library_top(P1, "Revelada", 3, 3).id();
    let land_b = s.add_land_to_library_top(P1, "Pântano").id();
    let land_a = s.add_land_to_library_top(P1, "Floresta").id();
    let mut runner = s.build();
    for _ in 0..200 {
        let st = runner.state();
        if st.active_player == P1 && st.phase == Phase::Draw {
            break;
        }
        let kind = format!("{:?}", st.waiting_for);
        let action = if kind.starts_with("Optional") || kind.contains("OptionalEffect") {
            engine::ai_support::legal_actions(st)
                .into_iter()
                .find(|a| format!("{a:?}").contains(if accept { "true" } else { "false" }))
                .expect("aceita ou recusa")
        } else if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            GameAction::PassPriority
        } else {
            engine::ai_support::legal_actions(st).into_iter().next().expect("ação")
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&creature].zone,
        st.objects[&land_a].zone,
        st.objects[&land_b].zone,
        (st.objects[&creature].zone == Zone::Battlefield).then(|| st.objects[&creature].controller),
    )
}

/// CR 701.20a + CR 608.2c: P1, com menos criaturas, revela até a criatura,
/// que entra sob o controle dele; os terrenos revelados vão ao cemitério.
#[test]
fn oath_of_druids_puts_the_revealed_creature_onto_the_battlefield() {
    assert_eq!(
        oath_upkeep(0, true),
        (Zone::Battlefield, Zone::Graveyard, Zone::Graveyard, Some(P1))
    );
}

/// Controle: recusar o "may" não revela nada (a carta de cima é a compra
/// normal de P1).
#[test]
fn oath_of_druids_declined_reveals_nothing() {
    assert_eq!(
        oath_upkeep(0, false),
        (Zone::Library, Zone::Hand, Zone::Library, None)
    );
}

/// Controle: com o mesmo número de criaturas não há alvo, e nada acontece.
#[test]
fn oath_of_druids_needs_an_opponent_with_more_creatures() {
    assert_eq!(
        oath_upkeep(2, true),
        (Zone::Library, Zone::Hand, Zone::Library, None)
    );
}

// ---------------------------------------------------------------------------
// Nalfeshnee — "Whenever you cast a spell from exile, copy it. … If it's a
// permanent spell, the copy gains haste and \"At the beginning of the end
// step, sacrifice this permanent.\""
// ---------------------------------------------------------------------------

const NALFESHNEE: &str = "Flying\nWhenever you cast a spell from exile, copy it. You may choose new targets for the copy. If it's a permanent spell, the copy gains haste and \"At the beginning of the end step, sacrifice this permanent.\" (A copy of a permanent spell becomes a token.)";

/// Conjura um 2/2 (do exílio com `from_exile`, senão da mão) com a Nalfeshnee
/// no campo. Devolve (criaturas "Lobo" no campo depois de resolver, alguma com
/// ímpeto, "Lobo" no campo depois do fim do turno).
fn nalfeshnee_cast(from_exile: bool) -> (usize, bool, usize) {
    use engine::types::ability::CastingPermission;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Carta 1", "Carta 2", "Carta 3"]);
    s.with_library_top(P1, &["Carta 4", "Carta 5", "Carta 6"]);
    s.add_creature_from_oracle(P0, "Nalfeshnee", 5, 6, NALFESHNEE);
    let wolf = if from_exile {
        let mut b = s.add_creature_to_exile(P0, "Lobo", 2, 2);
        b.with_mana_cost(free());
        b.id()
    } else {
        let mut b = s.add_creature_to_hand(P0, "Lobo", 2, 2);
        b.with_mana_cost(free());
        b.id()
    };
    let mut runner = s.build();
    if from_exile {
        runner
            .state_mut()
            .objects
            .get_mut(&wolf)
            .unwrap()
            .casting_permissions
            .push(CastingPermission::AdventureCreature);
    }
    assert!(try_cast(&mut runner, wolf), "conjura o Lobo");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let wolves = |runner: &GameRunner| -> Vec<ObjectId> {
        runner
            .state()
            .battlefield
            .iter()
            .copied()
            .filter(|id| runner.state().objects[id].name == "Lobo")
            .collect()
    };
    let on_field = wolves(&runner);
    let hasty = on_field
        .iter()
        .any(|id| runner.state().objects[id].has_keyword(&Keyword::Haste));
    for _ in 0..60 {
        let st = runner.state();
        if st.active_player == P1 {
            break;
        }
        let action = match st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st).into_iter().next().expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    (on_field.len(), hasty, wolves(&runner).len())
}

/// CR 707.10f: do exílio, a cópia vira ficha com ímpeto e é sacrificada no
/// começo da etapa final; o original fica.
#[test]
fn nalfeshnee_copies_a_permanent_spell_cast_from_exile() {
    assert_eq!(nalfeshnee_cast(true), (2, true, 1));
}

/// Controle: da mão não há cópia.
#[test]
fn nalfeshnee_ignores_a_spell_cast_from_hand() {
    assert_eq!(nalfeshnee_cast(false), (1, false, 1));
}

// ---------------------------------------------------------------------------
// Make an Example — "Each opponent separates the creatures they control into
// two piles. For each opponent, you choose one of their piles. Each opponent
// sacrifices the creatures in their chosen pile."
// ---------------------------------------------------------------------------

const MAKE_AN_EXAMPLE: &str = "Each opponent separates the creatures they control into two piles. For each opponent, you choose one of their piles. Each opponent sacrifices the creatures in their chosen pile. (Piles can be empty.)";

/// P1 tem três criaturas e as separa em {A, B} | {C}. P0 escolhe `side`.
/// Devolve quais das três seguem no campo.
fn make_an_example(side: engine::types::game_state::PileSide) -> [bool; 3] {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let a = s.add_creature(P1, "A", 1, 1).id();
    let b = s.add_creature(P1, "B", 1, 1).id();
    let c = s.add_creature(P1, "C", 1, 1).id();
    s.add_creature(P0, "Minha", 1, 1);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Make an Example", false, MAKE_AN_EXAMPLE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::SeparatePilesPartition { player, .. } => {
                assert_eq!(player, P1, "quem separa é o oponente");
                runner
                    .act(GameAction::SubmitPilePartition { pile_a: vec![a, b] })
                    .expect("separa");
            }
            WaitingFor::SeparatePilesChoice { player, .. } => {
                assert_eq!(player, P0, "quem escolhe é quem conjurou");
                runner
                    .act(GameAction::ChoosePile { pile: side })
                    .expect("escolhe a pilha");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("passa");
            }
            other => panic!("pergunta inesperada: {other:?}"),
        }
    }
    let on = |id: ObjectId| runner.state().battlefield.contains(&id);
    [on(a), on(b), on(c)]
}

/// CR 701.21a: a pilha de duas escolhida é sacrificada inteira.
#[test]
fn make_an_example_sacrifices_the_whole_chosen_pile() {
    use engine::types::game_state::PileSide;
    assert_eq!(make_an_example(PileSide::A), [false, false, true]);
}

/// Controle: escolhendo a outra pilha, só a criatura dela sai.
#[test]
fn make_an_example_spares_the_unchosen_pile() {
    use engine::types::game_state::PileSide;
    assert_eq!(make_an_example(PileSide::B), [true, true, false]);
}
