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
    runner
        .declare_blockers(&blocks)
        .expect("declara o bloqueio");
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
fn oath_upkeep(
    p1_creatures: usize,
    accept: bool,
) -> (Zone, Zone, Zone, Option<engine::types::player::PlayerId>) {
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
            engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação")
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
        (
            Zone::Battlefield,
            Zone::Graveyard,
            Zone::Graveyard,
            Some(P1)
        )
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
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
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

// ---------------------------------------------------------------------------
// Precursor Golem — "Whenever a player casts an instant or sorcery spell that
// targets only a single Golem, that player copies that spell for each other
// Golem that spell could target. Each copy targets a different one of those
// Golems."
// ---------------------------------------------------------------------------

const PRECURSOR: &str = "When this creature enters, create two 3/3 colorless Golem artifact creature tokens.\nWhenever a player casts an instant or sorcery spell that targets only a single Golem, that player copies that spell for each other Golem that spell could target. Each copy targets a different one of those Golems.";

/// P0 tem três Golems 3/3 (um deles a Precursor) e um 3/3 que não é Golem.
/// P1 conjura "3 de dano em criatura alvo" no Golem A (`at_golem`) ou no 3/3
/// comum. Devolve (cópias de P1 vistas na pilha, criaturas de P0 vivas).
fn precursor_shot(at_golem: bool) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let golem_a = s
        .add_creature_from_oracle(P0, "Precursor Golem", 3, 3, PRECURSOR)
        .with_subtypes(vec!["Golem"])
        .id();
    let golem_b = s
        .add_creature(P0, "Golem B", 3, 3)
        .with_subtypes(vec!["Golem"])
        .id();
    let golem_c = s
        .add_creature(P0, "Golem C", 3, 3)
        .with_subtypes(vec!["Golem"])
        .id();
    let plain = s.add_creature(P0, "Comum", 3, 3).id();
    let shot = s
        .add_spell_to_hand_from_oracle(P1, "Tiro", true, "Tiro deals 3 damage to target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passa a prioridade");
    let target = if at_golem { golem_a } else { plain };
    let card_id = runner.state().objects[&shot].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: shot,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("P1 conjura");
    let mut p1_copies = 0;
    for _ in 0..40 {
        let st = runner.state();
        let copies = st
            .stack
            .iter()
            .filter(|e| e.controller == P1 && e.source_id != shot && e.id != shot)
            .filter(|e| st.objects.get(&e.id).is_some_and(|o| o.name == "Tiro"))
            .count();
        p1_copies = p1_copies.max(copies);
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(target)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let alive = [golem_a, golem_b, golem_c, plain]
        .iter()
        .filter(|id| runner.state().battlefield.contains(id))
        .count();
    (p1_copies, alive)
}

/// CR 707.10: quem conjurou (P1) copia a mágica para cada outro Golem; cada
/// cópia mira um diferente e os três Golems morrem.
#[test]
fn precursor_golem_copies_for_each_other_golem_under_the_caster() {
    assert_eq!(precursor_shot(true), (2, 1));
}

/// Controle: mirando a criatura que não é Golem, não há cópia.
#[test]
fn precursor_golem_ignores_a_non_golem_target() {
    assert_eq!(precursor_shot(false), (0, 3));
}

// ---------------------------------------------------------------------------
// Mirrorwing Dragon — "Whenever a player casts an instant or sorcery spell
// that targets only this creature, that player copies that spell for each
// other creature they control that the spell could target. Each copy targets
// a different one of those creatures."
// ---------------------------------------------------------------------------

const MIRRORWING: &str = "Flying\nWhenever a player casts an instant or sorcery spell that targets only this creature, that player copies that spell for each other creature they control that the spell could target. Each copy targets a different one of those creatures.";

/// P0 tem a Mirrorwing 4/5 e um 3/3; P1 tem dois 3/3. P1 atira 3 de dano na
/// Mirrorwing (`at_dragon`) ou no 3/3 de P0. Devolve quais seguem vivos:
/// [3/3 de P0, primeiro 3/3 de P1, segundo 3/3 de P1].
fn mirrorwing_shot(at_dragon: bool) -> [bool; 3] {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let dragon = s
        .add_creature_from_oracle(P0, "Mirrorwing Dragon", 4, 5, MIRRORWING)
        .id();
    let mine = s.add_creature(P0, "Meu", 3, 3).id();
    let theirs_a = s.add_creature(P1, "Deles A", 3, 3).id();
    let theirs_b = s.add_creature(P1, "Deles B", 3, 3).id();
    let shot = s
        .add_spell_to_hand_from_oracle(P1, "Tiro", true, "Tiro deals 3 damage to target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passa a prioridade");
    let target = if at_dragon { dragon } else { mine };
    let card_id = runner.state().objects[&shot].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: shot,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("P1 conjura");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(target)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let on = |id: ObjectId| runner.state().battlefield.contains(&id);
    assert!(on(dragon), "a Mirrorwing 4/5 sobrevive aos 3 de dano");
    [on(mine), on(theirs_a), on(theirs_b)]
}

/// CR 707.10: P1 copia o tiro para cada outra criatura DELE; as cópias matam
/// as duas, e a criatura de P0 fica.
#[test]
fn mirrorwing_dragon_turns_the_spell_on_the_casters_creatures() {
    assert_eq!(mirrorwing_shot(true), [true, false, false]);
}

/// Controle: mirando outra criatura, não há cópia.
#[test]
fn mirrorwing_dragon_ignores_other_targets() {
    assert_eq!(mirrorwing_shot(false), [false, true, true]);
}

// ---------------------------------------------------------------------------
// Leyline of Combustion — "Whenever you and/or at least one permanent you
// control becomes the target of a spell or ability an opponent controls, this
// enchantment deals 2 damage to that player."
// ---------------------------------------------------------------------------

const LEYLINE_COMBUSTION: &str = "If this card is in your opening hand, you may begin the game with it on the battlefield.\nWhenever you and/or at least one permanent you control becomes the target of a spell or ability an opponent controls, this enchantment deals 2 damage to that player.";

/// P1 conjura "1 de dano em criatura alvo" na criatura de P0 (`at_mine`) ou
/// na própria. Devolve a vida de P1 ao fim.
fn leyline_combustion(at_mine: bool) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_enchantment_from_oracle(P0, "Leyline of Combustion", LEYLINE_COMBUSTION);
    let mine = s.add_creature(P0, "Meu", 3, 3).id();
    let theirs = s.add_creature(P1, "Deles", 3, 3).id();
    let shot = s
        .add_spell_to_hand_from_oracle(P1, "Tiro", true, "Tiro deals 1 damage to target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passa a prioridade");
    let target = if at_mine { mine } else { theirs };
    let card_id = runner.state().objects[&shot].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: shot,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("P1 conjura");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(target)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    runner.state().players[1].life
}

