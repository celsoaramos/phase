//! Cartas da fila de cobertura do motor (rodada H, 12h UTC de 16/12/2026,
//! sessão manual). Cada carta tem um teste que a JOGA e o caso de controle.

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

// ---------------------------------------------------------------------------
// Chandra, Fire of Kaladesh — "If Chandra has dealt 3 or more damage this
// turn, exile her, then return her to the battlefield transformed …"
// (CR 120.1 + CR 603.4 + CR 201.5).
// ---------------------------------------------------------------------------

const CHANDRA: &str = "Whenever you cast a red spell, untap Chandra.\n{T}: Chandra deals 1 damage to target player or planeswalker. If Chandra has dealt 3 or more damage this turn, exile her, then return her to the battlefield transformed under her owner's control.";

#[test]
fn chandra_fire_of_kaladesh_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Chandra, Fire of Kaladesh",
        &[],
        &["Creature"],
        &["Human", "Shaman"],
        CHANDRA,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Ativa a habilidade de {T} da Chandra três vezes no mesmo turno (desvirando-a
/// entre uma e outra) e devolve a encarnação dela depois de cada ativação.
fn chandra_incarnations() -> Vec<u64> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chandra = scenario
        .add_creature_from_oracle(P0, "Chandra, Fire of Kaladesh", 2, 2, CHANDRA)
        .id();
    let mut runner = scenario.build();
    attach_roaring_flame(&mut runner, chandra);
    let mut seen = Vec::new();
    for _ in 0..3 {
        runner.state_mut().objects.get_mut(&chandra).unwrap().tapped = false;
        runner
            .act(GameAction::ActivateAbility {
                source_id: chandra,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activate Chandra");
        answer_prompts(&mut runner);
        seen.push(runner.state().objects[&chandra].incarnation);
    }
    let obj = &runner.state().objects[&chandra];
    assert_eq!(obj.zone, Zone::Battlefield, "Chandra volta ao campo");
    assert!(obj.transformed, "Chandra volta transformada");
    assert_eq!(obj.name, "Chandra, Roaring Flame");
    seen
}

/// O verso planeswalker da Chandra (a carta de teste vem só com a frente).
fn attach_roaring_flame(runner: &mut GameRunner, chandra: ObjectId) {
    use engine::game::game_object::BackFaceData;
    use engine::types::card::LayoutKind;
    use engine::types::card_type::{CardType, CoreType};
    use engine::types::mana::ManaColor;
    runner
        .state_mut()
        .objects
        .get_mut(&chandra)
        .unwrap()
        .back_face = Some(BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Chandra, Roaring Flame".to_string(),
        power: None,
        toughness: None,
        loyalty: Some(4),
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types: vec![CoreType::Planeswalker],
            subtypes: vec!["Chandra".to_string()],
        },
        mana_cost: ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![ManaColor::Red],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: Some(LayoutKind::Transform),
        parse_warnings: vec![],
    });
}

#[test]
fn chandra_leaves_and_returns_only_after_the_third_damage() {
    let seen = chandra_incarnations();
    assert_eq!(seen[0], seen[1], "1 e 2 de dano: Chandra fica: {seen:?}");
    assert_ne!(
        seen[1], seen[2],
        "3 de dano: Chandra é exilada e volta (objeto novo): {seen:?}"
    );
}

// ---------------------------------------------------------------------------
// Skull Raid — "If fewer than two cards were discarded this way, you draw
// cards equal to the difference." (CR 608.2c)
// ---------------------------------------------------------------------------

const SKULL_RAID: &str = "Target opponent discards two cards. If fewer than two cards were discarded this way, you draw cards equal to the difference.";

#[test]
fn skull_raid_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Skull Raid", &[], &["Sorcery"], &[], SKULL_RAID);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 conjura Skull Raid com `opponent_hand` cartas na mão de P1. Devolve
/// quantas cartas P0 comprou.
fn skull_raid_draws(opponent_hand: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..opponent_hand {
        scenario.add_card_to_hand(P1, &format!("Opp Card {i}"));
    }
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Library {i}"));
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Skull Raid", false, SKULL_RAID)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    let before = hand_size(&runner, P0) - 1;
    assert!(try_cast(&mut runner, spell), "cast Skull Raid");
    answer_prompts(&mut runner);
    hand_size(&runner, P0) - before
}

#[test]
fn skull_raid_draws_the_difference_when_the_opponent_discards_one() {
    assert_eq!(skull_raid_draws(1), 1);
    assert_eq!(skull_raid_draws(0), 2);
}

