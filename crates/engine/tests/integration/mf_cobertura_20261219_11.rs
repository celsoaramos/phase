//! Cartas da fila de cobertura do motor (rodada das 11h UTC de 19/12/2026).
//! A triagem achou estas cartas jogando no motor publicado: cada uma tem um
//! teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaType, ManaUnit};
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

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .is_ok()
}

// ---------------------------------------------------------------------------
// Surveyor's Scope
// ---------------------------------------------------------------------------

const SURVEYORS_SCOPE: &str = "{T}, Exile this artifact: Search your library for up to X basic land cards, where X is the number of players who control at least two more lands than you. Put those cards onto the battlefield, then shuffle.";

#[test]
fn surveyors_scope_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Surveyor's Scope", &[], &["Artifact"], &[], SURVEYORS_SCOPE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1 controls `opponent_lands` lands, P0 none; P0 has three basic Forests in
/// its library. Returns how many lands P0 controls after the Scope resolves.
fn surveyors_scope(opponent_lands: usize) -> usize {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scope = scenario
        .add_artifact_from_oracle(P0, "Surveyor's Scope", SURVEYORS_SCOPE)
        .id();
    for _ in 0..opponent_lands {
        scenario.add_basic_land(P1, ManaColor::Green);
    }
    let mut forests = Vec::new();
    for _ in 0..3 {
        forests.push(scenario.add_land_to_library_top(P0, "Forest").id());
    }
    let mut runner = scenario.build();
    for id in &forests {
        let obj = runner.state_mut().objects.get_mut(id).unwrap();
        obj.card_types.supertypes.push(Supertype::Basic);
        obj.card_types.subtypes.push("Forest".to_string());
        obj.base_card_types = obj.card_types.clone();
    }
    assert!(activate(&mut runner, scope, 0), "activate the Scope");
    answer_prompts(&mut runner);
    assert_eq!(
        runner.state().objects[&scope].zone,
        Zone::Exile,
        "the Scope exiles itself"
    );
    forests
        .iter()
        .filter(|id| runner.state().objects[&**id].zone == Zone::Battlefield)
        .count()
}

/// One opponent with two more lands than P0: X = 1, one Forest enters.
#[test]
fn surveyors_scope_fetches_one_land_per_player_ahead() {
    assert_eq!(surveyors_scope(2), 1);
}

/// Control: the opponent is only one land ahead, X = 0 and nothing enters.
#[test]
fn surveyors_scope_fetches_nothing_when_no_one_is_two_lands_ahead() {
    assert_eq!(surveyors_scope(1), 0);
}

// ---------------------------------------------------------------------------
// Key to the Archive
// ---------------------------------------------------------------------------

const KEY_TO_THE_ARCHIVE: &str = "This artifact enters tapped.\nWhen this artifact enters, draft a card from Key to the Archive's spellbook, then discard a card.\n{T}: Add two mana in any combination of colors.";

#[test]
fn key_to_the_archive_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Key to the Archive",
        &[],
        &["Artifact"],
        &[],
        KEY_TO_THE_ARCHIVE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 casts the Key with `spellbook` on it and one card in hand. Returns
/// (the Key is tapped, the hand's card names, graveyard size).
fn key_to_the_archive(spellbook: &[&str]) -> (bool, Vec<String>, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_cards_in_hand(P0, &["Old Card"]);
    let key = scenario
        .add_artifact_to_hand_from_oracle(P0, "Key to the Archive", KEY_TO_THE_ARCHIVE)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&key).unwrap().spellbook =
        spellbook.iter().map(|s| s.to_string()).collect();
    give_mana(&mut runner, &[ManaType::Colorless; 4]);
    let card_id = runner.state().objects[&key].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: key,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast the Key");
    answer_prompts(&mut runner);
    let state = runner.state();
    let hand: Vec<String> = state.players[0]
        .hand
        .iter()
        .map(|id| state.objects[id].name.clone())
        .collect();
    (
        state.objects[&key].tapped,
        hand,
        state.players[0].graveyard.len(),
    )
}

