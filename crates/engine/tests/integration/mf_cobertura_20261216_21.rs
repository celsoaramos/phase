//! Cartas da fila de cobertura do motor (rodada agendada das 21h UTC de
//! 16/12/2026). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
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

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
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

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

const DESTROY_CREATURE: &str = "Destroy target creature.";

// ---------------------------------------------------------------------------
// Grupo "otherwise": a condição "if no counters were removed this way".
// ---------------------------------------------------------------------------

const BOUNTY_OF_THE_LUXA: &str = "At the beginning of your first main phase, remove all flood counters from this enchantment. If no counters were removed this way, put a flood counter on this enchantment and draw a card. Otherwise, add {C}{G}{U}.";

#[test]
fn bounty_of_the_luxa_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Bounty of the Luxa",
        &[],
        &["Enchantment"],
        &[],
        BOUNTY_OF_THE_LUXA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Começa na etapa de compra com `flood` marcadores de inundação na Bounty e
/// avança para a primeira fase principal. Devolve (marcadores depois,
/// cartas compradas, mana na reserva). As cartas compradas incluem a da
/// própria etapa de compra (1); a Bounty compra mais uma só no ramo "if".
fn bounty_of_the_luxa(flood: u32) -> (u32, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Draw);
    let bounty = scenario
        .add_enchantment_from_oracle(P0, "Bounty of the Luxa", BOUNTY_OF_THE_LUXA)
        .id();
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    scenario.with_counter(
        bounty,
        engine::types::counter::CounterType::Generic("flood".to_string()),
        flood,
    );
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_phase(Phase::PreCombatMain);
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    let st = runner.state();
    let counters: u32 = st.objects[&bounty]
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").to_lowercase().contains("flood"))
        .map(|(_, n)| *n)
        .sum();
    (
        counters,
        st.players[0].hand.len() - hand_before,
        st.players[0].mana_pool.total(),
    )
}

#[test]
fn bounty_of_the_luxa_without_counters_adds_one_and_draws() {
    assert_eq!(bounty_of_the_luxa(0), (1, 2, 0));
}

#[test]
fn bounty_of_the_luxa_with_a_counter_removes_it_and_adds_mana() {
    assert_eq!(bounty_of_the_luxa(1), (0, 1, 3));
}

// ---------------------------------------------------------------------------
// Cartas que a triagem achou jogando no motor publicado: teste que as joga.
// ---------------------------------------------------------------------------

const RETETHER: &str = "Return each Aura card from your graveyard to the battlefield. Only creatures can be enchanted this way. (Aura cards that can't enchant a creature on the battlefield remain in your graveyard.)";

#[test]
fn retether_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Retether", &[], &["Sorcery"], &[], RETETHER);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem uma Aura de criatura no cemitério (e um artefato, de controle).
/// Retether devolve a Aura presa a uma criatura; o artefato fica.
#[test]
fn retether_returns_the_aura_onto_a_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Host", 2, 2).id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "Plain Aura", "Enchant creature")
        .with_subtypes(vec!["Aura"])
        .with_keyword(Keyword::Enchant(
            engine::types::ability::TargetFilter::Typed(
                engine::types::ability::TypedFilter::creature(),
            ),
        ))
        .id();
    let relic = scenario.add_artifact_to_graveyard(P0, "Old Relic").id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Retether", false, RETETHER)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    engine::game::zones::move_to_zone(runner.state_mut(), aura, Zone::Graveyard, &mut Vec::new());
    assert_eq!(zone_of(&runner, aura), Zone::Graveyard);
    runner.cast(spell).try_resolve().expect("resolve Retether");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, aura), Zone::Battlefield, "a Aura volta");
    assert_eq!(
        runner.state().objects[&aura].attached_to,
        Some(host.into()),
        "presa à criatura"
    );
    // Controle: carta que não é Aura fica no cemitério.
    assert_eq!(zone_of(&runner, relic), Zone::Graveyard);
}

const TWICE_UPON_A_TIME: &str = "Cast this spell only if you control two or more Doctors.\nTake an extra turn after this one. Exile Twice Upon a Time.";

#[test]
fn twice_upon_a_time_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Twice Upon a Time",
        &[],
        &["Sorcery"],
        &[],
        TWICE_UPON_A_TIME,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla `doctors` Doctors e tenta conjurar Twice Upon a Time.
