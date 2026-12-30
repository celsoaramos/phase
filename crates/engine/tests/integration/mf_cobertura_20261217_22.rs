//! Cartas da fila de cobertura do motor (rodada Q, 17/12/2026, sessão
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
// Huatli, Warrior Poet — "[−X]: Huatli deals X damage divided as you choose
// among any number of target creatures. Creatures dealt damage this way can't
// block this turn." O sujeito "creatures dealt damage this way" não era lido.
// A mágica de teste repete as duas frases; a parte prevenida mostra que só
// quem RECEBEU dano fica sem bloquear (CR 120.3, CR 608.2c).
// ---------------------------------------------------------------------------

const HUATLI_TEXT: &str = "Huatli Test deals 3 damage divided as you choose among any number of target creatures. Creatures dealt damage this way can't block this turn.";

fn huatli_board() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let hit = s.add_creature(P1, "Atingida", 1, 5).id();
    let shielded = s
        .add_creature_from_oracle(
            P1,
            "Protegida",
            1,
            5,
            "Prevent all damage that would be dealt to Protegida.",
        )
        .id();
    let bystander = s.add_creature(P1, "De fora", 1, 5).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Huatli Test", false, HUATLI_TEXT)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast");
    let tgt = |id| engine::types::ability::TargetRef::Object(id);
    runner
        .act(GameAction::SelectTargets {
            targets: vec![tgt(hit), tgt(shielded)],
        })
        .expect("targets");
    for _ in 0..6 {
        match runner.state().waiting_for {
            WaitingFor::DistributeAmong { .. } => {
                runner
                    .act(GameAction::DistributeAmong {
                        distribution: vec![(tgt(hit), 2), (tgt(shielded), 1)],
                    })
                    .expect("distribute");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    answer_prompts(&mut runner);
    (runner, attacker, hit, shielded, bystander)
}

#[test]
fn huatli_creatures_dealt_damage_this_way_cant_block() {
    let (runner, attacker, hit, shielded, bystander) = huatli_board();
    let st = runner.state();
    assert!(st.stack.is_empty(), "a mágica resolveu");
    assert_eq!(st.objects[&hit].damage_marked, 2, "a atingida levou 2");
    assert_eq!(
        st.objects[&shielded].damage_marked, 0,
        "o dano da protegida foi prevenido"
    );
    assert!(
        !engine::game::combat::can_block_pair(st, hit, attacker),
        "quem levou dano não bloqueia"
    );
    // Controles: alvo cujo dano foi prevenido e criatura fora da mágica
    // continuam bloqueando.
    assert!(
        engine::game::combat::can_block_pair(st, shielded, attacker),
        "alvo sem dano bloqueia"
    );
    assert!(
        engine::game::combat::can_block_pair(st, bystander, attacker),
        "criatura fora da mágica bloqueia"
    );
}

#[test]
fn huatli_real_card_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Huatli, Warrior Poet",
        &[],
        &["Legendary", "Planeswalker"],
        &["Huatli"],
        "[+2]: You gain life equal to the greatest power among creatures you control.\n[0]: Create a 3/3 green Dinosaur creature token with trample.\n[−X]: Huatli deals X damage divided as you choose among any number of target creatures. Creatures dealt damage this way can't block this turn.",
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Omarthis, Ghostfire Initiate — "When Omarthis dies, manifest a number of
// cards from the top of your library equal to the number of counters on it."
// A contagem é a dos marcadores que ele tinha ao morrer (CR 701.40a/e).
// ---------------------------------------------------------------------------

const OMARTHIS_DIES: &str = "When Omarthis dies, manifest a number of cards from the top of your library equal to the number of counters on it.";

fn omarthis_manifests(counters: u32) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    for i in 0..5 {
        s.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let omarthis = s
        .add_creature_from_oracle(P0, "Omarthis", 0, 0, OMARTHIS_DIES)
        .id();
    s.with_counter(
        omarthis,
        engine::types::counter::CounterType::Plus1Plus1,
        counters,
    );
    let kill = s
        .add_spell_to_hand_from_oracle(P0, "Matar", false, "Destroy target creature.")
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    let card_id = runner.state().objects[&kill].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: kill,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::SelectTargets {
                targets: vec![engine::types::ability::TargetRef::Object(omarthis)],
            })
            .expect("target");
    }
    answer_prompts(&mut runner);
    answer_prompts(&mut runner);
    let st = runner.state();
    assert_eq!(
        st.objects[&omarthis].zone,
        Zone::Graveyard,
        "Omarthis morreu"
    );
    st.objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.face_down && o.controller == P0)
        .count()
}