/// The Key enters tapped, a spellbook card is drafted and one card discarded:
/// the hand still holds one card, and one is in the graveyard.
#[test]
fn key_to_the_archive_drafts_then_discards() {
    let (tapped, hand, graveyard) =
        key_to_the_archive(&["Time Walk", "Ancestral Recall", "Black Lotus"]);
    assert!(tapped, "enters tapped");
    assert_eq!(hand.len(), 1, "drafted one, discarded one: {hand:?}");
    assert_eq!(graveyard, 1, "one card discarded");
}

/// Control: with no spellbook nothing is drafted, so the discard empties the
/// hand.
#[test]
fn key_to_the_archive_only_discards_without_a_spellbook() {
    let (_, hand, graveyard) = key_to_the_archive(&[]);
    assert!(hand.is_empty(), "nothing drafted: {hand:?}");
    assert_eq!(graveyard, 1);
}

/// The mana ability adds two mana.
#[test]
fn key_to_the_archive_taps_for_two_mana() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let key = scenario
        .add_artifact_from_oracle(P0, "Key to the Archive", KEY_TO_THE_ARCHIVE)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&key).unwrap().tapped = false;
    let index = runner.state().objects[&key]
        .abilities
        .iter()
        .position(|a| {
            matches!(
                a.effect.as_ref(),
                engine::types::ability::Effect::Mana { .. }
            )
        })
        .expect("mana ability");
    assert!(activate(&mut runner, key, index), "tap for mana");
    answer_prompts(&mut runner);
    assert_eq!(runner.state().players[0].mana_pool.total(), 2);
}

// ---------------------------------------------------------------------------
// The Legend of Yangchen
// ---------------------------------------------------------------------------

const THE_LEGEND_OF_YANGCHEN: &str = "(As this Saga enters and after your draw step, add a lore counter.)\nI — Starting with you, each player chooses up to one permanent with mana value 3 or greater from among permanents your opponents control. Exile those permanents.\nII — You may have target opponent draw three cards. If you do, draw three cards.\nIII — Exile this Saga, then return it to the battlefield transformed under your control.";

#[test]
fn the_legend_of_yangchen_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "The Legend of Yangchen",
        &[],
        &["Enchantment"],
        &["Saga"],
        THE_LEGEND_OF_YANGCHEN,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// The Saga with one lore counter reaches chapter II after P0's draw step.
/// Returns (P0 hand growth, P1 hand growth).
fn yangchen_chapter_two(accept: bool) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Upkeep);
    let names: Vec<String> = (0..10).map(|i| format!("Card {i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    scenario.with_library_top(P0, &refs);
    scenario.with_library_top(P1, &refs);
    let saga = scenario
        .add_creature(P0, "The Legend of Yangchen", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(THE_LEGEND_OF_YANGCHEN)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 1);
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::PreCombatMain);
    // Hand sizes after the draw step, before chapter II resolves.
    let before0 = runner.state().players[P0.0 as usize].hand.len();
    let before1 = runner.state().players[P1.0 as usize].hand.len();
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decide");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("an action");
                runner.act(action).expect("answer");
            }
        }
    }
    (
        runner.state().players[P0.0 as usize].hand.len() - before0,
        runner.state().players[P1.0 as usize].hand.len() - before1,
    )
}

/// Chapter II accepted: the opponent draws three, then P0 draws three.
#[test]
fn yangchen_chapter_two_both_players_draw_three() {
    assert_eq!(yangchen_chapter_two(true), (3, 3));
}

/// Control: declined, nobody draws.
#[test]
fn yangchen_chapter_two_declined_draws_nothing() {
    assert_eq!(yangchen_chapter_two(false), (0, 0));
}

// ---------------------------------------------------------------------------
// Prowl, Stoic Strategist
// ---------------------------------------------------------------------------