/// CR 603.2c: mirar a criatura de P0 custa 2 de vida a quem mirou.
#[test]
fn leyline_of_combustion_burns_the_opponent_who_targets() {
    assert_eq!(leyline_combustion(true), 18);
}

/// Controle: mirar a própria criatura não dispara.
#[test]
fn leyline_of_combustion_ignores_their_own_targets() {
    assert_eq!(leyline_combustion(false), 20);
}

// ---------------------------------------------------------------------------
// Kynaios and Tiro of Meletis — "At the beginning of your end step, draw a
// card. Each player may put a land card from their hand onto the battlefield,
// then each opponent who didn't draws a card."
// ---------------------------------------------------------------------------

const KYNAIOS: &str = "At the beginning of your end step, draw a card. Each player may put a land card from their hand onto the battlefield, then each opponent who didn't draws a card.";

/// P0 tem o Kynaios e recusa baixar terreno; P1 aceita (`p1_lands`) ou
/// recusa. Devolve (cartas na mão de P0, cartas na mão de P1, terreno de P1
/// no campo) depois da etapa final de P0.
fn kynaios_end_step(p1_lands: bool) -> (usize, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    s.add_creature_from_oracle(P0, "Kynaios and Tiro of Meletis", 2, 8, KYNAIOS);
    s.with_library_top(P0, &["Carta 1", "Carta 2", "Carta 3"]);
    s.with_library_top(P1, &["Carta 4", "Carta 5", "Carta 6"]);
    s.add_land_to_hand(P0, "Planície");
    let their_land = s.add_land_to_hand(P1, "Ilha").id();
    let mut runner = s.build();
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::Cleanup || st.active_player == P1 {
            break;
        }
        let kind = format!("{:?}", st.waiting_for);
        let action = if kind.contains("Optional") {
            let accept = st.waiting_for.acting_player() == Some(P1) && p1_lands;
            engine::ai_support::legal_actions(st)
                .into_iter()
                .find(|a| format!("{a:?}").contains(if accept { "true" } else { "false" }))
                .expect("aceita ou recusa")
        } else if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            GameAction::PassPriority
        } else {
            engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação")
        };
        runner.act(action).expect("ação aceita");
    }
    (
        hand_size(&runner, P0),
        hand_size(&runner, P1),
        runner.state().battlefield.contains(&their_land),
    )
}