/// Devolve (conjurou?, turnos extras, zona da mágica).
fn twice_upon_a_time(doctors: usize) -> (bool, usize, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..doctors {
        scenario
            .add_creature(P0, &format!("Doctor {i}"), 2, 2)
            .with_subtypes(vec!["Time Lord", "Doctor"]);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Twice Upon a Time", false, TWICE_UPON_A_TIME)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let cast = try_cast(&mut runner, spell);
    if cast {
        answer_prompts(&mut runner);
    }
    (
        cast,
        runner.state().extra_turns.len(),
        zone_of(&runner, spell),
    )
}

#[test]
fn twice_upon_a_time_takes_an_extra_turn_and_exiles_itself() {
    assert_eq!(twice_upon_a_time(2), (true, 1, Zone::Exile));
}

#[test]
fn twice_upon_a_time_cannot_be_cast_with_one_doctor() {
    let (cast, extra, zone) = twice_upon_a_time(1);
    assert!(!cast, "com um Doctor só não se conjura");
    assert_eq!((extra, zone), (0, Zone::Hand));
}

const SARKHAN_DRAGONSPEAKER: &str = "[+1]: Until end of turn, Sarkhan becomes a legendary 4/4 red Dragon creature with flying, indestructible, and haste. (He doesn't lose loyalty while he's not a planeswalker.)\n[−3]: Sarkhan deals 4 damage to target creature.\n[−6]: You get an emblem with \"At the beginning of your draw step, draw two additional cards\" and \"At the beginning of your end step, discard your hand.\"";

#[test]
fn sarkhan_the_dragonspeaker_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Sarkhan, the Dragonspeaker",
        &[],
        &["Planeswalker"],
        &["Sarkhan"],
        SARKHAN_DRAGONSPEAKER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// −3 de Sarkhan numa criatura de P1 com a resistência dada.
/// Devolve (zona da criatura, lealdade de Sarkhan).
fn sarkhan_minus_three(toughness: i32) -> (Zone, Option<u32>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sarkhan = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Sarkhan, the Dragonspeaker",
            "Sarkhan",
            4,
            SARKHAN_DRAGONSPEAKER,
        )
        .id();
    let victim = scenario.add_creature(P1, "Victim", 2, toughness).id();
    let mut runner = scenario.build();
    runner
        .activate(sarkhan, 1)
        .target_object(victim)
        .try_resolve()
        .expect("resolve Sarkhan's −3");
    answer_prompts(&mut runner);
    (
        zone_of(&runner, victim),
        runner.state().objects[&sarkhan].loyalty,
    )
}

#[test]
fn sarkhan_minus_three_kills_a_four_toughness_creature() {
    assert_eq!(sarkhan_minus_three(4), (Zone::Graveyard, Some(1)));
}

#[test]
fn sarkhan_minus_three_does_not_kill_a_five_toughness_creature() {
    assert_eq!(sarkhan_minus_three(5), (Zone::Battlefield, Some(1)));
}

const TAMIYO_MOON_SAGE: &str = "[+1]: Tap target permanent. It doesn't untap during its controller's next untap step.\n[−2]: Draw a card for each tapped creature target player controls.\n[−8]: You get an emblem with \"You have no maximum hand size\" and \"Whenever a card is put into your graveyard from anywhere, you may return it to your hand.\"";

#[test]
fn tamiyo_the_moon_sage_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Tamiyo, the Moon Sage",
        &[],
        &["Planeswalker"],
        &["Tamiyo"],
        TAMIYO_MOON_SAGE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// −2 de Tamiyo: compra uma carta por criatura VIRADA do jogador alvo.
#[test]
fn tamiyo_minus_two_draws_for_each_tapped_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tamiyo = scenario
        .add_planeswalker_from_oracle(P0, "Tamiyo, the Moon Sage", "Tamiyo", 4, TAMIYO_MOON_SAGE)
        .id();
    let a = scenario.add_creature(P1, "Tapped A", 2, 2).id();
    let b = scenario.add_creature(P1, "Tapped B", 2, 2).id();
    // Controle: a criatura desvirada não conta.
    scenario.add_creature(P1, "Untapped", 2, 2);
    for i in 0..5 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&a).unwrap().tapped = true;
    runner.state_mut().objects.get_mut(&b).unwrap().tapped = true;
    let hand_before = runner.state().players[0].hand.len();
    runner
        .activate(tamiyo, 1)
        .target_players(&[P1])
        .try_resolve()
        .expect("resolve Tamiyo's −2");
    answer_prompts(&mut runner);
    assert_eq!(runner.state().players[0].hand.len(), hand_before + 2);
    assert_eq!(runner.state().objects[&tamiyo].loyalty, Some(2));
}

/// +1 de Tamiyo vira a permanente alvo; a outra fica desvirada.
#[test]
fn tamiyo_plus_one_taps_the_target_permanent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let tamiyo = scenario
        .add_planeswalker_from_oracle(P0, "Tamiyo, the Moon Sage", "Tamiyo", 4, TAMIYO_MOON_SAGE)
        .id();
    let target = scenario.add_creature(P1, "Target", 2, 2).id();
    let other = scenario.add_creature(P1, "Other", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .activate(tamiyo, 0)
        .target_object(target)
        .try_resolve()
        .expect("resolve Tamiyo's +1");
    answer_prompts(&mut runner);
    assert!(runner.state().objects[&target].tapped, "o alvo vira");
    assert!(!runner.state().objects[&other].tapped, "o outro não");
    assert_eq!(runner.state().objects[&tamiyo].loyalty, Some(5));
}

const VREN_THE_RELENTLESS: &str = "Ward {2}\nIf a creature an opponent controls would die, exile it instead.\nAt the beginning of each end step, create X 1/1 black Rat creature tokens with \"This token gets +1/+1 for each other Rat you control,\" where X is the number of creatures that were exiled under your opponents' control this turn.";

#[test]
fn vren_the_relentless_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Vren, the Relentless",
        &["Ward"],
        &["Creature"],
        &["Rat", "Rogue"],
        VREN_THE_RELENTLESS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Com Vren de P0 no campo, a criatura destruída vai para o exílio se é de