const PROWL: &str = "More Than Meets the Eye {2}{W} (You may cast this card converted for {2}{W}.)\nWhenever Prowl attacks, exile up to one other target tapped creature or Vehicle. For as long as that card remains exiled, its owner may play it.\nWhenever a player plays a card exiled with Prowl, you draw a card and convert Prowl.";

#[test]
fn prowl_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Prowl, Stoic Strategist",
        &["More Than Meets the Eye"],
        &["Legendary", "Artifact", "Creature"],
        &["Robot"],
        PROWL,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Prowl attacks with P1's 2/2 `tapped` or not. Returns the 2/2's zone, and
/// whether P1 may then cast it from exile.
fn prowl_attack(tapped: bool) -> (Zone, bool) {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let prowl = scenario
        .add_creature_from_oracle(P0, "Prowl, Stoic Strategist", 3, 3, PROWL)
        .id();
    let bear = scenario.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&bear).unwrap().tapped = tapped;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(prowl, AttackTarget::Player(P1))])
        .expect("attack");
    answer_prompts(&mut runner);
    let zone = runner.state().objects[&bear].zone;
    let playable = zone == Zone::Exile
        && runner.state().objects[&bear]
            .casting_permissions
            .iter()
            .any(|_| true);
    (zone, playable)
}

/// A tapped opposing creature is exiled, and its owner may play it.
#[test]
fn prowl_exiles_a_tapped_creature() {
    assert_eq!(prowl_attack(true), (Zone::Exile, true));
}

/// Control: an untapped creature is not a legal target and stays.
#[test]
fn prowl_ignores_an_untapped_creature() {
    assert_eq!(prowl_attack(false).0, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Rex, Cyber-Hound — "~ has all activated abilities of all cards in exile with
// brain counters on them"
// ---------------------------------------------------------------------------

const REX_CYBER_HOUND: &str = "Whenever Rex deals combat damage to a player, they mill two cards and you get {E}{E} (two energy counters).\nPay {E}{E}: Choose target creature card in a graveyard. Exile it with a brain counter on it. Activate only as a sorcery.\nRex has all activated abilities of all cards in exile with brain counters on them.";

const LIFE_BEAST: &str = "{T}: You gain 3 life.";

#[test]
fn rex_cyber_hound_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Rex, Cyber-Hound",
        &[],
        &["Artifact", "Creature"],
        &["Robot", "Dog"],
        REX_CYBER_HOUND,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

fn gain_life_index(runner: &GameRunner, id: ObjectId) -> Option<usize> {
    runner.state().objects[&id].abilities.iter().position(|a| {
        a.kind == engine::types::ability::AbilityKind::Activated
            && matches!(*a.effect, engine::types::ability::Effect::GainLife { .. })
    })
}

/// Rex pays {E}{E} and exiles P1's creature card from the graveyard with a
/// brain counter; Rex then taps for that card's "{T}: You gain 3 life."
#[test]
fn rex_exiles_with_a_brain_counter_and_gains_the_ability() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let rex = scenario
        .add_creature_from_oracle(P0, "Rex, Cyber-Hound", 2, 2, REX_CYBER_HOUND)
        .id();
    let beast = scenario
        .add_creature_to_graveyard(P1, "Life Beast", 2, 2)
        .from_oracle_text(LIFE_BEAST)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].energy = 2;
    assert_eq!(gain_life_index(&runner, rex), None, "no ability before");
    let index = runner.state().objects[&rex]
        .abilities
        .iter()
        .position(|a| a.kind == engine::types::ability::AbilityKind::Activated)
        .expect("Rex's exile ability");
    assert!(activate(&mut runner, rex, index), "activate Rex");
    answer_prompts(&mut runner);
    assert_eq!(runner.state().objects[&beast].zone, Zone::Exile);
    assert_eq!(
        runner.state().objects[&beast]
            .counters
            .get(&CounterType::Generic("brain".to_string()))
            .copied()
            .unwrap_or(0),
        1,
        "exiled with a brain counter: {:?}",
        runner.state().objects[&beast].counters
    );
    assert_eq!(runner.state().players[0].energy, 0, "paid {{E}}{{E}}");
    let granted = gain_life_index(&runner, rex).expect("Rex has the exiled card's ability");
    let life = runner.state().players[0].life;
    assert!(
        activate(&mut runner, rex, granted),
        "activate the granted ability"
    );
    answer_prompts(&mut runner);
    assert_eq!(runner.state().players[0].life, life + 3);
}

