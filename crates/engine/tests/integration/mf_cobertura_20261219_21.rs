//! Cobertura do motor, rodada das 21h UTC de 19/12/2026.
//! Cada correção tem um teste que joga a carta e um caso de controle.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Responde os prompts com `pick` (ou a primeira ação legal) e passa a
/// prioridade até a pilha esvaziar.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameRunner, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if matches!(waiting, WaitingFor::GameOver { .. }) {
            break;
        }
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner
                .act(GameAction::PassPriority)
                .expect("passa a prioridade");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if std::env::var("MF_DEBUG").is_ok() {
            println!("WAIT {waiting:?}\nACTIONS {actions:?}");
        }
        let action = pick(runner, &actions).or_else(|| actions.first().cloned());
        let Some(action) = action else { break };
        runner.act(action).expect("responde o prompt");
    }
}

fn face_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    }
}

fn gaps_with_keywords(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    engine::game::coverage::card_face_gaps(&face_with_keywords(name, keywords, types, oracle))
}

// ---------------------------------------------------------------------------
// Mind Spike
// ---------------------------------------------------------------------------

const MIND_SPIKE: &str = "Target opponent reveals each noncreature, nonland card in their hand. You choose a card revealed this way. That player discards that card. You lose 2 life. If they didn't reveal a card this way, you draw a card.";

struct MindSpikeOutcome {
    instant_zone: Zone,
    creature_zone: Zone,
    caster_life: i32,
    caster_hand: usize,
}

/// P0 conjura Mind Spike mirando P1. Com `with_instant`, P1 tem na mão uma
/// instantânea (pode ser revelada) além da criatura (não pode).
fn mind_spike(with_instant: bool) -> MindSpikeOutcome {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let spike = {
        let mut b = s.add_spell_to_hand_from_oracle(P0, "Mind Spike", false, MIND_SPIKE);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        });
        b.id()
    };
    let instant = if with_instant {
        Some(s.add_spell_to_hand(P1, "Their Instant", true).id())
    } else {
        None
    };
    let creature = s.add_creature_to_hand(P1, "Their Creature", 2, 2).id();
    let mut runner = s.build();
    let _ = runner.cast(spike).target_player(P1).commit();
    drive(&mut runner, |_, _| None);
    let state = runner.state();
    MindSpikeOutcome {
        instant_zone: instant.map_or(Zone::Hand, |id| state.objects[&id].zone),
        creature_zone: state.objects[&creature].zone,
        caster_life: state.players[0].life,
        caster_hand: state.players[0].hand.len(),
    }
}

/// CR 701.20a + CR 608.2c: a instantânea revelada é a escolhida e descartada;
/// a criatura não é revelada e fica; quem conjura perde 2 e não compra.
#[test]
fn mind_spike_discards_a_revealed_card_and_does_not_draw() {
    let out = mind_spike(true);
    assert_eq!(
        out.instant_zone,
        Zone::Graveyard,
        "a instantânea revelada é descartada"
    );
    assert_eq!(
        out.creature_zone,
        Zone::Hand,
        "criatura não é revelada nem descartada"
    );
    assert_eq!(out.caster_life, 18);
    assert_eq!(out.caster_hand, 0, "revelou uma carta: não compra");
}

/// Controle: sem carta não-criatura e não-terreno na mão, nada é descartado e
/// quem conjura compra uma carta.
#[test]
fn mind_spike_draws_when_nothing_is_revealed() {
    let out = mind_spike(false);
    assert_eq!(out.creature_zone, Zone::Hand, "a criatura fica na mão");
    assert_eq!(out.caster_life, 18);
    assert_eq!(out.caster_hand, 1, "nada revelado: compra uma carta");
}

// ---------------------------------------------------------------------------
// Simulacrum
// ---------------------------------------------------------------------------

const SIMULACRUM: &str = "You gain life equal to the damage dealt to you this turn. Simulacrum deals damage to target creature you control equal to the damage dealt to you this turn.";

fn free_spell(s: &mut GameScenario, name: &str, instant: bool, oracle: &str) -> ObjectId {
    let mut b = s.add_spell_to_hand_from_oracle(engine::game::scenario::P0, name, instant, oracle);
    b.with_mana_cost(ManaCost::Cost {
        shards: vec![],
        generic: 0,
    });
    b.id()
}

