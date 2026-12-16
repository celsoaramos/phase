//! Cartas da fila de cobertura do motor (rodada G, 04h UTC de 16/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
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

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn fund(runner: &mut GameRunner, mana: ManaType, n: usize) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
    }
}

fn power_of(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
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

// ---------------------------------------------------------------------------
// Tokens "with <keyword> that attack(s) that opponent … if able" keep the
// keyword (Furygale Flocking, City of the Daleks). CR 111.3 + CR 702.9a.
// ---------------------------------------------------------------------------

/// Resolve `text` como mágica de P0 e devolve, para cada ficha que P0 controla
/// depois, se ela tem `keyword`.
fn tokens_with(text: &str, keyword: Keyword) -> Vec<bool> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Flock", false, text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).try_resolve().expect("resolve the spell");
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|obj| obj.is_token && obj.controller == P0)
        .map(|obj| obj.has_keyword(&keyword))
        .collect()
}

#[test]
fn furygale_tokens_keep_flying_before_the_attack_clause() {
    let tokens = tokens_with(
        "For each opponent, create two 3/3 blue and red Elemental creature tokens with flying that attack that opponent this turn if able. They gain haste until end of turn.",
        Keyword::Flying,
    );
    assert_eq!(
        tokens,
        vec![true, true],
        "two flying tokens for the one opponent"
    );
}

#[test]
fn dalek_token_keeps_menace_before_the_attack_clause() {
    let tokens = tokens_with(
        "For each opponent, you create a 3/3 black Dalek artifact creature token with menace that attacks that opponent this turn if able.",
        Keyword::Menace,
    );
    assert_eq!(tokens, vec![true]);
}

#[test]
fn token_keyword_control_without_the_attack_clause() {
    let tokens = tokens_with(
        "Create a 3/3 black Dalek artifact creature token with menace.",
        Keyword::Menace,
    );
    assert_eq!(tokens, vec![true]);
}

// ---------------------------------------------------------------------------
// Haunting Imitation — "If no creature cards were revealed this way, return
// Haunting Imitation to its owner's hand." (CR 701.20a + CR 608.2c)
// ---------------------------------------------------------------------------

const HAUNTING_IMITATION: &str = "Each player reveals the top card of their library. For each creature card revealed this way, create a token that's a copy of that card, except it's 1/1, it's a Spirit in addition to its other types, and it has flying. If no creature cards were revealed this way, return Haunting Imitation to its owner's hand.";

#[test]
fn haunting_imitation_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Haunting Imitation",
        &[],
        &["Sorcery"],
        &[],
        HAUNTING_IMITATION,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Haunting Imitation; o topo de P1 é uma criatura (`creature_on_top`)
/// ou uma carta qualquer. Devolve (zona da Haunting, fichas que P0 controla).
fn haunting_imitation(creature_on_top: bool) -> (Zone, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_card_to_library_top(P0, "Plain Card");
    if creature_on_top {
        scenario.add_creature_to_library_top(P1, "Revealed Bear", 2, 2);
    } else {
        scenario.add_card_to_library_top(P1, "Other Card");
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Haunting Imitation", false, HAUNTING_IMITATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .try_resolve()
        .expect("resolve Haunting Imitation");
    let state = runner.state();
    let tokens = state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].is_token && state.objects[id].controller == P0)
        .count();
    (state.objects[&spell].zone, tokens)
}

#[test]
fn haunting_imitation_returns_to_hand_when_no_creature_is_revealed() {
    assert_eq!(haunting_imitation(false), (Zone::Hand, 0));
}

#[test]
fn haunting_imitation_stays_in_the_graveyard_when_a_creature_is_revealed() {
    assert_eq!(haunting_imitation(true), (Zone::Graveyard, 1));
}

// ---------------------------------------------------------------------------
// Long Rest — "If eight or more cards were returned to your hand this way, your
// life total becomes equal to your starting life total." (CR 608.2c)
// ---------------------------------------------------------------------------

const LONG_REST: &str = "Return X target cards with different mana values from your graveyard to your hand. If eight or more cards were returned to your hand this way, your life total becomes equal to your starting life total. Exile Long Rest.";