/// P1 e para o cemitério se é de P0.
fn vren_destroy(victim_owner: engine::types::player::PlayerId) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Vren, the Relentless", 3, 4, VREN_THE_RELENTLESS);
    let victim = scenario.add_creature(victim_owner, "Victim", 2, 2).id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(destroy)
        .target_object(victim)
        .try_resolve()
        .expect("resolve the destroy spell");
    answer_prompts(&mut runner);
    zone_of(&runner, victim)
}

#[test]
fn vren_exiles_an_opponents_dying_creature() {
    assert_eq!(vren_destroy(P1), Zone::Exile);
}

#[test]
fn vren_does_not_exile_your_own_dying_creature() {
    assert_eq!(vren_destroy(P0), Zone::Graveyard);
}

const WHTZ: &str = "Rulebreaker — A deck with this commander has no maximum deck size.\n{3}, {T}: You draw a card and gain 1 life. This ability costs {3} less to activate if you had 200 or more cards in your starting deck.";

/// {3}, {T}: compra e ganha 1 de vida (com 3 de mana). Controle: sem mana
/// (deck comum, sem o desconto dos 200 cards) a habilidade não ativa.
fn whtz(mana: usize) -> (bool, usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let whtz = scenario
        .add_creature_from_oracle(P0, "Whtz, the Bibliophile", 1, 3, WHTZ)
        .id();
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    {
        let pool = &mut runner.state_mut().players[0].mana_pool;
        for _ in 0..mana {
            pool.add(engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ));
        }
    }
    let hand_before = runner.state().players[0].hand.len();
    let ok = runner.activate(whtz, 0).try_resolve().is_ok();
    answer_prompts(&mut runner);
    (
        ok,
        runner.state().players[0].hand.len() - hand_before,
        runner.life(P0),
    )
}

#[test]
fn whtz_draws_and_gains_one_life() {
    assert_eq!(whtz(3), (true, 1, 21));
}

/// Controle: sem mana (deck comum, sem o desconto dos 200 cards) a
/// habilidade não está entre as ações legais.
#[test]
fn whtz_needs_three_mana_with_a_normal_deck() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let whtz = scenario
        .add_creature_from_oracle(P0, "Whtz, the Bibliophile", 1, 3, WHTZ)
        .id();
    let runner = scenario.build();
    let actions = engine::ai_support::legal_actions(runner.state());
    assert!(
        !actions.iter().any(|a| matches!(
            a,
            GameAction::ActivateAbility { source_id, .. } if *source_id == whtz
        )),
        "sem mana a habilidade não ativa: {actions:?}"
    );
}

#[test]
fn whtz_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Whtz, the Bibliophile",
        &[],
        &["Creature"],
        &["Homunculus"],
        WHTZ,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn add_mana(runner: &mut GameRunner, types: &[engine::types::mana::ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for t in types {
        pool.add(engine::types::mana::ManaUnit::new(
            *t,
            ObjectId(0),
            false,
            vec![],
        ));
    }
}

const FORSWORN_PALADIN: &str = "Menace\n{1}{B}, {T}, Pay 1 life: Create a Treasure token.\n{2}{B}: Target creature gets +2/+0 until end of turn. If mana from a Treasure was spent to activate this ability, that creature also gains deathtouch until end of turn.";

#[test]
fn forsworn_paladin_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Forsworn Paladin",
        &["Menace"],
        &["Creature"],
        &["Human", "Knight"],
        FORSWORN_PALADIN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// {1}{B}, {T}, Pay 1 life: cria um Tesouro e custa 1 de vida.
#[test]
fn forsworn_paladin_makes_a_treasure_for_one_life() {
    use engine::types::mana::ManaType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let paladin = scenario
        .add_creature_from_oracle(P0, "Forsworn Paladin", 1, 1, FORSWORN_PALADIN)
        .id();
    let mut runner = scenario.build();
    add_mana(&mut runner, &[ManaType::Black, ManaType::Colorless]);
    let before = runner.state().objects.len();
    runner
        .activate(paladin, 0)
        .try_resolve()
        .expect("resolve the Treasure ability");
    answer_prompts(&mut runner);
    let treasures = runner
        .state()
        .objects
        .values()
        .filter(|o| {
            o.zone == Zone::Battlefield
                && o.controller == P0
                && o.card_types.subtypes.iter().any(|s| s == "Treasure")
        })
        .count();
    assert_eq!(treasures, 1, "um Tesouro");
    assert!(runner.state().objects.len() > before);
    assert_eq!(runner.life(P0), 19, "paga 1 de vida");
    assert!(runner.state().objects[&paladin].tapped);
}

/// {2}{B} pago SEM mana de Tesouro: +2/+0 e nada de toque mortífero.
#[test]
fn forsworn_paladin_pump_without_treasure_mana_gives_no_deathtouch() {
    use engine::types::mana::ManaType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let paladin = scenario
        .add_creature_from_oracle(P0, "Forsworn Paladin", 1, 1, FORSWORN_PALADIN)
        .id();
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    add_mana(
        &mut runner,
        &[ManaType::Black, ManaType::Colorless, ManaType::Colorless],
    );
    runner
        .activate(paladin, 1)
        .target_object(bear)
        .try_resolve()
        .expect("resolve the pump ability");
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&bear];
    assert_eq!(obj.power, Some(4), "+2/+0");
    assert!(
        !obj.keywords.contains(&Keyword::Deathtouch),
        "sem mana de Tesouro não ganha toque mortífero"
    );
}