#[test]
fn skull_raid_draws_nothing_when_two_cards_were_discarded() {
    assert_eq!(skull_raid_draws(3), 0);
}

// ---------------------------------------------------------------------------
// "If you would lose the game, instead …" (CR 104.3 + CR 614.1a) — when the
// parser can't read the whole "instead" body (Lich's Mirror's shuffle chain),
// the replacement stays an executeless stub the engine never applies, so
// coverage must report it.
// ---------------------------------------------------------------------------

#[test]
fn lose_the_game_replacement_is_reported_as_a_gap() {
    let gaps = gaps_with_subtypes(
        "Lich's Mirror",
        &[],
        &["Artifact"],
        &[],
        "If you would lose the game, instead shuffle your hand, your graveyard, and all permanents you own into your library, then draw seven cards and your life total becomes 20.",
    );
    assert!(
        gaps.iter().any(|g| g == "Replacement:game_end_stub"),
        "gaps: {gaps:?}"
    );
}

#[test]
fn ordinary_replacement_is_not_reported_as_game_end_gap() {
    let gaps = gaps_with_subtypes(
        "Test Shield",
        &[],
        &["Enchantment"],
        &[],
        "If a source would deal damage to you, prevent 1 of that damage.",
    );
    assert!(
        !gaps.iter().any(|g| g == "Replacement:game_end_stub"),
        "gaps: {gaps:?}"
    );
}

// ---------------------------------------------------------------------------
// "Create a … creature token. It has "This token's power and toughness are
// each equal to …"" (Ajani Goldmane, Daxos the Returned, Saproling Burst).
// CR 111.4 + CR 604.3.
// ---------------------------------------------------------------------------

const AVATAR: &str = "Create a white Avatar creature token. It has \"This token's power and toughness are each equal to your life total.\"";

#[test]
fn token_with_quoted_cda_sentence_has_no_coverage_gaps() {
    for (name, types, text) in [
        ("Avatar Test", &["Sorcery"][..], AVATAR),
        (
            "Daxos Test",
            &["Sorcery"][..],
            "Create a white and black Spirit enchantment creature token. It has \"This creature's power and toughness are each equal to the number of experience counters you have.\"",
        ),
    ] {
        let gaps = gaps_with_subtypes(name, &[], types, &[], text);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}

fn cast_sorcery(text: &str) -> GameRunner {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Sorcery", false, text)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast");
    answer_prompts(&mut runner);
    runner
}

fn p0_tokens(runner: &GameRunner) -> Vec<ObjectId> {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].is_token && state.objects[id].controller == P0)
        .collect()
}

#[test]
fn avatar_token_tracks_its_controllers_life_total() {
    let mut runner = cast_sorcery(AVATAR);
    let tokens = p0_tokens(&runner);
    assert_eq!(tokens.len(), 1, "uma ficha Avatar");
    let avatar = tokens[0];
    let life = runner.state().players[0].life;
    assert_eq!(power_of(&runner, avatar), life, "P = vida");
    runner.state_mut().players[0].life = 7;
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(power_of(&runner, avatar), 7, "acompanha a vida");
    assert_eq!(
        runner.state().objects[&avatar]
            .toughness
            .unwrap_or_default(),
        7
    );
}

#[test]
fn unquoted_it_has_keyword_sentence_is_not_folded() {
    let runner = cast_sorcery("Create a 1/1 white Spirit creature token. It has flying.");
    let tokens = p0_tokens(&runner);
    assert_eq!(tokens.len(), 1);
    assert_eq!(power_of(&runner, tokens[0]), 1);
}

// ---------------------------------------------------------------------------
// Worldfire — "Exile all cards from all hands and graveyards." (CR 400.1)
// ---------------------------------------------------------------------------

const WORLDFIRE: &str = "Exile all permanents. Exile all cards from all hands and graveyards. Each player's life total becomes 1.";

#[test]
fn worldfire_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Worldfire", &[], &["Sorcery"], &[], WORLDFIRE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn worldfire_empties_hands_and_graveyards_but_not_libraries() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Bear", 2, 2);
    scenario.add_card_to_hand(P0, "Kept In Hand");
    scenario.add_card_to_hand(P1, "Opp Hand");
    scenario.add_land_to_graveyard(P1, "Opp Grave");
    scenario.add_card_to_library_top(P1, "Opp Library");
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Worldfire", false, WORLDFIRE)
        .with_mana_cost(free())
        .id();
    let mut runner = scenario.build();
    assert!(try_cast(&mut runner, spell), "cast Worldfire");
    answer_prompts(&mut runner);
    let state = runner.state();
    assert!(state.battlefield.is_empty(), "campo vazio");
    for p in 0..2 {
        assert!(state.players[p].hand.is_empty(), "mão {p} vazia");
        assert_eq!(state.players[p].life, 1, "vida {p} = 1");
    }
    assert!(
        state.players[1].graveyard.is_empty(),
        "cemitério do oponente vazio"
    );
    assert_eq!(state.players[1].library.len(), 1, "grimório fica");
}