#[test]
fn omarthis_manifests_one_card_per_counter() {
    assert_eq!(omarthis_manifests(3), 3);
}

#[test]
fn omarthis_without_counters_manifests_nothing() {
    assert_eq!(omarthis_manifests(0), 0);
}

#[test]
fn omarthis_real_text_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Omarthis, Ghostfire Initiate",
        &[],
        &["Legendary", "Creature"],
        &["Spirit", "Monk"],
        "Omarthis enters with X +1/+1 counters on it.\nWhenever you put one or more +1/+1 counters on another colorless creature, you may put a +1/+1 counter on Omarthis.\nWhen Omarthis dies, manifest a number of cards from the top of your library equal to the number of counters on it.",
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Vivien's Stampede — "At the beginning of the next main phase this turn, draw
// a card for each player who was dealt combat damage this turn." O "player who
// was dealt …" (sem a palavra oponente) não era lido.
// ---------------------------------------------------------------------------

const STAMPEDE: &str = "Each creature you control gains vigilance, trample, and melee until end of turn. (Whenever a creature with melee attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)\nAt the beginning of the next main phase this turn, draw a card for each player who was dealt combat damage this turn.";

fn stampede_draws(attack: bool) -> usize {
    use engine::game::combat::AttackTarget;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["L1", "L2", "L3"]);
    let attacker = s.add_creature(P0, "Atacante", 2, 2).id();
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Vivien's Stampede", false, STAMPEDE)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    runner.advance_until_stack_empty();
    let before = hand_size(&runner, P0);
    for _ in 0..200 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            return hand_size(&runner, P0) - before;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: if attack {
                    vec![(attacker, AttackTarget::Player(P1))]
                } else {
                    vec![]
                },
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("an action"),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("não chegou à fase principal pós-combate");
}

#[test]
fn viviens_stampede_draws_for_the_player_dealt_combat_damage() {
    assert_eq!(stampede_draws(true), 1);
}

#[test]
fn viviens_stampede_without_combat_damage_draws_nothing() {
    assert_eq!(stampede_draws(false), 0);
}

#[test]
fn viviens_stampede_has_no_gap() {
    let gaps = gaps_with_subtypes("Vivien's Stampede", &[], &["Sorcery"], &[], STAMPEDE);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Conjured Currency — "At the beginning of your upkeep, you may exchange
// control of this enchantment and target permanent you neither own nor
// control." O alvo "you neither own nor control" e o lado "este
// encantamento" não eram lidos.
// ---------------------------------------------------------------------------

const CURRENCY: &str = "At the beginning of your upkeep, you may exchange control of Conjured Currency and target permanent you neither own nor control.";

/// Passa até a manutenção seguinte de P0, aceitando a troca e mirando
/// `prefer` quando ele for alvo legal. Devolve quem controla (moeda, alvo).
fn currency_upkeep(
    stolen: bool,
) -> (
    engine::types::player::PlayerId,
    engine::types::player::PlayerId,
) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["L1", "L2", "L3"]);
    s.with_library_top(P1, &["M1", "M2", "M3"]);
    let currency = s
        .add_enchantment_from_oracle(P0, "Conjured Currency", CURRENCY)
        .id();
    // `stolen`: a permanente é de P0 (dono) mas P1 a controla — não pode ser
    // alvo. Senão, é uma permanente comum de P1.
    let other = s.add_creature(P1, "Outra", 2, 2).id();
    let mut runner = s.build();
    if stolen {
        runner.state_mut().objects.get_mut(&other).unwrap().owner = P0;
    }
    for _ in 0..400 {
        let st = runner.state();
        if st.turn_number > 1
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
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true, .. }))
                    .or_else(|| {
                        actions.iter().find(|a| matches!(a,
                            GameAction::SelectTargets { targets } if targets.contains(&engine::types::ability::TargetRef::Object(other))))
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .expect("an action")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    let st = runner.state();
    (
        st.objects[&currency].controller,
        st.objects[&other].controller,
    )
}

#[test]
fn conjured_currency_exchanges_with_an_opponents_permanent() {
    assert_eq!(
        currency_upkeep(false),
        (P1, P0),
        "a moeda vai para P1 e a criatura para P0"
    );
}

#[test]
fn conjured_currency_cannot_take_back_a_permanent_you_own() {
    assert_eq!(
        currency_upkeep(true),
        (P0, P1),
        "permanente que P0 possui não é alvo: nada troca"
    );
}

#[test]
fn conjured_currency_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Conjured Currency",
        &[],
        &["Enchantment"],
        &[],
        "At the beginning of your upkeep, you may exchange control of this enchantment and target permanent you neither own nor control.",
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}