const NEGATIVE_ZONE_PORTAL: &str = "{2}, {T}: Exile target card from an opponent's graveyard. If it's a creature card, draw a card.\nAt the beginning of your upkeep, if there are four or more creature cards exiled with this artifact, flip a coin. If you lose the flip, sacrifice this artifact and return a card exiled with it at random to its owner's hand.";

#[test]
fn negative_zone_portal_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Negative Zone Portal",
        &[],
        &["Artifact"],
        &[],
        NEGATIVE_ZONE_PORTAL,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Exila a carta alvo do cemitério de P1; compra só se for criatura.
/// Devolve (zona do alvo, cartas compradas).
fn negative_zone_portal(creature: bool) -> (Zone, usize) {
    use engine::types::mana::ManaType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let portal = scenario
        .add_artifact_from_oracle(P0, "Negative Zone Portal", NEGATIVE_ZONE_PORTAL)
        .id();
    let target = if creature {
        scenario
            .add_creature_to_graveyard(P1, "Dead Bear", 2, 2)
            .id()
    } else {
        scenario.add_land_to_graveyard(P1, "Old Land").id()
    };
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    add_mana(&mut runner, &[ManaType::Colorless, ManaType::Colorless]);
    let hand_before = runner.state().players[0].hand.len();
    runner
        .activate(portal, 0)
        .target_object(target)
        .try_resolve()
        .expect("resolve the Portal");
    answer_prompts(&mut runner);
    (
        zone_of(&runner, target),
        runner.state().players[0].hand.len() - hand_before,
    )
}

#[test]
fn negative_zone_portal_exiles_a_creature_card_and_draws() {
    assert_eq!(negative_zone_portal(true), (Zone::Exile, 1));
}

#[test]
fn negative_zone_portal_exiles_a_land_card_without_drawing() {
    assert_eq!(negative_zone_portal(false), (Zone::Exile, 0));
}

const SAHEELI_FILIGREE_MASTER: &str = "[+1]: Scry 1. You may tap an untapped artifact you control. If you do, draw a card.\n[−2]: Create two 1/1 colorless Thopter artifact creature tokens with flying. They gain haste until end of turn.\n[−4]: You get an emblem with \"Artifact creatures you control get +1/+1\" and \"Artifact spells you cast cost {1} less to cast.\"";

#[test]
fn saheeli_filigree_master_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Saheeli, Filigree Master",
        &[],
        &["Planeswalker"],
        &["Saheeli"],
        SAHEELI_FILIGREE_MASTER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// −2: duas fichas de Tóptero 1/1 voadoras, com ímpeto neste turno.
#[test]
fn saheeli_minus_two_makes_two_flying_thopters_with_haste() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let saheeli = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Saheeli, Filigree Master",
            "Saheeli",
            3,
            SAHEELI_FILIGREE_MASTER,
        )
        .id();
    let mut runner = scenario.build();
    runner
        .activate(saheeli, 1)
        .try_resolve()
        .expect("resolve Saheeli's −2");
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let thopters: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| {
            o.zone == Zone::Battlefield && o.card_types.subtypes.iter().any(|s| s == "Thopter")
        })
        .collect();
    assert_eq!(thopters.len(), 2);
    for t in &thopters {
        assert_eq!(t.controller, P0);
        assert_eq!((t.power, t.toughness), (Some(1), Some(1)));
        assert!(t.keywords.contains(&Keyword::Flying));
        assert!(t.keywords.contains(&Keyword::Haste));
    }
    assert_eq!(runner.state().objects[&saheeli].loyalty, Some(1));
}

const PARAGON_OF_MODERNITY: &str = "Flying\n{3}: This creature gets +1/+1 until end of turn. If exactly three colors of mana were spent to activate this ability, put a +1/+1 counter on it instead.";

#[test]
fn paragon_of_modernity_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Paragon of Modernity",
        &["Flying"],
        &["Artifact", "Creature"],
        &["Angel", "Warrior"],
        PARAGON_OF_MODERNITY,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ativa {3} com a mana dada. Devolve (marcadores +1/+1, poder depois).
fn paragon(mana: &[engine::types::mana::ManaType]) -> (u32, Option<i32>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let paragon = scenario
        .add_creature_from_oracle(P0, "Paragon of Modernity", 2, 2, PARAGON_OF_MODERNITY)
        .id();
    let mut runner = scenario.build();
    add_mana(&mut runner, mana);
    runner
        .activate(paragon, 0)
        .try_resolve()
        .expect("resolve Paragon's ability");
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = &runner.state().objects[&paragon];
    let counters = obj
        .counters
        .get(&engine::types::counter::CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (counters, obj.power)
}

#[test]
fn paragon_with_three_colors_gets_a_counter_instead() {
    use engine::types::mana::ManaType;
    assert_eq!(
        paragon(&[ManaType::White, ManaType::Blue, ManaType::Black]),
        (1, Some(3))
    );
}

#[test]
fn paragon_with_colorless_mana_gets_the_temporary_boost() {
    use engine::types::mana::ManaType;
    assert_eq!(
        paragon(&[
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless
        ]),
        (0, Some(3))
    );
}

const EOWYN: &str = "Haste\nWhen Éowyn enters, exile target creature an opponent controls with greater power. Legendary creatures you control gain protection from each of that creature's colors until end of turn.";

#[test]
fn eowyn_fearless_knight_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Éowyn, Fearless Knight",
        &["Haste"],
        &["Creature"],
        &["Human", "Knight"],
        EOWYN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Éowyn (3 de poder) entra; P1 tem uma criatura com o poder dado.
/// Devolve a zona dessa criatura.
fn eowyn(victim_power: i32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Victim", victim_power, 5).id();
    let eowyn = scenario
        .add_creature_to_hand_from_oracle(P0, "Éowyn, Fearless Knight", 3, 4, EOWYN)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, eowyn), "cast Éowyn");
    for _ in 0..12 {
        match runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                let _ = runner.act(GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(victim)),
                });
            }
            _ => break,
        }
    }
    answer_prompts(&mut runner);
    answer_prompts(&mut runner);
    zone_of(&runner, victim)
}