#[test]
fn long_rest_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Long Rest", &[], &["Sorcery"], &[], LONG_REST);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 está com 5 de vida e tem 8 criaturas no cemitério com valores de mana 0..7;
/// Long Rest devolve `returned` delas. Devolve (vida final, cartas na mão).
fn long_rest(returned: usize) -> (i32, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_life(P0, 5);
    let mut cards = Vec::new();
    for mv in 0..8u32 {
        let id = scenario
            .add_creature_to_graveyard(P0, &format!("Rest Card {mv}"), 1, 1)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: mv,
            })
            .id();
        cards.push(id);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Long Rest", false, LONG_REST)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    fund(&mut runner, ManaType::Colorless, returned);
    runner
        .cast(spell)
        .x(returned as u32)
        .target_objects(&cards[..returned])
        .try_resolve()
        .expect("resolve Long Rest");
    let state = runner.state();
    let in_hand = cards
        .iter()
        .filter(|id| state.objects[id].zone == Zone::Hand)
        .count();
    (runner.life(P0), in_hand)
}

#[test]
fn long_rest_with_eight_returned_resets_life() {
    assert_eq!(long_rest(8), (20, 8));
}

#[test]
fn long_rest_with_fewer_than_eight_keeps_life() {
    assert_eq!(long_rest(7), (5, 7));
}

// ---------------------------------------------------------------------------
// Peer Pressure — "If you control more creatures of that type than each other
// player, you gain control of all creatures of that type." (CR 603.4 + CR 102.1)
// ---------------------------------------------------------------------------

const PEER_PRESSURE: &str = "Choose a creature type. If you control more creatures of that type than each other player, you gain control of all creatures of that type. (This effect lasts indefinitely.)";

#[test]
fn peer_pressure_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Peer Pressure", &[], &["Sorcery"], &[], PEER_PRESSURE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 tem `mine` Goblins e P1 tem `theirs`; P0 conjura Peer Pressure e escolhe
/// Goblin. Devolve quantos Goblins de P1 passaram para P0.
fn peer_pressure(mine: usize, theirs: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..mine {
        scenario
            .add_creature(P0, &format!("My Goblin {i}"), 1, 1)
            .with_subtypes(vec!["Goblin"]);
    }
    let mut their_goblins = Vec::new();
    for i in 0..theirs {
        let id = scenario
            .add_creature(P1, &format!("Their Goblin {i}"), 1, 1)
            .with_subtypes(vec!["Goblin"])
            .id();
        their_goblins.push(id);
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Peer Pressure", false, PEER_PRESSURE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).try_resolve();
    for _ in 0..3 {
        if runner.waiting_for_kind() == "Priority" {
            break;
        }
        runner
            .act(GameAction::ChooseOption {
                choice: "Goblin".to_string(),
            })
            .expect("choose Goblin");
    }
    let state = runner.state();
    their_goblins
        .iter()
        .filter(|id| state.objects[id].controller == P0)
        .count()
}

#[test]
fn peer_pressure_takes_the_type_when_you_lead() {
    assert_eq!(peer_pressure(2, 1), 1);
}

#[test]
fn peer_pressure_does_nothing_on_a_tie() {
    assert_eq!(peer_pressure(1, 1), 0);
}

#[test]
fn peer_pressure_does_nothing_when_an_opponent_leads() {
    assert_eq!(peer_pressure(1, 2), 0);
}

// ---------------------------------------------------------------------------
// Vesuvan Drifter — "If you reveal a creature card this way, this creature
// becomes a copy of that card until end of turn, except it has flying."
// (CR 701.20a + CR 608.2c)
// ---------------------------------------------------------------------------

const VESUVAN_DRIFTER: &str = "Flying\nYou may look at the top card of your library any time.\nAt the beginning of each combat, you may reveal the top card of your library. If you reveal a creature card this way, this creature becomes a copy of that card until end of turn, except it has flying.";

#[test]
fn vesuvan_drifter_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Vesuvan Drifter",
        &["Flying"],
        &["Creature"],
        &["Shapeshifter"],
        VESUVAN_DRIFTER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 controla o Vesuvan Drifter; o topo do grimório é uma criatura ou não.
/// Entra no combate, aceita revelar e devolve o nome do Drifter depois.
fn vesuvan_after_reveal(creature_on_top: bool) -> String {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drifter = scenario
        .add_creature_from_oracle(P0, "Vesuvan Drifter", 2, 3, VESUVAN_DRIFTER)
        .id();
    if creature_on_top {
        scenario.add_creature_to_library_top(P0, "Revealed Ogre", 5, 5);
    } else {
        scenario.add_land_to_library_top(P0, "Revealed Land");
    }
    let mut runner = scenario.build();
    let mut saw_trigger = false;
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("reveal");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                saw_trigger = true;
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } if saw_trigger => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("pass to combat");
            }
            _ => break,
        }
    }
    assert!(
        saw_trigger,
        "the beginning-of-combat trigger went on the stack"
    );
    runner.state().objects[&drifter].name.clone()
}

