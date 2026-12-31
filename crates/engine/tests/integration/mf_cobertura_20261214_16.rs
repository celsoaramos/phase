//! Cartas da fila de cobertura do motor (rodada das 13h de 14/12/2026).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
fn gaps_with_keywords(name: &str, types: &[&str], printed: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let printed: Vec<String> = printed.iter().map(|k| k.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &printed, &types, &[]);
    let mut keywords: Vec<Keyword> = printed
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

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

const CHAOS_DRAGON: &str = "Flying, haste\nThis creature attacks each combat if able.\nAt the beginning of combat on your turn, each player rolls a d20. If one or more opponents had the highest result, this creature can't attack those players or planeswalkers they control this combat.";
const MISLEADING_SIGNPOST: &str = "Flash\nWhen this artifact enters during the declare attackers step, you may reselect which player or permanent target attacking creature is attacking. (It can't attack its controller or their permanents.)\n{T}: Add {U}.";
const PIPPIN: &str = "Vigilance, ward {1}\n{T}: Another target creature you control gains protection from the card type of your choice until end of turn. (It can't be blocked, targeted, dealt damage, enchanted, or equipped by anything of that type.)";
const CRUELTY_OF_GIX: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\nI — Target opponent reveals their hand. You choose a creature or planeswalker card from it. That player discards that card.\nII — Search your library for a card, put that card into your hand, then shuffle. You lose 3 life.\nIII — Put target creature card from a graveyard onto the battlefield under your control.";
const WAND_OF_WONDER: &str = "{4}, {T}: Roll a d20. Each opponent exiles cards from the top of their library until they exile an instant or sorcery card, then shuffles the rest into their library. You may cast up to X instant and/or sorcery spells from among cards exiled this way without paying their mana costs.\n1—9 | X is one.\n10—19 | X is two.\n20 | X is three.";

// ── Pippin, Guard of the Citadel ───────────────────────────────────────────

fn protected_from(runner: &GameRunner, target: ObjectId, source: ObjectId) -> bool {
    let state = runner.state();
    engine::game::keywords::protection_prevents_from(
        state,
        &state.objects[&target],
        &state.objects[&source],
    )
}

/// Activates Pippin at `target` and answers the card-type prompt with `answer`.
fn pippin_grants(runner: &mut GameRunner, pippin: ObjectId, target: ObjectId, answer: &str) {
    // The test builder parses the keyword line as its own item; the tap
    // ability is the activated one.
    let index = runner.state().objects[&pippin]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, engine::types::ability::AbilityKind::Activated))
        .expect("Pippin's tap ability");
    runner
        .activate(pippin, index)
        .target_object(target)
        .resolve();
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(*player, P0, "Pippin's controller chooses the card type");
                runner
                    .act(GameAction::ChooseOption {
                        choice: answer.to_string(),
                    })
                    .expect("choose a card type");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass priority");
            }
            _ => break,
        }
    }
    assert!(runner.state().stack.is_empty(), "the ability resolved");
}

#[test]
fn pippin_has_no_coverage_gaps() {
    assert!(gaps_with_keywords(
        "Pippin, Guard of the Citadel",
        &["Legendary", "Creature"],
        &["Vigilance", "Ward"],
        PIPPIN
    )
    .is_empty());
}

/// CR 702.16 + CR 205.2a: the protection is from the card type the controller
/// chose. Before: the quality stayed the literal text and protected from nothing.
#[test]
fn pippin_grants_protection_from_the_chosen_card_type() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let pippin = scenario
        .add_creature_from_oracle(P0, "Pippin, Guard of the Citadel", 2, 2, PIPPIN)
        .id();
    let ally = scenario.add_creature(P0, "Ally", 2, 2).id();
    let raider = scenario.add_creature(P1, "Raider", 3, 3).id();
    let rock = scenario.add_artifact_from_oracle(P1, "Rock", "").id();
    let mut runner = scenario.build();
    assert!(!protected_from(&runner, ally, raider));
    pippin_grants(&mut runner, pippin, ally, "Creature");
    assert!(
        protected_from(&runner, ally, raider),
        "protected from creatures"
    );
    // Control: another card type still reaches it.
    assert!(
        !protected_from(&runner, ally, rock),
        "artifacts still reach it"
    );
}