#[test]
fn eowyn_exiles_a_creature_with_greater_power() {
    assert_eq!(eowyn(4), Zone::Exile);
}

#[test]
fn eowyn_does_not_exile_a_creature_with_lesser_power() {
    assert_eq!(eowyn(2), Zone::Battlefield);
}

/// Como `answer_prompts`, mas aceita todo "você pode".
fn to_end_step(runner: &mut GameRunner) {
    runner.advance_to_end_step();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        runner.declare_attackers(&[]).expect("no attack");
        runner.advance_to_end_step();
    }
    assert_eq!(
        runner.state().phase,
        Phase::End,
        "reach guard: the end step"
    );
    runner.advance_until_stack_empty();
}

fn accept_prompts(runner: &mut GameRunner) {
    for _ in 0..24 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let accept = actions
            .iter()
            .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: true }))
            .cloned();
        let Some(action) = accept.or_else(|| actions.into_iter().next()) else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

const DATHON: &str = "Whenever you cast an enchantment spell, draw a card. If it's a Saga spell, Dathon deals 2 damage to each opponent.\n{2}: Choose a counter on target enchantment you control. Put another counter of that kind on it. Activate only as a sorcery.";

#[test]
fn dathon_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Dathon, His Heart Open",
        &[],
        &["Creature"],
        &["Tamarian", "Officer"],
        DATHON,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 com Dathon conjura uma encantamento (ou, de controle, uma instantânea).
/// Devolve as cartas compradas além da mágica.
fn dathon(enchantment: bool) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Dathon, His Heart Open", 3, 3, DATHON);
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let spell = if enchantment {
        scenario
            .add_enchantment_to_hand_from_oracle(P0, "Plain Enchantment", "")
            .with_mana_cost(free())
            .id()
    } else {
        scenario
            .add_spell_to_hand_from_oracle(P0, "Plain Instant", true, "You gain 1 life.")
            .with_mana_cost(free())
            .id()
    };
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    assert!(try_cast(&mut runner, spell));
    answer_prompts(&mut runner);
    runner.state().players[0].hand.len() + 1 - hand_before
}

#[test]
fn dathon_draws_when_you_cast_an_enchantment() {
    assert_eq!(dathon(true), 1);
}

#[test]
fn dathon_does_not_draw_for_an_instant() {
    assert_eq!(dathon(false), 0);
}

const SEMESTERS_END: &str = "Exile any number of target creatures and/or planeswalkers you control. At the beginning of the next end step, return each of them to the battlefield under its owner's control. Each of them enters with an additional +1/+1 counter on it if it's a creature and an additional loyalty counter on it if it's a planeswalker.";