/// P0 primeiro conjura `burn` (se houver), depois Simulacrum na própria
/// criatura 1/5. Devolve (vida de P0, dano marcado na criatura).
fn simulacrum(burn: Option<(&str, bool)>) -> (i32, u32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    s.with_library_top(P1, &["Forest", "Forest"]);
    let wall = s.add_creature(P0, "My Wall", 1, 5).id();
    let burn_id = burn.map(|(oracle, _)| free_spell(&mut s, "Burn", true, oracle));
    let sim = free_spell(&mut s, "Simulacrum", true, SIMULACRUM);
    let mut runner = s.build();
    if let (Some(id), Some((_, at_opponent))) = (burn_id, burn) {
        let cast = runner.cast(id);
        let _ = if at_opponent {
            cast.target_player(P1)
        } else {
            cast
        }
        .commit();
        drive(&mut runner, |_, _| None);
    }
    let _ = runner.cast(sim).target_object(wall).commit();
    drive(&mut runner, |_, _| None);
    let state = runner.state();
    (state.players[0].life, state.objects[&wall].damage_marked)
}

/// CR 120.1: 3 de dano em você neste turno → ganha 3 e a criatura alvo leva 3.
#[test]
fn simulacrum_reads_the_damage_dealt_to_you_this_turn() {
    let (life, damage) = simulacrum(Some(("Burn deals 3 damage to you.", false)));
    assert_eq!(life, 20, "perdeu 3, ganhou 3");
    assert_eq!(damage, 3, "a criatura leva o mesmo dano");
}

/// Controle: dano no oponente não conta, e sem dano em você nada acontece.
#[test]
fn simulacrum_ignores_damage_dealt_to_others() {
    assert_eq!(
        simulacrum(Some(("Burn deals 3 damage to target player.", true))),
        (20, 0),
        "o dano foi no oponente"
    );
    assert_eq!(simulacrum(None), (20, 0), "nenhum dano neste turno");
}

// ---------------------------------------------------------------------------
// Lantern Flare
// ---------------------------------------------------------------------------

const LANTERN_FLARE: &str = "Cleave {X}{R}{W} (You may cast this spell for its cleave cost. If you do, remove the words in square brackets.)\nLantern Flare deals X damage to target creature or planeswalker and you gain X life. [X is the number of creatures you control.]";

/// P0 controla `mine` criaturas e conjura Lantern Flare pelo custo impresso
/// mirando a criatura 1/6 de P1. Devolve (vida de P0, dano na criatura de P1).
fn lantern_flare_printed(mine: usize) -> (i32, u32) {
    use engine::types::actions::AlternativeCastDecision;
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::{ManaCostShard, ManaType, ManaUnit};

    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island"]);
    for i in 0..mine {
        s.add_creature(P0, &format!("Minha {i}"), 1, 1);
    }
    let target = s.add_creature(P1, "Their Wall", 1, 6).id();
    let flare = {
        let mut b = s.add_creature_to_hand(P0, "Lantern Flare", 0, 0);
        b.as_instant();
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        });
        b.from_oracle_text_with_keywords(&["cleave"], LANTERN_FLARE);
        b.id()
    };
    let mut runner = s.build();
    {
        let pool = &mut runner.state_mut().players[0].mana_pool;
        for ty in [ManaType::Red, ManaType::White, ManaType::Colorless] {
            for _ in 0..8 {
                pool.add(ManaUnit::new(ty, ObjectId(0), false, vec![]));
            }
        }
    }
    let card_id = runner.state().objects[&flare].card_id;
    let wf = runner
        .act(GameAction::CastSpell {
            object_id: flare,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura");
    if matches!(wf.waiting_for, WaitingFor::AlternativeCastChoice { .. }) {
        runner
            .act(GameAction::ChooseAlternativeCast {
                choice: AlternativeCastDecision::Normal,
            })
            .expect("custo impresso");
    }
    drive(&mut runner, |_, actions| {
        actions.iter().find_map(|a| match a {
            GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(id)),
            } if *id == target => Some(a.clone()),
            _ => None,
        })
    });
    let state = runner.state();
    (state.players[0].life, state.objects[&target].damage_marked)
}