// ---------------------------------------------------------------------------
// Kaito Shizuki — "At the beginning of your end step, if Kaito entered this
// turn, he phases out." The planeswalker is named by its type word alone
// (CR 201.5c); the quoted "This token" of the −2 is not its name.
// ---------------------------------------------------------------------------

const KAITO_SHIZUKI: &str = "At the beginning of your end step, if Kaito entered this turn, he phases out.\n[+1]: Draw a card. Then discard a card unless you attacked this turn.\n[\u{2212}2]: Create a 1/1 blue Ninja creature token with \"This token can't be blocked.\"\n[\u{2212}7]: You get an emblem with \"Whenever a creature you control deals combat damage to a player, search your library for a blue or black creature card, put it onto the battlefield, then shuffle.\"";

#[test]
fn kaito_shizuki_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kaito Shizuki",
        &[],
        &["Planeswalker"],
        &["Kaito"],
        KAITO_SHIZUKI,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn kaito_shizuki_phased_out_at_end_step(entered_this_turn: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let id = {
        let mut builder =
            scenario.add_planeswalker_from_oracle(P0, "Kaito Shizuki", "Kaito", 3, KAITO_SHIZUKI);
        if entered_this_turn {
            builder.with_summoning_sickness();
        }
        builder.id()
    };
    let mut runner = scenario.build();
    if !entered_this_turn {
        let turn = runner.state().turn_number;
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_end_step();
    answer_prompts(&mut runner);
    runner.state().objects[&id].is_phased_out()
}

#[test]
fn kaito_shizuki_phases_out_the_turn_he_entered() {
    assert!(kaito_shizuki_phased_out_at_end_step(true));
}

#[test]
fn kaito_shizuki_stays_when_he_entered_on_an_earlier_turn() {
    assert!(!kaito_shizuki_phased_out_at_end_step(false));
}

// ---------------------------------------------------------------------------
// Void Stalker — "Put this creature and target creature on top of their
// owners' libraries, then those players shuffle their libraries." (CR 701.24c)
// ---------------------------------------------------------------------------

const VOID_STALKER: &str = "{2}{U}, {T}: Put this creature and target creature on top of their owners' libraries, then those players shuffle their libraries.";

#[test]
fn void_stalker_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Void Stalker",
        &[],
        &["Creature"],
        &["Elemental"],
        VOID_STALKER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

#[test]
fn void_stalker_sends_itself_and_the_target_to_their_owners_libraries() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let stalker = scenario
        .add_creature_from_oracle(P0, "Void Stalker", 2, 3, VOID_STALKER)
        .id();
    let ogre = scenario.add_creature(P1, "Ogre", 3, 3).id();
    let bystander = scenario.add_creature(P1, "Bystander", 1, 1).id();
    for i in 0..3 {
        scenario.add_card_to_library_top(P0, &format!("Mine {i}"));
        scenario.add_card_to_library_top(P1, &format!("Theirs {i}"));
    }
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&stalker)
        .unwrap()
        .summoning_sick = false;
    give_mana(
        &mut runner,
        &[ManaType::Blue, ManaType::Colorless, ManaType::Colorless],
    );
    runner
        .act(GameAction::ActivateAbility {
            source_id: stalker,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate Void Stalker");
    for _ in 0..12 {
        if let WaitingFor::TargetSelection { .. } = runner.state().waiting_for {
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(engine::types::ability::TargetRef::Object(ogre)),
                })
                .expect("target the Ogre");
            continue;
        }
        break;
    }
    answer_prompts(&mut runner);
    let state = runner.state();
    assert_eq!(state.objects[&stalker].zone, Zone::Library, "Void Stalker");
    assert!(state.players[0].library.contains(&stalker));
    assert_eq!(state.objects[&ogre].zone, Zone::Library, "Ogre alvo");
    assert!(
        state.players[1].library.contains(&ogre),
        "no grimório do dono"
    );
    assert_eq!(
        state.objects[&bystander].zone,
        Zone::Battlefield,
        "quem não foi alvo fica"
    );
}

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}