#[test]
fn semesters_end_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Semester's End", &[], &["Instant"], &[], SEMESTERS_END);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// O alvo vai para o exílio e volta na etapa final com um marcador +1/+1;
/// a criatura que não foi alvo fica onde está, sem marcador.
#[test]
fn semesters_end_blinks_the_target_back_with_a_counter() {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario.add_creature(P0, "Student", 2, 2).id();
    let other = scenario.add_creature(P0, "Bystander", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Semester's End", true, SEMESTERS_END)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .target_object(target)
        .try_resolve()
        .expect("resolve Semester's End");
    answer_prompts(&mut runner);
    assert_eq!(zone_of(&runner, target), Zone::Exile, "vai para o exílio");
    to_end_step(&mut runner);
    answer_prompts(&mut runner);
    let back = runner
        .state()
        .objects
        .values()
        .find(|o| o.zone == Zone::Battlefield && o.name == "Student")
        .expect("o alvo volta ao campo");
    assert_eq!(
        back.counters.get(&CounterType::Plus1Plus1).copied(),
        Some(1),
        "volta com um marcador +1/+1"
    );
    let bystander = &runner.state().objects[&other];
    assert_eq!(bystander.zone, Zone::Battlefield);
    assert_eq!(
        bystander
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        0
    );
}

const COLFENORS_URN: &str = "Whenever a creature with toughness 4 or greater is put into your graveyard from the battlefield, you may exile it.\nAt the beginning of the end step, if three or more cards have been exiled with this artifact, sacrifice it. If you do, return those cards to the battlefield under their owner's control.";

#[test]
fn colfenors_urn_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Colfenor's Urn", &[], &["Artifact"], &[], COLFENORS_URN);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Uma criatura de P0 com a resistência dada morre com Colfenor's Urn no
/// campo; o "você pode" é aceito. Devolve a zona da criatura.
fn colfenors_urn(toughness: i32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Colfenor's Urn", COLFENORS_URN);
    let victim = scenario.add_creature(P0, "Big One", 2, toughness).id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(destroy)
        .target_object(victim)
        .accept_optional()
        .try_resolve()
        .expect("resolve the destroy spell");
    accept_prompts(&mut runner);
    zone_of(&runner, victim)
}

#[test]
fn colfenors_urn_exiles_a_dying_four_toughness_creature() {
    assert_eq!(colfenors_urn(4), Zone::Exile);
}

#[test]
fn colfenors_urn_ignores_a_three_toughness_creature() {
    assert_eq!(colfenors_urn(3), Zone::Graveyard);
}

const WHISPERWOOD_ELEMENTAL: &str = "At the beginning of your end step, manifest the top card of your library. (Put it onto the battlefield face down as a 2/2 creature. Turn it face up any time for its mana cost if it's a creature card.)\nSacrifice this creature: Until end of turn, face-up nontoken creatures you control gain \"When this creature dies, manifest the top card of your library.\"";

#[test]
fn whisperwood_elemental_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Whisperwood Elemental",
        &[],
        &["Creature"],
        &["Elemental"],
        WHISPERWOOD_ELEMENTAL,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Na etapa final de P0, a carta do topo entra virada para baixo como 2/2.
#[test]
fn whisperwood_elemental_manifests_at_your_end_step() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Whisperwood Elemental", 4, 4, WHISPERWOOD_ELEMENTAL);
    let top = scenario.add_card_to_library_top(P0, "Mystery");
    let mut runner = scenario.build();
    let face_down = |r: &GameRunner| {
        r.state()
            .objects
            .values()
            .filter(|o| o.zone == Zone::Battlefield && o.face_down)
            .count()
    };
    // Controle: antes da etapa final, nada virado para baixo.
    assert_eq!(face_down(&runner), 0);
    to_end_step(&mut runner);
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(face_down(&runner), 1, "uma carta manifestada");
    let obj = &runner.state().objects[&top];
    assert_eq!(obj.zone, Zone::Battlefield, "é a carta do topo");
    assert!(obj.face_down);
    assert_eq!((obj.power, obj.toughness), (Some(2), Some(2)));
}

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: n,
    }
}

const TRITON_TACTICS: &str = "Up to two target creatures each get +0/+3 until end of turn. Untap those creatures. At this turn's next end of combat, tap each creature that was blocked by one of those creatures this turn and it doesn't untap during its controller's next untap step.";

#[test]
fn triton_tactics_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Triton Tactics", &[], &["Instant"], &[], TRITON_TACTICS);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Os dois alvos (virados) ganham +0/+3 e desviram; a terceira criatura,
/// fora dos alvos, continua virada e com a resistência de antes.
#[test]
fn triton_tactics_untaps_and_boosts_only_the_targets() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P0, "Guard A", 1, 1).id();
    let b = scenario.add_creature(P0, "Guard B", 2, 2).id();
    let c = scenario.add_creature(P0, "Guard C", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Triton Tactics", true, TRITON_TACTICS)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    for id in [a, b, c] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    runner
        .cast(spell)
        .target_objects(&[a, b])
        .try_resolve()
        .expect("resolve Triton Tactics");
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    assert!(
        !st.objects[&a].tapped && !st.objects[&b].tapped,
        "os alvos desviram"
    );
    assert_eq!(st.objects[&a].toughness, Some(4));
    assert_eq!(st.objects[&b].toughness, Some(5));
    assert!(st.objects[&c].tapped, "fora dos alvos segue virada");
    assert_eq!(st.objects[&c].toughness, Some(3));
}

const LOST_ISLE_CALLING: &str = "Whenever you scry, put a verse counter on this enchantment.\n{4}{U}{U}, Exile this enchantment: Draw a card for each verse counter on this enchantment. If it had seven or more verse counters on it, take an extra turn after this one. Activate only as a sorcery.";

#[test]
fn lost_isle_calling_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Lost Isle Calling",
        &[],
        &["Enchantment"],
        &[],
        LOST_ISLE_CALLING,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura uma mágica com o texto dado. Devolve os marcadores de verso.
fn lost_isle_calling(spell_text: &str) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let calling = scenario
        .add_enchantment_from_oracle(P0, "Lost Isle Calling", LOST_ISLE_CALLING)
        .id();
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Sorcery", false, spell_text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).try_resolve().expect("resolve the spell");
    answer_prompts(&mut runner);
    runner.state().objects[&calling]
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").to_lowercase().contains("verse"))
        .map(|(_, n)| *n)
        .sum()
}

#[test]
fn lost_isle_calling_gets_a_verse_counter_when_you_scry() {
    assert_eq!(lost_isle_calling("Scry 2."), 1);
}

#[test]
fn lost_isle_calling_ignores_a_spell_without_scry() {
    assert_eq!(lost_isle_calling("Draw a card."), 0);
}

const TAMIYOS_COMPLEATION: &str = "Flash\nEnchant artifact, creature, or planeswalker\nWhen this Aura enters, tap enchanted permanent. If it's an Equipment, unattach it.\nEnchanted permanent loses all abilities and doesn't untap during its controller's untap step.";