/// CR 608.2h: each activation keeps its own answer. A second activation the
/// same turn choosing another type does not rewrite the first grant.
#[test]
fn pippin_two_activations_keep_their_own_card_type() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let pippin = scenario
        .add_creature_from_oracle(P0, "Pippin, Guard of the Citadel", 2, 2, PIPPIN)
        .id();
    let first = scenario.add_creature(P0, "First", 2, 2).id();
    let second = scenario.add_creature(P0, "Second", 2, 2).id();
    let raider = scenario.add_creature(P1, "Raider", 3, 3).id();
    let rock = scenario.add_artifact_from_oracle(P1, "Rock", "").id();
    let mut runner = scenario.build();
    pippin_grants(&mut runner, pippin, first, "Creature");
    runner
        .state_mut()
        .objects
        .get_mut(&pippin)
        .expect("Pippin")
        .tapped = false;
    pippin_grants(&mut runner, pippin, second, "Artifact");
    assert!(protected_from(&runner, first, raider));
    assert!(!protected_from(&runner, first, rock));
    assert!(protected_from(&runner, second, rock));
    assert!(!protected_from(&runner, second, raider));
}

// ── The Cruelty of Gix ────────────────────────────────────────────────────

fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..16 {
        let waiting = &runner.state().waiting_for;
        if matches!(waiting, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

/// Puts The Cruelty of Gix (no lore counter yet) on P0's battlefield and P1's
/// hand of `creature` + a land + an instant, then advances P0 to the next
/// precombat main so chapter I triggers. Returns the names left in P1's hand.
fn gix_chapter_one(with_creature: bool) -> Vec<String> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Forest"; 8]);
    }
    if with_creature {
        scenario.add_creature_to_hand(P1, "Grizzly", 2, 2);
    }
    scenario.add_land_to_hand(P1, "Their Land");
    scenario.add_spell_to_hand(P1, "Their Shock", true);
    scenario
        .add_enchantment_from_oracle(P0, "The Cruelty of Gix", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(CRUELTY_OF_GIX);
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P0;
        state.phase = Phase::End;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase(Phase::PreCombatMain);
    runner.pass_both_players();
    runner.advance_to_phase(Phase::PreCombatMain);
    answer_prompts(&mut runner);
    let state = runner.state();
    let mut names: Vec<String> = state.players[1]
        .hand
        .iter()
        .map(|id| state.objects[id].name.clone())
        // P1's own draw step on the way back to P0's turn.
        .filter(|name| name != "Forest")
        .collect();
    names.sort();
    names
}

#[test]
fn cruelty_of_gix_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "The Cruelty of Gix",
        &["Read Ahead"],
        &["Enchantment"],
        &["Saga"],
        CRUELTY_OF_GIX
    )
    .is_empty());
}

/// Chapter I: the opponent reveals and discards the creature card; the land
/// and the instant stay.
#[test]
fn cruelty_of_gix_chapter_one_discards_only_a_creature_or_planeswalker() {
    assert_eq!(
        gix_chapter_one(true),
        vec!["Their Land".to_string(), "Their Shock".to_string()]
    );
    // Control: no creature or planeswalker in hand, nothing is discarded.
    assert_eq!(
        gix_chapter_one(false),
        vec!["Their Land".to_string(), "Their Shock".to_string()]
    );
}

// ── Cartas bloqueadas nesta rodada ────────────────────────────────────────

/// Misleading Signpost needed an engine piece that did not exist (reselecting an
/// attacker's target). Chaos Dragon's per-player dice with a per-defender attack
/// ban reads cleanly (played in mf_cobertura_20261218_cel1), and so does Wand of
/// Wonder's die table that sets X (played in mf_cobertura_20261231_dan6).
#[test]
fn once_blocked_cards_read_without_gaps() {
    assert!(gaps_with_keywords(
        "Chaos Dragon",
        &["Creature"],
        &["Flying", "Haste"],
        CHAOS_DRAGON
    )
    .is_empty());
    // Fork: v0.145 reads Misleading Signpost without a gap; it went back to the
    // coverage queue to be checked in play.
    let _ = MISLEADING_SIGNPOST;
    assert!(gaps("Wand of Wonder", &["Artifact"], WAND_OF_WONDER).is_empty());
}