/// CR 702.148a + CR 107.3: pelo custo impresso, X é o número de criaturas que
/// você controla — no dano e no ganho de vida.
#[test]
fn lantern_flare_printed_cost_x_is_creatures_you_control() {
    assert_eq!(lantern_flare_printed(3), (23, 3));
}

/// Controle: com uma criatura, X é 1 (não 0 nem o custo).
#[test]
fn lantern_flare_printed_cost_follows_the_creature_count() {
    assert_eq!(lantern_flare_printed(1), (21, 1));
}

/// A cleave face built the way the card database builds it: the printed-cost
/// abilities from the bracket-kept text, the cleave variant from the
/// bracket-removed text.
fn cleave_face(name: &str, types: &[&str], oracle: &str) -> engine::types::card::CardFace {
    use engine::parser::oracle_util::{apply_bracket_mode, BracketMode};
    let keywords = vec!["Cleave".to_string()];
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let base = apply_bracket_mode(oracle, BracketMode::KeepContent);
    let cleave = apply_bracket_mode(oracle, BracketMode::RemoveSpan);
    let parsed = engine::parser::parse_oracle_text(&base, name, &keywords, &types, &[]);
    let variant = engine::parser::parse_oracle_text(&cleave, name, &keywords, &types, &[]);
    let mut face = face_with_keywords(
        name,
        &[],
        &types.iter().map(String::as_str).collect::<Vec<_>>(),
        oracle,
    );
    face.keywords = parsed.extracted_keywords.clone();
    face.abilities = parsed.abilities;
    face.triggers = parsed.triggers;
    face.static_abilities = parsed.statics;
    face.replacements = parsed.replacements;
    face.parse_warnings = parsed.parse_warnings;
    face.cleave_variant = Some(engine::types::card::CleaveVariant {
        abilities: variant.abilities,
        triggers: variant.triggers,
        static_abilities: variant.statics,
        replacements: variant.replacements,
    });
    face
}

/// As cartas desta rodada não carregam mais lacuna de cobertura.
#[test]
fn round_cards_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        ("Mind Spike", &["Sorcery"][..], MIND_SPIKE),
        ("Simulacrum", &["Instant"][..], SIMULACRUM),
        ("Ecstatic Beauty", &["Sorcery"][..], ECSTATIC_BEAUTY),
    ] {
        assert_eq!(
            gaps_with_keywords(name, &[], types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
    assert_eq!(
        engine::game::coverage::card_face_gaps(&cleave_face(
            "Lantern Flare",
            &["Instant"],
            LANTERN_FLARE
        )),
        Vec::<String>::new(),
        "Lantern Flare"
    );
}

// ---------------------------------------------------------------------------
// Ecstatic Beauty
// ---------------------------------------------------------------------------

const ECSTATIC_BEAUTY: &str = "Exile the top three cards of your library. You may play those cards until end of turn. Put four time counters on each of those cards that has suspend.";

/// CR 702.62a: só a carta exilada que tem suspend recebe os quatro marcadores
/// de tempo; as outras exiladas ficam sem marcador (e jogáveis neste turno).
#[test]
fn ecstatic_beauty_puts_time_counters_only_on_cards_with_suspend() {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaCostShard;

    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island", "Island", "Island"]);
    let plain = s.add_spell_to_library_top(P0, "Plain Spell", false).id();
    let suspended = {
        let mut b = s.add_spell_to_library_top(P0, "Suspend Spell", false);
        b.with_keyword(Keyword::Suspend {
            count: 3,
            cost: ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Red],
            },
        });
        b.id()
    };
    let other = s.add_spell_to_library_top(P0, "Other Spell", true).id();
    let beauty = free_spell(&mut s, "Ecstatic Beauty", false, ECSTATIC_BEAUTY);
    let mut runner = s.build();
    let _ = runner.cast(beauty).commit();
    drive(&mut runner, |_, _| None);
    let state = runner.state();
    let time = |id: ObjectId| {
        state.objects[&id]
            .counters
            .get(&CounterType::Time)
            .copied()
            .unwrap_or(0)
    };
    for id in [plain, suspended, other] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Exile,
            "as três do topo são exiladas"
        );
    }
    assert_eq!(
        time(suspended),
        4,
        "a carta com suspend recebe 4 marcadores"
    );
    assert_eq!(time(plain), 0, "controle: sem suspend, sem marcador");
    assert_eq!(time(other), 0, "controle: sem suspend, sem marcador");
}