#[test]
fn tamiyos_compleation_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Tamiyo's Compleation",
        &["Flash"],
        &["Enchantment"],
        &["Aura"],
        TAMIYOS_COMPLEATION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// A Aura vira a criatura encantada e tira o voar dela; a outra criatura
/// voadora fica desvirada e com voar.
#[test]
fn tamiyos_compleation_taps_and_strips_the_enchanted_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario
        .add_creature(P1, "Flyer", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    let other = scenario
        .add_creature(P1, "Other Flyer", 2, 2)
        .with_keyword(Keyword::Flying)
        .id();
    let aura = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Tamiyo's Compleation", TAMIYOS_COMPLEATION)
        .with_subtypes(vec!["Aura"])
        .with_keyword(Keyword::Enchant(
            engine::types::ability::TargetFilter::Typed(
                engine::types::ability::TypedFilter::creature(),
            ),
        ))
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, aura), "announce the Aura");
    for _ in 0..12 {
        match runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(victim)),
                    })
                    .expect("choose the target");
            }
            _ => break,
        }
    }
    answer_prompts(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let st = runner.state();
    assert_eq!(st.objects[&aura].zone, Zone::Battlefield);
    assert!(st.objects[&victim].tapped, "a encantada vira");
    assert!(
        !st.objects[&victim].keywords.contains(&Keyword::Flying),
        "perde as habilidades"
    );
    assert!(!st.objects[&other].tapped);
    assert!(st.objects[&other].keywords.contains(&Keyword::Flying));
}

const KAZA: &str = "Flying, haste\n{T}: The next instant or sorcery spell you cast this turn costs {X} less to cast, where X is the number of Wizards you control as this ability resolves.";

#[test]
fn kaza_roil_chaser_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kaza, Roil Chaser",
        &["Flying", "Haste"],
        &["Creature"],
        &["Human", "Wizard"],
        KAZA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Com Kaza e mais um Mago (2 Magos), uma feitiçaria de {2} sai sem mana
/// depois de ativar Kaza; sem ativar (controle), não sai.
fn kaza(activate: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let kaza = scenario
        .add_creature_from_oracle(P0, "Kaza, Roil Chaser", 1, 2, KAZA)
        .with_subtypes(vec!["Human", "Wizard"])
        .id();
    scenario
        .add_creature(P0, "Apprentice", 1, 1)
        .with_subtypes(vec!["Human", "Wizard"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Sorcery", false, "You gain 1 life.")
        .with_mana_cost(generic(2))
        .id();
    let mut runner = scenario.build();
    if activate {
        runner
            .activate(kaza, 0)
            .try_resolve()
            .expect("resolve Kaza");
        answer_prompts(&mut runner);
    }
    let cast = try_cast(&mut runner, spell);
    if cast {
        answer_prompts(&mut runner);
    }
    cast && runner.life(P0) == 21
}

#[test]
fn kaza_makes_the_next_sorcery_cost_two_less_with_two_wizards() {
    assert!(kaza(true));
}

#[test]
fn kaza_control_the_sorcery_needs_mana_without_the_ability() {
    assert!(!kaza(false));
}

fn pick_target(runner: &mut GameRunner, target: ObjectId) {
    for _ in 0..12 {
        match runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(engine::types::ability::TargetRef::Object(target)),
                    })
                    .expect("choose the target");
            }
            _ => break,
        }
    }
}

const MUTATED_CULTIST: &str = "Devoid (This card has no color.)\nWhen you cast this spell, remove all counters from up to one target permanent or opponent. The next spell you cast this turn costs {1} less to cast for each counter removed this way.\nDeathtouch";

#[test]
fn mutated_cultist_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Mutated Cultist",
        &["Devoid", "Deathtouch"],
        &["Creature"],
        &["Eldrazi", "Horror"],
        MUTATED_CULTIST,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// O gatilho de conjurar tira os 2 marcadores do alvo e a feitiçaria de {2}
/// seguinte sai sem mana. A outra criatura com marcadores fica com eles.
#[test]
fn mutated_cultist_removes_counters_and_discounts_the_next_spell() {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario
        .add_creature(P1, "Grown", 2, 2)
        .with_plus_counters(2)
        .id();
    let other = scenario
        .add_creature(P1, "Also Grown", 2, 2)
        .with_plus_counters(2)
        .id();
    let cultist = scenario
        .add_creature_to_hand_from_oracle(P0, "Mutated Cultist", 1, 3, MUTATED_CULTIST)
        .with_mana_cost(free())
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Sorcery", false, "You gain 1 life.")
        .with_mana_cost(generic(2))
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, cultist), "cast the Cultist");
    pick_target(&mut runner, victim);
    answer_prompts(&mut runner);
    let p1p1 = |r: &GameRunner, id: ObjectId| {
        r.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(p1p1(&runner, victim), 0, "o alvo perde os marcadores");
    assert_eq!(
        p1p1(&runner, other),
        2,
        "controle: o outro fica com os dele"
    );
    assert!(
        try_cast(&mut runner, spell),
        "a próxima mágica custa 2 a menos"
    );
    answer_prompts(&mut runner);
    assert_eq!(runner.life(P0), 21);
}

const SHIREI: &str = "Whenever a creature with power 1 or less is put into your graveyard from the battlefield, you may return that card to the battlefield at the beginning of the next end step if Shirei is still on the battlefield.";