/// CR 118.12: P1 baixa o terreno e não compra; P0 compra só pelo Kynaios.
#[test]
fn kynaios_opponent_who_put_a_land_does_not_draw() {
    assert_eq!(kynaios_end_step(true), (2, 0, true));
}

/// Controle: P1 recusa e compra; P0, que também recusou, não compra de novo
/// (só oponentes).
#[test]
fn kynaios_opponent_who_didnt_draws() {
    assert_eq!(kynaios_end_step(false), (2, 2, false));
}

// ---------------------------------------------------------------------------
// Chandra, Pyromaster −7 — "Exile the top ten cards of your library. Choose an
// instant or sorcery card exiled this way and copy it three times. You may
// cast the copies without paying their mana costs."
// ---------------------------------------------------------------------------

const CHANDRA_PYROMASTER: &str = "[+1]: Chandra deals 1 damage to target player or planeswalker and 1 damage to up to one target creature that player or that planeswalker's controller controls. That creature can't block this turn.\n[0]: Exile the top card of your library. You may play it this turn.\n[−7]: Exile the top ten cards of your library. Choose an instant or sorcery card exiled this way and copy it three times. You may cast the copies without paying their mana costs.";

/// Ativa o −7 com (`with_instant`) ou sem uma instantânea "Draw a card." entre
/// as dez de cima. Devolve as cartas compradas pela resolução.
fn chandra_ultimate(with_instant: bool) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let chandra = s
        .add_planeswalker_from_oracle(P0, "Chandra, Pyromaster", "Chandra", 7, CHANDRA_PYROMASTER)
        .id();
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Fundo {i}"));
    }
    for i in 0..9 {
        s.add_land_to_library_top(P0, &format!("Terreno {i}"));
    }
    if with_instant {
        s.add_spell_to_library_top(P0, "Estudo", true)
            .with_mana_cost(free())
            .from_oracle_text("Draw a card.");
    } else {
        s.add_land_to_library_top(P0, "Terreno 9");
    }
    s.with_library_top(P1, &["Carta 1", "Carta 2"]);
    let mut runner = s.build();
    let before = hand_size(&runner, P0);
    runner
        .act(GameAction::ActivateAbility {
            source_id: chandra,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −7");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .find(|a| !format!("{a:?}").contains("cards: []"))
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    hand_size(&runner, P0) - before
}

/// CR 707.12: a instantânea escolhida vira três cópias, conjuradas de graça.
#[test]
fn chandra_pyromaster_ultimate_casts_three_copies() {
    assert_eq!(chandra_ultimate(true), 3);
}

/// Controle: sem instantânea ou feitiço entre as dez, nada é conjurado.
#[test]
fn chandra_pyromaster_ultimate_without_instants_does_nothing() {
    assert_eq!(chandra_ultimate(false), 0);
}

// ── Tom, Bert, and William ──────────────────────────────────────────────────
// CR 603.4 + CR 603.10a: "When ~ die, if they were a creature, return them to
// the battlefield. They're an artifact." The plural copula reads the dying
// object's last-known types; the returned object is an artifact, not a
// creature, so dying again does not return it.

const TBW_ORACLE: &str = "{1}, Sacrifice another creature: Draw cards equal to the sacrificed creature's power, then discard a card.\nWhen ~ die, if they were a creature, return them to the battlefield. They're an artifact. (They're no longer a creature.)";

fn tbw_dies_twice() -> (Zone, bool, bool, Zone) {
    use engine::game::scenario::GameScenario;
    use engine::types::card_type::CoreType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tbw = scenario
        .add_creature_from_oracle(P0, "Tom, Bert, and William", 4, 4, TBW_ORACLE)
        .id();
    let doom_a = scenario
        .add_spell_to_hand_from_oracle(P0, "Doom A", false, "Destroy target permanent.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let doom_b = scenario
        .add_spell_to_hand_from_oracle(P0, "Doom B", false, "Destroy target permanent.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();

    let first = runner.cast(doom_a).target_objects(&[tbw]).resolve();
    let zone_after_first = first.zone_of(tbw);
    let types = &first.state().objects[&tbw].card_types.core_types;
    let artifact = types.contains(&CoreType::Artifact);
    let creature = types.contains(&CoreType::Creature);

    let second = runner.cast(doom_b).target_objects(&[tbw]).resolve();
    (zone_after_first, artifact, creature, second.zone_of(tbw))
}

#[test]
fn tom_bert_and_william_return_once_as_an_artifact() {
    assert_eq!(
        tbw_dies_twice(),
        (Zone::Battlefield, true, false, Zone::Graveyard),
        "returned as a noncreature artifact; dying as an artifact does not return them"
    );
}

// ── Arzakon ─────────────────────────────────────────────────────────────────
// CR 111.4 + CR 111.10: "Create a Black Lotus token. (It's a {0} artifact with
// "{T}, Sacrifice this token: Add three mana of any one color.")" — the token is
// defined by its reminder text. The −3 creates a noncreature artifact named
// Black Lotus whose mana ability adds three mana; the +2 creates nothing.

const ARZAKON: &str = "[+2]: Arzakon deals 3 damage to any other target.\n[−3]: Create a Black Lotus token. (It's a {0} artifact with \"{T}, Sacrifice this token: Add three mana of any one color.\")\n[−7]: Each player shuffles their hand and graveyard into their library, then draws seven cards.\nArzakon can be your commander.";

/// (Black Lotus tokens on P0's battlefield, artifact, creature, mana ability adds 3)
fn arzakon_activate(index: usize) -> (usize, bool, bool, bool) {
    use engine::types::card_type::CoreType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let arzakon = s
        .add_planeswalker_from_oracle(P0, "Arzakon", "Arzakon", 7, ARZAKON)
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: arzakon,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("ativa a habilidade de lealdade");
    for _ in 0..60 {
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
    let st = runner.state();
    let lotuses: Vec<_> = st
        .battlefield
        .iter()
        .filter_map(|id| st.objects.get(id))
        .filter(|o| o.name == "Black Lotus" && o.controller == P0)
        .map(|o| {
            (
                o.id,
                o.card_types.core_types.contains(&CoreType::Artifact),
                o.card_types.core_types.contains(&CoreType::Creature),
            )
        })
        .collect();
    let Some(&(lotus, artifact, creature)) = lotuses.first() else {
        return (0, false, false, false);
    };
    let count = lotuses.len();
    // Tap and sacrifice it for mana.
    let mana_action =
        engine::game::mana_sources::activatable_mana_actions_for_player(runner.state(), P0)
            .into_iter()
            .find(|a| match a {
                GameAction::TapLandForMana { selection }
                | GameAction::ActivateManaSource { selection } => {
                    selection.source.object_id == lotus
                }
                GameAction::ActivateAbility { source_id, .. } => *source_id == lotus,
                _ => false,
            });
    let Some(action) = mana_action else {
        return (count, artifact, creature, false);
    };
    runner.act(action).expect("ativa o Black Lotus");
    for _ in 0..10 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = engine::ai_support::legal_actions(st)
            .into_iter()
            .next()
            .expect("ação");
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let adds_three = st.players[0].mana_pool.total() == 3 && !st.battlefield.contains(&lotus);
    (count, artifact, creature, adds_three)
}

#[test]
fn arzakon_minus_three_creates_a_black_lotus() {
    assert_eq!(arzakon_activate(1), (1, true, false, true));
}

#[test]
fn arzakon_plus_two_creates_no_token() {
    assert_eq!(arzakon_activate(0).0, 0);
}

// ── Harsh Mercy ─────────────────────────────────────────────────────────────
// CR 608.2c + CR 205.3m: "Each player chooses a creature type. Destroy all
// creatures that aren't of a type chosen this way." A creature sharing any
// player's answer survives; the rest are destroyed.

const HARSH_MERCY: &str = "Each player chooses a creature type. Destroy all creatures that aren't of a type chosen this way. They can't be regenerated.";

fn harsh_mercy_choose(
    runner: &mut engine::game::scenario::GameRunner,
    who: engine::types::player::PlayerId,
    value: &str,
) {
    match &runner.state().waiting_for {
        WaitingFor::NamedChoice { player, .. } => assert_eq!(*player, who),
        other => panic!("esperava a escolha de tipo de {who:?}, veio {other:?}"),
    }
    runner
        .act(GameAction::ChooseOption {
            choice: value.to_string(),
        })
        .expect("escolhe um tipo de criatura");
}

/// (my Elf, their Goblin, their Zombie) on the battlefield after the spell.
fn harsh_mercy(p1_choice: &str) -> (bool, bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let mercy = s
        .add_spell_to_hand_from_oracle(P0, "Harsh Mercy", false, HARSH_MERCY)
        .with_mana_cost(free())
        .id();
    let elf = s
        .add_creature(P0, "My Elf", 1, 1)
        .with_subtypes(vec!["Elf"])
        .id();
    let goblin = s
        .add_creature(P1, "Their Goblin", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let zombie = s
        .add_creature(P1, "Their Zombie", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let mut runner = s.build();
    runner.state_mut().all_creature_types = ["Goblin", "Elf", "Zombie"]
        .iter()
        .map(|t| t.to_string())
        .collect();
    runner.cast(mercy).resolve();
    harsh_mercy_choose(&mut runner, P0, "Elf");
    harsh_mercy_choose(&mut runner, P1, p1_choice);
    runner.advance_until_stack_empty();
    let st = runner.state();
    let alive = |id| st.objects[&id].zone == Zone::Battlefield;
    (alive(elf), alive(goblin), alive(zombie))
}

#[test]
fn harsh_mercy_spares_every_chosen_type() {
    assert_eq!(harsh_mercy("Goblin"), (true, true, false));
}

#[test]
fn harsh_mercy_destroys_types_nobody_chose() {
    assert_eq!(harsh_mercy("Elf"), (true, false, false));
}

// ── Darigaaz Reincarnated / All Hallow's Eve ────────────────────────────────
// CR 113.6b + CR 122.1: "At the beginning of your upkeep, if this card is
// exiled with an egg counter on it, remove an egg counter from it. Then if
// this card has no egg counters on it, return it to the battlefield." The
// trigger works from exile; it only returns once the last counter is gone.

const DARIGAAZ: &str = "Flying, trample, haste\nIf Darigaaz would die, instead exile it with three egg counters on it.\nAt the beginning of your upkeep, if this card is exiled with an egg counter on it, remove an egg counter from it. Then if this card has no egg counters on it, return it to the battlefield.";

const ALL_HALLOWS_EVE: &str = "Exile All Hallow's Eve with two scream counters on it.\nAt the beginning of your upkeep, if this card is exiled with a scream counter on it, remove a scream counter from it. If there are no more scream counters on it, put it into your graveyard and each player returns all creature cards from their graveyard to the battlefield.";

fn pass_to_own_upkeep(runner: &mut engine::game::scenario::GameRunner, from_turn: u32) {
    for _ in 0..400 {
        let state = runner.state();
        if state.turn_number > from_turn
            && state.active_player == P0
            && state.phase == Phase::Upkeep
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("não chegou à manutenção");
}

fn exiled_with_counters(name: &str, text: &str, counter: &str, n: u32) -> (Zone, u32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let id = s
        .add_creature_to_exile(P0, name, 7, 7)
        .from_oracle_text(text)
        .id();
    s.with_counter(id, CounterType::Generic(counter.to_string()), n);
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let mut runner = s.build();
    let turn = runner.state().turn_number;
    pass_to_own_upkeep(&mut runner, turn);
    let obj = &runner.state().objects[&id];
    (
        obj.zone,
        obj.counters
            .get(&CounterType::Generic(counter.to_string()))
            .copied()
            .unwrap_or(0),
    )
}

#[test]
fn darigaaz_returns_when_the_last_egg_is_removed() {
    assert_eq!(
        exiled_with_counters("Darigaaz Reincarnated", DARIGAAZ, "egg", 1).0,
        Zone::Battlefield
    );
}

#[test]
fn darigaaz_stays_exiled_while_eggs_remain() {
    assert_eq!(
        exiled_with_counters("Darigaaz Reincarnated", DARIGAAZ, "egg", 2),
        (Zone::Exile, 1)
    );
}

/// (All Hallow's Eve zone, my creature card zone, their creature card zone)
fn all_hallows_eve(screams: u32) -> (Zone, Zone, Zone) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let eve = s
        .add_creature_to_exile(P0, "All Hallow's Eve", 0, 0)
        .from_oracle_text(ALL_HALLOWS_EVE)
        .id();
    s.with_counter(eve, CounterType::Generic("scream".to_string()), screams);
    let mine = s.add_creature_to_graveyard(P0, "Meu Zumbi", 2, 2).id();
    let theirs = s.add_creature_to_graveyard(P1, "Zumbi Deles", 2, 2).id();
    s.with_library_top(P0, &["A1", "A2", "A3"]);
    s.with_library_top(P1, &["B1", "B2", "B3"]);
    let mut runner = s.build();
    let turn = runner.state().turn_number;
    pass_to_own_upkeep(&mut runner, turn);
    let st = runner.state();
    (
        st.objects[&eve].zone,
        st.objects[&mine].zone,
        st.objects[&theirs].zone,
    )
}

#[test]
fn all_hallows_eve_returns_every_creature_on_the_last_scream() {
    assert_eq!(
        all_hallows_eve(1),
        (Zone::Graveyard, Zone::Battlefield, Zone::Battlefield)
    );
}

#[test]
fn all_hallows_eve_waits_while_screams_remain() {
    assert_eq!(
        all_hallows_eve(2),
        (Zone::Exile, Zone::Graveyard, Zone::Graveyard)
    );
}

// ── Ivy, Gleeful Spellthief ──────────────────────────────────────────────────
// CR 707.10d: "Whenever a player casts a spell that targets only a single
// creature other than Ivy, you may copy that spell. The copy targets Ivy."

const IVY: &str = "Flying\nWhenever a player casts a spell that targets only a single creature other than Ivy, Gleeful Spellthief, you may copy that spell. The copy targets Ivy, Gleeful Spellthief.";

/// (Ivy's power, the targeted creature's power) after P1's +3/+3 resolves.
fn ivy_pump(accept: bool) -> (i32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let ivy = s
        .add_creature_from_oracle(P0, "Ivy, Gleeful Spellthief", 2, 1, IVY)
        .id();
    let theirs = s.add_creature(P1, "Deles", 2, 2).id();
    let pump = s
        .add_spell_to_hand_from_oracle(
            P1,
            "Crescer",
            true,
            "Target creature gets +3/+3 until end of turn.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passa a prioridade");
    let card_id = runner.state().objects[&pump].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: pump,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("P1 conjura");
    for _ in 0..60 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let actions = engine::ai_support::legal_actions(st);
        let decide = actions.iter().find(
            |a| matches!(a, GameAction::DecideOptionalEffect { accept: x, .. } if *x == accept),
        );
        let action = match (&st.waiting_for, decide) {
            (_, Some(a)) => a.clone(),
            (WaitingFor::TargetSelection { .. }, _) => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(theirs)),
            },
            (WaitingFor::Priority { .. }, _) => GameAction::PassPriority,
            _ => actions.into_iter().next().expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    (power_of(&runner, ivy), power_of(&runner, theirs))
}

#[test]
fn ivy_copies_the_spell_onto_herself() {
    assert_eq!(ivy_pump(true), (5, 5));
}

#[test]
fn ivy_declined_leaves_the_spell_alone() {
    assert_eq!(ivy_pump(false), (2, 5));
}

// ── Pit Automaton ────────────────────────────────────────────────────────────
// CR 603.7 + CR 707.10: "{2}, {T}: When you next activate an exhaust ability
// that isn't a mana ability this turn, copy it."

const PIT_AUTOMATON: &str = "Defender\n{T}: Add {C}{C}. Spend this mana only to activate abilities.\n{2}, {T}: When you next activate an exhaust ability that isn't a mana ability this turn, copy it. You may choose new targets for the copy.";

/// P0's life after arming Pit Automaton and activating `ability`.
fn pit_automaton(ability: &str) -> i32 {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let pit = s
        .add_creature_from_oracle(P0, "Pit Automaton", 0, 4, PIT_AUTOMATON)
        .id();
    let other = s
        .add_creature_from_oracle(P0, "Bateria", 1, 1, ability)
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, &[ManaType::Colorless, ManaType::Colorless]);
    runner
        .act(GameAction::ActivateAbility {
            source_id: pit,
            ability_index: 1,
            payment_mode: Default::default(),
        })
        .expect("arma a Pit Automaton");
    runner.advance_until_stack_empty();
    runner
        .act(GameAction::ActivateAbility {
            source_id: other,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a outra habilidade");
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().players[0].life
}

#[test]
fn pit_automaton_copies_the_next_exhaust_ability() {
    assert_eq!(
        pit_automaton("Exhaust — {0}: You gain 3 life. (Activate each exhaust ability only once.)"),
        26
    );
}

#[test]
fn pit_automaton_ignores_a_plain_ability() {
    assert_eq!(pit_automaton("{0}: You gain 3 life."), 23);
}

// ── Clown Car ────────────────────────────────────────────────────────────────
// CR 706.2 + CR 706.4: "roll X six-sided dice. For each odd result, create a
// 1/1 white Clown Robot artifact creature token. For each even result, put a
// +1/+1 counter on this Vehicle." Every die lands on exactly one of the two.

const CLOWN_CAR: &str = "When this Vehicle enters, roll X six-sided dice. For each odd result, create a 1/1 white Clown Robot artifact creature token. For each even result, put a +1/+1 counter on this Vehicle.\nCrew 2";

/// (Clown Robot tokens, +1/+1 counters on the car) after casting it for X.
fn clown_car(x: u32) -> (usize, u32) {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let car = s
        .add_artifact_to_hand_from_oracle(P0, "Clown Car", CLOWN_CAR)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X, ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, &vec![ManaType::Colorless; (2 * x) as usize]);
    assert!(try_cast(&mut runner, car), "conjura a Clown Car");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let robots = st
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Clown Robot")
        .count();
    let counters = st.objects[&car]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (robots, counters)
}

#[test]
fn clown_car_gives_every_die_a_robot_or_a_counter() {
    for _ in 0..4 {
        let (robots, counters) = clown_car(3);
        assert_eq!(robots as u32 + counters, 3);
    }
}

#[test]
fn clown_car_with_x_zero_rolls_nothing() {
    assert_eq!(clown_car(0), (0, 0));
}

// ── Attempted Murder ─────────────────────────────────────────────────────────
// Same per-face table, with the even rows aimed at the chosen creature.

const ATTEMPTED_MURDER: &str = "Choose target creature. Roll X six-sided dice. For each even result, put two -1/-1 counters on that creature. For each odd result, create a 1/2 blue Bird creature token with flying named Storm Crow.";

/// (Storm Crow tokens, -1/-1 counters on the target) after casting for X.
fn attempted_murder(x: u32) -> (usize, u32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let target = s.add_creature(P1, "Alvo", 10, 10).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Attempted Murder", false, ATTEMPTED_MURDER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = s.build();
    give_mana(&mut runner, &vec![ManaType::Colorless; x as usize]);
    assert!(try_cast(&mut runner, spell), "conjura");
    for _ in 0..40 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(target)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    let crows = st
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Storm Crow")
        .count();
    let minus = st.objects[&target]
        .counters
        .get(&CounterType::Minus1Minus1)
        .copied()
        .unwrap_or(0);
    (crows, minus)
}

#[test]
fn attempted_murder_splits_dice_between_crows_and_the_target() {
    for _ in 0..4 {
        let (crows, minus) = attempted_murder(3);
        assert_eq!(minus % 2, 0);
        assert_eq!(crows as u32 + minus / 2, 3);
    }
}

#[test]
fn attempted_murder_with_x_zero_does_nothing() {
    assert_eq!(attempted_murder(0), (0, 0));
}

// ── Grolnok, the Omnivore ────────────────────────────────────────────────────
// CR 122.1: "You may play lands and cast spells from among cards you own in
// exile with croak counters on them."

const GROLNOK: &str = "Whenever a Frog you control attacks, mill three cards.\nWhenever a permanent card is put into your graveyard from your library, exile it with a croak counter on it.\nYou may play lands and cast spells from among cards you own in exile with croak counters on them.";

/// Can P0 cast its exiled creature card?
fn grolnok_offers(croak: u32) -> bool {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.add_creature_from_oracle(P0, "Grolnok, the Omnivore", 3, 3, GROLNOK);
    let frog = s
        .add_creature_to_exile(P0, "Sapo Exilado", 2, 2)
        .with_mana_cost(free())
        .id();
    s.with_counter(frog, CounterType::Generic("croak".to_string()), croak);
    let runner = s.build();
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == frog))
}

#[test]
fn grolnok_lets_you_cast_a_croaked_exiled_card() {
    assert!(grolnok_offers(1));
}

#[test]
fn grolnok_ignores_exiled_cards_without_croak() {
    assert!(!grolnok_offers(0));
}

// ── Watcher of Hours ─────────────────────────────────────────────────────────
// CR 122.1 + CR 702.62a: "Whenever you remove a time counter from this card
// while it's exiled, surveil 1." — suspend's upkeep removal triggers it.

const WATCHER_OF_HOURS: &str = "Flying, ward {3}\nWhenever you remove a time counter from this card while it's exiled, surveil 1.\nSuspend 6—{1}{U}";

/// How many surveil choices P0 is asked for by its next upkeep.
fn watcher_surveils(time: u32) -> usize {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let watcher = s
        .add_creature_to_exile(P0, "Watcher of Hours", 2, 4)
        .from_oracle_text(WATCHER_OF_HOURS)
        .id();
    s.with_counter(watcher, CounterType::Time, time);
    s.with_library_top(P0, &["A1", "A2", "A3", "A4"]);
    s.with_library_top(P1, &["B1", "B2", "B3", "B4"]);
    let mut runner = s.build();
    let turn = runner.state().turn_number;
    let mut surveils = 0;
    for _ in 0..400 {
        let st = runner.state();
        if st.turn_number > turn
            && st.active_player == P0
            && st.phase == Phase::Upkeep
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        if matches!(st.waiting_for, WaitingFor::SurveilChoice { .. }) {
            surveils += 1;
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
            other => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("sem ação em {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    surveils
}

#[test]
fn watcher_of_hours_surveils_when_suspend_removes_a_counter() {
    assert_eq!(watcher_surveils(3), 1);
}

#[test]
fn watcher_of_hours_without_time_counters_stays_quiet() {
    assert_eq!(watcher_surveils(0), 0);
}