#[test]
fn vesuvan_drifter_copies_a_revealed_creature() {
    assert_eq!(vesuvan_after_reveal(true), "Revealed Ogre");
}

#[test]
fn vesuvan_drifter_stays_itself_when_a_land_is_revealed() {
    assert_eq!(vesuvan_after_reveal(false), "Vesuvan Drifter");
}

// ---------------------------------------------------------------------------
// Éowyn, Lady of Rohan — "If that creature is equipped, it gains first strike
// and vigilance until end of turn instead." (CR 614.1a + CR 301.5)
// ---------------------------------------------------------------------------

const EOWYN: &str = "At the beginning of combat on your turn, target creature gains your choice of first strike or vigilance until end of turn. If that creature is equipped, it gains first strike and vigilance until end of turn instead.\nEquip abilities you activate cost {1} less to activate.";

#[test]
fn eowyn_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Éowyn, Lady of Rohan",
        &[],
        &["Creature"],
        &["Human", "Noble"],
        EOWYN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Éowyn mira o Bear no início do combate; o Bear tem um Equipamento ou não.
/// Devolve (primeira ataque, vigilância, quantas vezes a escolha foi pedida).
fn eowyn(equipped: bool) -> (bool, bool, usize) {
    use engine::game::game_object::AttachTarget;
    use engine::game::layers::evaluate_layers;
    use engine::types::ability::TargetRef;
    use engine::types::card_type::CoreType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Éowyn, Lady of Rohan", 3, 4, EOWYN);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let gear = scenario.add_creature(P0, "Gear", 0, 1).id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&gear).unwrap();
        obj.card_types.core_types = vec![CoreType::Artifact];
        obj.card_types.subtypes = vec!["Equipment".to_string()];
        obj.base_card_types = obj.card_types.clone();
        if equipped {
            obj.attached_to = Some(AttachTarget::Object(bear));
        }
    }
    if equipped {
        let host = runner.state_mut().objects.get_mut(&bear).unwrap();
        host.attachments.push(gear);
    }
    evaluate_layers(runner.state_mut());
    runner.advance_to_phase(Phase::BeginCombat);
    let mut choices = 0;
    for _ in 0..30 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(bear)),
                }
            }
            WaitingFor::ChooseOneOfBranch { .. } => {
                choices += 1;
                engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .unwrap()
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected wait: {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    let state = runner.state();
    let bear = &state.objects[&bear];
    (
        bear.has_keyword(&Keyword::FirstStrike),
        bear.has_keyword(&Keyword::Vigilance),
        choices,
    )
}

#[test]
fn eowyn_gives_both_keywords_to_an_equipped_creature() {
    assert_eq!(eowyn(true), (true, true, 0));
}

#[test]
fn eowyn_offers_the_choice_to_an_unequipped_creature() {
    let (first_strike, vigilance, choices) = eowyn(false);
    assert_eq!(choices, 1);
    assert!(
        first_strike != vigilance,
        "exactly one keyword: {first_strike} {vigilance}"
    );
}

// ---------------------------------------------------------------------------
// Kalitas, Bloodchief of Ghet — "If that creature dies this way, create a black
// Vampire creature token. Its power is equal to that creature's power and its
// toughness is equal to that creature's toughness." (CR 608.2c + CR 111.3)
// ---------------------------------------------------------------------------

const KALITAS: &str = "{B}{B}{B}, {T}: Destroy target creature. If that creature dies this way, create a black Vampire creature token. Its power is equal to that creature's power and its toughness is equal to that creature's toughness.";

const KALITAS_FREE: &str = "{T}: Destroy target creature. If that creature dies this way, create a black Vampire creature token. Its power is equal to that creature's power and its toughness is equal to that creature's toughness.";

#[test]
fn kalitas_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kalitas, Bloodchief of Ghet",
        &[],
        &["Creature"],
        &["Vampire", "Warlock"],
        KALITAS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Kalitas (custo só {T}) destrói um 4/5 de P1, que pode ser indestrutível.
/// Devolve o P/T das fichas Vampire de P0.
fn kalitas(indestructible: bool) -> Vec<(i32, i32)> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let kalitas = scenario
        .add_creature_from_oracle(P0, "Kalitas, Bloodchief of Ghet", 3, 3, KALITAS_FREE)
        .id();
    let victim = if indestructible {
        scenario
            .add_creature(P1, "Victim", 4, 5)
            .with_keyword(Keyword::Indestructible)
            .id()
    } else {
        scenario.add_creature(P1, "Victim", 4, 5).id()
    };
    let mut runner = scenario.build();
    runner
        .activate(kalitas, 0)
        .target_objects(&[victim])
        .resolve();
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|o| o.controller == P0 && o.name == "Vampire")
        .map(|o| (o.power.unwrap_or(0), o.toughness.unwrap_or(0)))
        .collect()
}