#[test]
fn shirei_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Shirei, Shizo's Caretaker",
        &[],
        &["Creature"],
        &["Spirit"],
        SHIREI,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Uma criatura de P0 com o poder dado morre com Shirei no campo; o "você
/// pode" é aceito. Devolve a zona dela depois da etapa final.
fn shirei(power: i32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Shirei, Shizo's Caretaker", 2, 2, SHIREI);
    let victim = scenario.add_creature(P0, "Small One", power, 2).id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(destroy)
        .target_object(victim)
        .accept_optional()
        .try_resolve()
        .expect("resolve the destroy spell");
    accept_prompts(&mut runner);
    assert_eq!(zone_of(&runner, victim), Zone::Graveyard, "morre primeiro");
    to_end_step(&mut runner);
    accept_prompts(&mut runner);
    runner
        .state()
        .objects
        .values()
        .find(|o| o.name == "Small One" && o.zone == Zone::Battlefield)
        .map(|o| o.zone)
        .unwrap_or(Zone::Graveyard)
}

#[test]
fn shirei_returns_a_power_one_creature_at_the_end_step() {
    assert_eq!(shirei(1), Zone::Battlefield);
}

#[test]
fn shirei_leaves_a_power_two_creature_in_the_graveyard() {
    assert_eq!(shirei(2), Zone::Graveyard);
}

const GENKU: &str = "Whenever another nontoken permanent you control leaves the battlefield, choose one that hasn't been chosen this turn. Create a creature token with those characteristics.\n• 2/2 white Fox with vigilance.\n• 1/2 blue Moonfolk with flying.\n• 1/1 black Rat with lifelink.\n{3}{W}{U}: Put a +1/+1 counter on each creature you control.";

#[test]
fn genku_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Genku, Future Shaper",
        &[],
        &["Creature"],
        &["Moonfolk", "Wizard"],
        GENKU,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Destrói uma criatura (de P0 ou, de controle, de P1) com Genku de P0 no
/// campo. Devolve quantas fichas P0 ganhou.
fn genku(victim_owner: engine::types::player::PlayerId) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Genku, Future Shaper", 2, 5, GENKU);
    let victim = scenario.add_creature(victim_owner, "Leaver", 2, 2).id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Destroy", true, DESTROY_CREATURE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    runner
        .cast(destroy)
        .target_object(victim)
        .try_resolve()
        .expect("resolve the destroy spell");
    answer_prompts(&mut runner);
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.controller == P0 && o.is_token)
        .count()
}

#[test]
fn genku_makes_a_token_when_your_permanent_leaves() {
    assert_eq!(genku(P0), 1);
}

#[test]
fn genku_ignores_an_opponents_permanent_leaving() {
    assert_eq!(genku(P1), 0);
}

// ---------------------------------------------------------------------------
// Fuga impressa por extenso com o custo de sacrificar.
// ---------------------------------------------------------------------------

const SCOURGE_OF_NEL_TOTH: &str = "Flying\nYou may cast this creature from your graveyard by paying {B}{B} and sacrificing two creatures rather than paying its mana cost.";

#[test]
fn scourge_of_nel_toth_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Scourge of Nel Toth",
        &["Flying"],
        &["Creature"],
        &["Zombie", "Dragon"],
        SCOURGE_OF_NEL_TOTH,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Scourge no cemitério de P0, com `fodder` criaturas no campo e {B}{B} na
/// reserva. Devolve (conjurou?, zona da Scourge, criaturas sacrificáveis que
/// sobraram no campo).
fn scourge(fodder: usize) -> (bool, Zone, usize) {
    use engine::types::mana::ManaType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..fodder {
        scenario.add_creature(P0, &format!("Fodder {i}"), 1, 1);
    }
    let scourge = scenario
        .add_creature_to_graveyard(P0, "Scourge of Nel Toth", 6, 6)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                engine::types::mana::ManaCostShard::Black,
                engine::types::mana::ManaCostShard::Black,
            ],
            generic: 3,
        })
        .id();
    let mut runner = scenario.build();
    {
        let face = engine::parser::parse_oracle_text(
            SCOURGE_OF_NEL_TOTH,
            "Scourge of Nel Toth",
            &["Flying".to_string()],
            &["Creature".to_string()],
            &["Zombie".to_string(), "Dragon".to_string()],
        );
        let obj = runner.state_mut().objects.get_mut(&scourge).unwrap();
        obj.keywords.extend(face.extracted_keywords.iter().cloned());
        obj.base_keywords
            .extend(face.extracted_keywords.iter().cloned());
    }
    add_mana(&mut runner, &[ManaType::Black, ManaType::Black]);
    let cast = try_cast(&mut runner, scourge);
    if cast {
        answer_prompts(&mut runner);
    }
    let left = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name.starts_with("Fodder"))
        .count();
    (cast, zone_of(&runner, scourge), left)
}

#[test]
fn scourge_of_nel_toth_is_cast_from_the_graveyard_by_sacrificing_two() {
    assert_eq!(scourge(3), (true, Zone::Battlefield, 1));
}

#[test]
fn scourge_of_nel_toth_needs_two_creatures_to_sacrifice() {
    let (cast, zone, left) = scourge(1);
    assert!(!cast, "com uma criatura só não se conjura");
    assert_eq!((zone, left), (Zone::Graveyard, 1));
}