/// Control: a card in exile WITHOUT a brain counter gives Rex nothing.
#[test]
fn rex_ignores_an_exiled_card_without_a_brain_counter() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let rex = scenario
        .add_creature_from_oracle(P0, "Rex, Cyber-Hound", 2, 2, REX_CYBER_HOUND)
        .id();
    scenario
        .add_creature_to_exile(P1, "Life Beast", 2, 2)
        .from_oracle_text(LIFE_BEAST);
    let runner = scenario.build();
    assert_eq!(gain_life_index(&runner, rex), None);
}

// ---------------------------------------------------------------------------
// Primeval Spawn — "If this creature would enter and it wasn't cast or no mana
// was spent to cast it, exile it instead."
// ---------------------------------------------------------------------------

const PRIMEVAL_SPAWN_ENTRY: &str =
    "If this creature would enter and it wasn't cast or no mana was spent to cast it, exile it instead.";

#[test]
fn primeval_spawn_entry_line_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Primeval Spawn",
        &[],
        &["Creature"],
        &["Avatar"],
        PRIMEVAL_SPAWN_ENTRY,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts the Spawn from hand with mana cost `generic` (paid with that much
/// colorless). Returns the Spawn's zone afterwards.
fn primeval_spawn_cast(generic: u32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spawn = scenario
        .add_creature_to_hand_from_oracle(P0, "Primeval Spawn", 10, 10, PRIMEVAL_SPAWN_ENTRY)
        .with_mana_cost(engine::types::mana::ManaCost::generic(generic))
        .id();
    let mut runner = scenario.build();
    give_mana(&mut runner, &vec![ManaType::Colorless; generic as usize]);
    let card_id = runner.state().objects[&spawn].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spawn,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast the Spawn");
    answer_prompts(&mut runner);
    runner.state().objects[&spawn].zone
}

/// Control: cast with mana spent, it stays on the battlefield.
#[test]
fn primeval_spawn_cast_with_mana_stays() {
    assert_eq!(primeval_spawn_cast(3), Zone::Battlefield);
}

/// Cast with no mana spent (it costs nothing here): exiled instead.
#[test]
fn primeval_spawn_cast_without_mana_is_exiled() {
    assert_eq!(primeval_spawn_cast(0), Zone::Exile);
}

/// Put onto the battlefield without being cast (reanimated): exiled instead.
#[test]
fn primeval_spawn_reanimated_is_exiled() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spawn = scenario
        .add_creature_to_graveyard(P0, "Primeval Spawn", 10, 10)
        .from_oracle_text(PRIMEVAL_SPAWN_ENTRY)
        .id();
    let zombify = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Zombify",
            false,
            "Return target creature card from your graveyard to the battlefield.",
        )
        .with_mana_cost(engine::types::mana::ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&zombify].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: zombify,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("cast Zombify");
    answer_prompts(&mut runner);
    assert_eq!(
        runner.state().objects[&zombify].zone,
        Zone::Graveyard,
        "Zombify resolved"
    );
    assert_eq!(runner.state().objects[&spawn].zone, Zone::Exile);
}

#[test]
fn primeval_spawn_full_card_has_no_coverage_gaps() {
    let full = "If this creature would enter and it wasn't cast or no mana was spent to cast it, exile it instead.\nVigilance, trample, lifelink\nWhen this creature leaves the battlefield, exile the top ten cards of your library. You may cast any number of spells with total mana value 10 or less from among them without paying their mana costs.";
    let gaps = gaps_with_subtypes(
        "Primeval Spawn",
        &["Vigilance", "Trample", "Lifelink"],
        &["Creature"],
        &["Avatar"],
        full,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}