#[test]
fn kalitas_copies_the_dead_creatures_power_and_toughness() {
    assert_eq!(kalitas(false), vec![(4, 5)]);
}

#[test]
fn kalitas_makes_no_vampire_when_the_creature_survives() {
    assert_eq!(kalitas(true), Vec::<(i32, i32)>::new());
}

// ---------------------------------------------------------------------------
// Check for Traps — "If an instant card or a card with flash is exiled this
// way, they lose 1 life. Otherwise, you lose 1 life." (CR 608.2c)
// ---------------------------------------------------------------------------

const CHECK_FOR_TRAPS: &str = "Target opponent reveals their hand. You choose a nonland card from it. Exile that card. If an instant card or a card with flash is exiled this way, they lose 1 life. Otherwise, you lose 1 life.";

#[test]
fn check_for_traps_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Check for Traps", &[], &["Sorcery"], &[], CHECK_FOR_TRAPS);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[derive(Clone, Copy)]
enum TrapCard {
    Instant,
    FlashCreature,
    Sorcery,
}

/// P1 tem só uma carta não-terreno na mão; P0 conjura Check for Traps.
/// Devolve (vida de P0, vida de P1, a carta foi exilada).
fn check_for_traps(card: TrapCard) -> (i32, i32, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let caught = match card {
        TrapCard::Instant => scenario
            .add_spell_to_hand_from_oracle(P1, "Caught Instant", true, "Draw a card.")
            .id(),
        TrapCard::Sorcery => scenario
            .add_spell_to_hand_from_oracle(P1, "Caught Sorcery", false, "Draw a card.")
            .id(),
        TrapCard::FlashCreature => scenario
            .add_creature_to_hand(P1, "Caught Flash", 2, 2)
            .with_keyword(Keyword::Flash)
            .id(),
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Check for Traps", false, CHECK_FOR_TRAPS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).target_player(P1).try_resolve();
    for _ in 0..10 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .find(|a| format!("{a:?}").contains(&format!("{}", caught.0)))
                .expect("the caught card is a legal choice"),
        };
        runner.act(action).expect("accepted");
    }
    let state = runner.state();
    (
        state.players[P0.0 as usize].life,
        state.players[P1.0 as usize].life,
        state.objects[&caught].zone == Zone::Exile,
    )
}

#[test]
fn check_for_traps_punishes_the_opponent_for_an_instant() {
    assert_eq!(check_for_traps(TrapCard::Instant), (20, 19, true));
}

#[test]
fn check_for_traps_punishes_the_opponent_for_a_flash_card() {
    assert_eq!(check_for_traps(TrapCard::FlashCreature), (20, 19, true));
}

#[test]
fn check_for_traps_costs_you_life_for_a_sorcery() {
    assert_eq!(check_for_traps(TrapCard::Sorcery), (19, 20, true));
}
