//! Cartas da fila de cobertura do motor (rodada das 02h UTC de 15/12/2026).
//!
//! Primeiro as `ja_joga`: a triagem mediu estas cartas no motor publicado
//! (v0.145) e elas já jogam sem lacuna. Aqui ficam os testes que as JOGAM,
//! cada um com o caso de controle.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost};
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

/// Passes through turns (no attacks, prompts answered by `answer_prompts`)
/// until turn `turn` reaches `phase`.
fn advance_to(runner: &mut GameRunner, turn: u32, phase: Phase) {
    for _ in 0..60 {
        let state = runner.state();
        if state.turn_number >= turn && state.phase == phase {
            break;
        }
        if matches!(state.waiting_for, WaitingFor::DeclareAttackers { .. }) {
            runner
                .act(GameAction::DeclareAttackers {
                    attacks: vec![],
                    bands: vec![],
                })
                .expect("no attack");
            continue;
        }
        if matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            runner.pass_both_players();
        } else {
            answer_prompts(runner);
        }
    }
}

/// Control saga: every chapter only gains 1 life.
const NEUTRAL_SAGA: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — You gain 1 life.\nII — You gain 1 life.\nIII — You gain 1 life.";

/// Puts the saga on P0's battlefield with `lore` lore counters, runs `setup`,
/// then advances to P0's next precombat main so the chapter `lore + 1`
/// triggers and resolves.
fn run_saga(
    name: &str,
    oracle: &str,
    lore: u32,
    setup: impl FnOnce(&mut GameScenario),
) -> (GameRunner, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 10]);
    }
    setup(&mut scenario);
    let saga = scenario
        .add_enchantment_from_oracle(P0, name, "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(oracle)
        .id();
    if lore > 0 {
        scenario.with_counter(saga, CounterType::Lore, lore);
    }
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P0;
        state.phase = Phase::End;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
        // The real game fills this from the card database; the scenario starts
        // empty, and "loses all other creature types" reads it.
        state.all_creature_types = ["Bear", "Borg"].iter().map(|t| t.to_string()).collect();
    }
    advance_to(&mut runner, 3, Phase::PreCombatMain);
    answer_prompts(&mut runner);
    (runner, saga)
}

// ── ja_joga ───────────────────────────────────────────────────────────────

const ESSENCE_BURN: &str = "Essence Burn deals 5 damage to target black or green creature or planeswalker. If that permanent would die this turn, exile it instead.";

/// A black 5/5 dies to the 5 damage and goes to exile, not the graveyard.
#[test]
fn essence_burn_exiles_the_black_creature_it_kills() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let burn = scenario
        .add_spell_to_hand_from_oracle(P0, "Essence Burn", true, ESSENCE_BURN)
        .id();
    let target = scenario
        .add_creature(P1, "Black Brute", 5, 5)
        .with_color(vec![ManaColor::Black])
        .id();
    let mut runner = scenario.build();
    runner.cast(burn).target_object(target).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(zone_of(&runner, target), Zone::Exile);

    // Control: the same 5 damage without the replacement sends it to the graveyard.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Plain Burn",
            true,
            "Plain Burn deals 5 damage to target creature.",
        )
        .id();
    let target = scenario
        .add_creature(P1, "Black Brute", 5, 5)
        .with_color(vec![ManaColor::Black])
        .id();
    let mut control = scenario.build();
    control.cast(bolt).target_object(target).resolve();
    control.advance_until_stack_empty();
    assert_eq!(zone_of(&control, target), Zone::Graveyard);
}

/// A white creature is not a legal target ("black or green").
#[test]
fn essence_burn_cannot_target_a_white_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let burn = scenario
        .add_spell_to_hand_from_oracle(P0, "Essence Burn", true, ESSENCE_BURN)
        .id();
    let white = scenario
        .add_creature(P1, "White Knight", 2, 2)
        .with_color(vec![ManaColor::White])
        .id();
    let mut runner = scenario.build();
    let outcome = runner.cast(burn).target_object(white).try_resolve();
    assert!(outcome.is_err(), "white creature accepted as a target");
    assert_eq!(zone_of(&runner, white), Zone::Battlefield);
}

const KEEN_DUELIST: &str = "At the beginning of your upkeep, you and target opponent each reveal the top card of your library. You each lose life equal to the mana value of the card revealed by the other player. You each put the card you revealed into your hand.";

/// Each player loses life equal to the OTHER player's revealed card, and
/// both cards go to their owners' hands.
fn keen_duelist_upkeep(with_duelist: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario
        .add_creature_to_library_top(P0, "My Ogre", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let theirs = scenario
        .add_creature_to_library_top(P1, "Their Dragon", 5, 5)
        .with_mana_cost(ManaCost::generic(5))
        .id();
    if with_duelist {
        scenario.add_creature_from_oracle(P0, "Keen Duelist", 2, 2, KEEN_DUELIST);
    }
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P1;
        state.phase = Phase::End;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    advance_to(&mut runner, 2, Phase::Upkeep);
    answer_prompts(&mut runner);
    (runner, mine, theirs)
}

#[test]
fn keen_duelist_each_loses_the_other_cards_mana_value() {
    let (runner, mine, theirs) = keen_duelist_upkeep(true);
    assert_eq!(runner.life(P0), 15, "P0 loses the 5 of P1's card");
    assert_eq!(runner.life(P1), 17, "P1 loses the 3 of P0's card");
    assert_eq!(zone_of(&runner, mine), Zone::Hand);
    assert_eq!(zone_of(&runner, theirs), Zone::Hand);
    assert_eq!(runner.state().objects[&theirs].owner, P1);

    let (control, mine, theirs) = keen_duelist_upkeep(false);
    assert_eq!(control.life(P0), 20);
    assert_eq!(control.life(P1), 20);
    assert_eq!(zone_of(&control, mine), Zone::Library);
    assert_eq!(zone_of(&control, theirs), Zone::Library);
}

const BEST_OF_BOTH_WORLDS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI — Assimilate target nonartifact creature an opponent controls. (Gain control of it and put a +1/+1 counter on it. It's a Borg artifact creature and loses all other creature types.)\nII — Artifact creatures you control get +2/+2 until end of turn.\nIII — Exile the Borg assimilated with this Saga, then return it to the battlefield under its owner's control.";

/// Chapter I: P0 takes the opponent's creature, it gets a +1/+1 counter and
/// becomes a Borg artifact creature.
#[test]
fn best_of_both_worlds_chapter_one_assimilates_the_opponents_creature() {
    let mut bear = None;
    let (runner, _) = run_saga("The Best of Both Worlds", BEST_OF_BOTH_WORLDS, 0, |s| {
        bear = Some(
            s.add_creature(P1, "Their Bear", 2, 2)
                .with_subtypes(vec!["Bear"])
                .id(),
        );
    });
    let obj = &runner.state().objects[&bear.unwrap()];
    assert_eq!(obj.controller, P0);
    assert_eq!(obj.counters.get(&CounterType::Plus1Plus1), Some(&1));
    assert!(obj.card_types.core_types.contains(&CoreType::Artifact));
    assert!(obj.card_types.subtypes.iter().any(|s| s == "Borg"));
    assert!(!obj.card_types.subtypes.iter().any(|s| s == "Bear"));

    let mut bear = None;
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |s| {
        bear = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
    });
    assert_eq!(control.state().objects[&bear.unwrap()].controller, P1);
}

const JACES_MACHINATIONS: &str = "Until end of turn, you may activate loyalty abilities of Jace planeswalkers you control on any player's turn any time you could cast an instant.\nEmpower Jace 8. (Put eight loyalty counters on a Jace token you control. If you don't control one, first create a blue Jace planeswalker token with \"[−1]: Surveil 1\" and \"[−3]: Draw a card.\")";

fn jace_tokens(runner: &GameRunner) -> Vec<(ObjectId, Option<u32>)> {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.is_token
                && obj.controller == P0
                && obj.card_types.subtypes.iter().any(|s| s == "Jace")
        })
        .map(|id| (*id, state.objects[id].loyalty))
        .collect()
}

/// The first Empower creates the Jace token with 8 loyalty; the second puts
/// 8 more on the same token instead of creating another.
#[test]
fn jaces_machinations_empower_creates_then_grows_one_jace_token() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "Jace's Machinations", true, JACES_MACHINATIONS)
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Jace's Machinations", true, JACES_MACHINATIONS)
        .id();
    let mut runner = scenario.build();
    assert!(jace_tokens(&runner).is_empty());
    runner.cast(first).resolve();
    runner.advance_until_stack_empty();
    let jaces = jace_tokens(&runner);
    assert_eq!(jaces.len(), 1);
    assert_eq!(jaces[0].1, Some(8));
    runner.cast(second).resolve();
    runner.advance_until_stack_empty();
    let again = jace_tokens(&runner);
    assert_eq!(again.len(), 1, "no second Jace token");
    assert_eq!(again[0].0, jaces[0].0);
    assert_eq!(again[0].1, Some(16));
}

// ── Grupo: "draw a card if it has <keyword>. Otherwise, …" ─────────────────

const MILES_TAILS_PROWER: &str = "Flash\nFlying\nWhenever a Vehicle you control enters, draw a card if it has flying. Otherwise, put a flying counter on it.";

#[test]
fn miles_tails_prower_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Miles \"Tails\" Prower",
            &["Flash", "Flying"],
            &["Creature"],
            &["Fox", "Artificer"],
            MILES_TAILS_PROWER,
        ),
        Vec::<String>::new()
    );
}

/// Casts a Vehicle (an artifact-creature card here, the trigger reads the
/// subtype) with Miles on the battlefield. Returns the runner, the Vehicle and
/// P0's hand size before the cast.
fn miles_vehicle_enters(vehicle_oracle: &str, with_miles: bool) -> (GameRunner, ObjectId, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 5]);
    if with_miles {
        scenario
            .add_creature_from_oracle(P0, "Miles \"Tails\" Prower", 3, 1, MILES_TAILS_PROWER)
            .with_subtypes(vec!["Fox", "Artificer"]);
    }
    let vehicle = scenario
        .add_creature_to_hand_from_oracle(P0, "Test Vehicle", 3, 3, vehicle_oracle)
        .with_subtypes(vec!["Vehicle"])
        .id();
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    runner.cast(vehicle).resolve();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    (runner, vehicle, hand_before)
}

fn has_flying_counter(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .counters
        .iter()
        .any(|(kind, n)| *n > 0 && format!("{kind:?}").to_lowercase().contains("flying"))
}

/// A flying Vehicle: P0 draws (the cast took the Vehicle out of the hand, so
/// the hand is back to its size before the cast) and no counter is placed.
#[test]
fn miles_draws_when_the_vehicle_has_flying() {
    let (runner, vehicle, before) = miles_vehicle_enters("Flying", true);
    assert_eq!(runner.state().players[0].hand.len(), before);
    assert!(!has_flying_counter(&runner, vehicle));
}

/// A Vehicle without flying gets a flying counter instead; P0 draws nothing.
#[test]
fn miles_puts_a_flying_counter_when_the_vehicle_lacks_flying() {
    let (runner, vehicle, before) = miles_vehicle_enters("", true);
    assert_eq!(runner.state().players[0].hand.len(), before - 1);
    assert!(has_flying_counter(&runner, vehicle));

    // Control: without Miles nothing happens to the Vehicle.
    let (control, vehicle, before) = miles_vehicle_enters("", false);
    assert_eq!(control.state().players[0].hand.len(), before - 1);
    assert!(!has_flying_counter(&control, vehicle));
}

// ── Grupo: "discard all cards with that name" (Cabal Therapy, Cabal Therapist) ──

const CABAL_THERAPY: &str = "Choose a nonland card name. Target player reveals their hand and discards all cards with that name.\nFlashback—Sacrifice a creature. (You may cast this card from your graveyard for its flashback cost. Then exile it.)";
const CABAL_THERAPIST: &str = "Menace\nAt the beginning of your first main phase, you may sacrifice a creature. When you do, choose a nonland card name, then target player reveals their hand and discards all cards with that name.";

#[test]
fn cabal_therapy_and_therapist_have_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Cabal Therapy",
            &["Flashback"],
            &["Sorcery"],
            &[],
            CABAL_THERAPY
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps_with_subtypes(
            "Cabal Therapist",
            &["Menace"],
            &["Creature"],
            &["Horror"],
            CABAL_THERAPIST
        ),
        Vec::<String>::new()
    );
}

/// P1's hand: two Ponder, one Opt and a Forest. Casts Cabal Therapy at P1,
/// answers the name prompt with `name`, and returns the answer's result, the
/// runner and the four card ids.
fn cabal_therapy_names(
    name: &str,
) -> (
    Result<(), engine::game::engine::EngineError>,
    GameRunner,
    [ObjectId; 4],
) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let therapy = scenario
        .add_spell_to_hand_from_oracle(P0, "Cabal Therapy", false, CABAL_THERAPY)
        .id();
    let ponder_a = scenario.add_spell_to_hand(P1, "Ponder", false).id();
    let ponder_b = scenario.add_spell_to_hand(P1, "Ponder", false).id();
    let opt = scenario.add_spell_to_hand(P1, "Opt", true).id();
    let forest = scenario.add_land_to_hand(P1, "Forest").id();
    let mut runner = scenario.build();
    // The real game fills the card-name domain, and the faces "nonland" is read
    // from, from the card database.
    crate::support::with_nameable_cards(
        runner.state_mut(),
        &["Ponder", "Opt", "Forest", "Cabal Therapy"],
    );
    runner.cast(therapy).target_player(P1).resolve();
    match &runner.state().waiting_for {
        WaitingFor::NamedChoice { player, .. } => assert_eq!(*player, P0),
        other => panic!("expected the card-name choice, got {other:?}"),
    }
    let answer = runner
        .act(GameAction::ChooseOption {
            choice: name.to_string(),
        })
        .map(|_| ());
    if answer.is_ok() {
        runner.advance_until_stack_empty();
    }
    (answer, runner, [ponder_a, ponder_b, opt, forest])
}

/// Naming Ponder discards both copies and nothing else.
#[test]
fn cabal_therapy_discards_every_card_with_the_chosen_name() {
    let (answer, runner, [ponder_a, ponder_b, opt, forest]) = cabal_therapy_names("Ponder");
    answer.expect("name a nonland card");
    assert_eq!(zone_of(&runner, ponder_a), Zone::Graveyard);
    assert_eq!(zone_of(&runner, ponder_b), Zone::Graveyard);
    assert_eq!(zone_of(&runner, opt), Zone::Hand);
    assert_eq!(zone_of(&runner, forest), Zone::Hand);
}

/// Control: CR 201.4a — a land's name is not a nonland card name, so the prompt
/// refuses it and stays open; the Forest stays in hand and so does every other
/// card.
#[test]
fn cabal_therapy_never_discards_a_land() {
    let (answer, runner, [ponder_a, ponder_b, opt, forest]) = cabal_therapy_names("Forest");
    assert!(answer.is_err(), "a land's name is refused");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::NamedChoice { player, .. } if player == P0
    ));
    for id in [ponder_a, ponder_b, opt, forest] {
        assert_eq!(zone_of(&runner, id), Zone::Hand);
    }
}

// ── Grupo: "an opponent separates those cards into two piles" ──────────────

const JACE_AOT_MINUS_TWO: &str = "[−2]: Reveal the top three cards of your library. An opponent separates those cards into two piles. Put one pile into your hand and the other on the bottom of your library in any order.";

#[test]
fn jace_architect_minus_two_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Jace, Architect of Thought",
            &[],
            &["Planeswalker"],
            &["Jace"],
            JACE_AOT_MINUS_TWO
        ),
        Vec::<String>::new()
    );
}

/// Activates the −2 with five known library cards (top first: L0..L4), P1
/// puts L0 alone in pile A, and P0 takes `side`. Returns the runner and the
/// five ids.
fn jace_minus_two(side: engine::types::game_state::PileSide) -> (GameRunner, Vec<ObjectId>) {
    use engine::types::game_state::CastPaymentMode;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut lib: Vec<ObjectId> = (0..5)
        .rev()
        .map(|i| scenario.add_card_to_library_top(P0, &format!("L{i}")))
        .collect();
    lib.reverse();
    let jace = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Jace, Architect of Thought",
            "Jace",
            4,
            JACE_AOT_MINUS_TWO,
        )
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: jace,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate the -2");
    runner.pass_both_players();
    match &runner.state().waiting_for {
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            assert_eq!(*player, P1, "the opponent separates");
            assert_eq!(eligible.len(), 3);
        }
        other => panic!("expected the pile partition, got {other:?}"),
    }
    runner
        .act(GameAction::SubmitPilePartition {
            pile_a: vec![lib[0]],
        })
        .expect("partition");
    runner
        .act(GameAction::ChoosePile { pile: side })
        .expect("choose a pile");
    runner.advance_until_stack_empty();
    (runner, lib)
}

/// Pile A (L0) goes to the hand; L1 and L2 go to the BOTTOM of the library,
/// under L3 and L4, not to the graveyard.
#[test]
fn jace_architect_minus_two_puts_the_other_pile_on_the_bottom() {
    use engine::types::game_state::PileSide;
    let (runner, lib) = jace_minus_two(PileSide::A);
    let player = &runner.state().players[0];
    assert!(player.hand.contains(&lib[0]));
    let library: Vec<ObjectId> = player.library.iter().copied().collect();
    assert_eq!(library.len(), 4);
    assert_eq!(&library[..2], &[lib[3], lib[4]], "L3, L4 stay on top");
    let bottom: std::collections::HashSet<_> = library[2..].iter().copied().collect();
    assert_eq!(bottom, [lib[1], lib[2]].into_iter().collect());
    assert!(player.graveyard.is_empty());

    // Control: taking pile B puts L1 and L2 in hand and L0 on the bottom.
    let (control, lib) = jace_minus_two(PileSide::B);
    let player = &control.state().players[0];
    assert!(player.hand.contains(&lib[1]) && player.hand.contains(&lib[2]));
    assert_eq!(player.library.iter().last(), Some(&lib[0]));
}

// ── "If that player is you" (The Ghoul, Gunslinger) ───────────────────────

const THE_GHOUL: &str = "First strike\nWhenever The Ghoul or another nontoken Zombie or Mutant you control dies, target player gets two rad counters. If that player is you, create a Treasure token.";

#[test]
fn the_ghoul_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "The Ghoul, Gunslinger",
            &["First strike"],
            &["Creature"],
            &["Zombie", "Mutant", "Rogue"],
            THE_GHOUL
        ),
        Vec::<String>::new()
    );
}

/// A Zombie of P0's dies with The Ghoul out; the trigger targets `who`.
fn ghoul_zombie_dies(who: engine::types::player::PlayerId) -> GameRunner {
    use engine::types::ability::TargetRef;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "The Ghoul, Gunslinger", 2, 3, THE_GHOUL)
        .with_subtypes(vec!["Zombie", "Mutant", "Rogue"]);
    let zombie = scenario
        .add_creature(P0, "My Zombie", 2, 2)
        .with_subtypes(vec!["Zombie"])
        .id();
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    // The cast driver also answers the death trigger's player target.
    runner
        .cast(kill)
        .target_object(zombie)
        .target_player(who)
        .resolve();
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(who)),
                    })
                    .expect("target the player");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    runner
}

fn rad(runner: &GameRunner, idx: usize) -> u32 {
    use engine::types::player::PlayerCounterKind;
    runner.state().players[idx]
        .player_counters
        .get(&PlayerCounterKind::Rad)
        .copied()
        .unwrap_or(0)
}

/// Targeting yourself: two rad counters AND a Treasure.
#[test]
fn the_ghoul_makes_a_treasure_when_you_are_the_target() {
    let runner = ghoul_zombie_dies(P0);
    assert_eq!(rad(&runner, 0), 2);
    assert_eq!(tokens_named(&runner, "Treasure"), 1);
}

/// Control: targeting the opponent gives them the counters and no Treasure.
#[test]
fn the_ghoul_makes_no_treasure_when_the_opponent_is_the_target() {
    let runner = ghoul_zombie_dies(P1);
    assert_eq!(rad(&runner, 1), 2);
    assert_eq!(rad(&runner, 0), 0);
    assert_eq!(tokens_named(&runner, "Treasure"), 0);
}
fn tokens_named(runner: &GameRunner, name: &str) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].is_token && state.objects[id].name.contains(name))
        .count()
}

// ── Static "… as long as <cond>. Otherwise, it can't attack or block." ─────

const BONDS_OF_FAITH: &str = "Enchant creature\nEnchanted creature gets +2/+2 as long as it's a Human. Otherwise, it can't attack or block.";

#[test]
fn bonds_of_faith_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Bonds of Faith",
            &[],
            &["Enchantment"],
            &["Aura"],
            BONDS_OF_FAITH
        ),
        Vec::<String>::new()
    );
}

/// Bonds of Faith on a 2/2 of subtype `subtype`; returns the runner at P0's
/// declare-attackers step and the creature.
fn bonds_on(subtype: &str) -> (GameRunner, ObjectId) {
    use engine::game::effects::attach;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario
        .add_creature(P0, "Enchanted One", 2, 2)
        .with_subtypes(vec![subtype])
        .id();
    let bonds = scenario
        .add_enchantment_from_oracle(P0, "Bonds of Faith", BONDS_OF_FAITH)
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = scenario.build();
    attach::attach_to(runner.state_mut(), bonds, creature);
    for _ in 0..10 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::DeclareAttackers { .. }
        ) {
            break;
        }
        runner.pass_both_players();
    }
    (runner, creature)
}

fn can_attack(runner: &GameRunner, id: ObjectId) -> bool {
    match &runner.state().waiting_for {
        WaitingFor::DeclareAttackers {
            valid_attacker_ids, ..
        } => valid_attacker_ids.contains(&id),
        _ => false,
    }
}

/// A Human gets +2/+2 and attacks normally.
#[test]
fn bonds_of_faith_pumps_a_human() {
    let (runner, human) = bonds_on("Human");
    let obj = &runner.state().objects[&human];
    assert_eq!((obj.power, obj.toughness), (Some(4), Some(4)));
    assert!(can_attack(&runner, human));
}

/// A non-Human gets nothing and can't attack (control: the Human above can).
#[test]
fn bonds_of_faith_locks_down_a_non_human() {
    let (runner, bear) = bonds_on("Bear");
    let obj = &runner.state().objects[&bear];
    assert_eq!((obj.power, obj.toughness), (Some(2), Some(2)));
    assert!(!can_attack(&runner, bear));
}

// ---------------------------------------------------------------------------
// Awaken the Sleeper — "If it's equipped, you may destroy all Equipment
// attached to that creature." (CR 301.5 + CR 608.2c)
// ---------------------------------------------------------------------------

const AWAKEN_THE_SLEEPER: &str = "Gain control of target creature until end of turn. Untap that creature. It gains haste until end of turn. If it's equipped, you may destroy all Equipment attached to that creature.";

#[test]
fn awaken_the_sleeper_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Awaken the Sleeper",
        &[],
        &["Sorcery"],
        &[],
        AWAKEN_THE_SLEEPER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P1's creature, equipped (when `equipped`) by one of P1's Equipment; P1 has
/// another Equipment on a different creature. P0 casts Awaken the Sleeper on
/// the first creature and accepts every "you may".
fn awaken_on(equipped: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::game::effects::attach;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = scenario.add_creature(P1, "Sleeper", 2, 2).id();
    let other = scenario.add_creature(P1, "Bystander", 2, 2).id();
    let gear = scenario
        .add_artifact_from_oracle(P1, "Test Sword", "Equipped creature gets +1/+1.")
        .with_subtypes(vec!["Equipment"])
        .id();
    let other_gear = scenario
        .add_artifact_from_oracle(P1, "Other Sword", "Equipped creature gets +1/+1.")
        .with_subtypes(vec!["Equipment"])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Awaken the Sleeper", false, AWAKEN_THE_SLEEPER)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    if equipped {
        attach::attach_to(runner.state_mut(), gear, target);
    }
    attach::attach_to(runner.state_mut(), other_gear, other);
    runner.state_mut().objects.get_mut(&target).unwrap().tapped = true;
    runner
        .cast(spell)
        .target_object(target)
        .accept_optional()
        .resolve();
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept the \"you may\"");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => {
                eprintln!("awaken: waiting {other:?}");
                break;
            }
        }
    }
    (runner, target, gear, other_gear)
}

/// Equipped: P0 gains control, the creature untaps, and the Equipment on it is
/// destroyed; the Equipment on another creature stays.
#[test]
fn awaken_the_sleeper_destroys_the_equipment_on_an_equipped_target() {
    let (runner, target, gear, other_gear) = awaken_on(true);
    let creature = &runner.state().objects[&target];
    assert_eq!(creature.controller, P0, "P0 gains control");
    assert!(!creature.tapped, "the creature untaps");
    assert_eq!(
        zone_of(&runner, gear),
        Zone::Graveyard,
        "its Equipment is destroyed"
    );
    assert_eq!(
        zone_of(&runner, other_gear),
        Zone::Battlefield,
        "other Equipment stays"
    );
}

/// Control: an unequipped target — nothing is destroyed.
#[test]
fn awaken_the_sleeper_destroys_nothing_on_an_unequipped_target() {
    let (runner, target, gear, other_gear) = awaken_on(false);
    assert_eq!(
        runner.state().objects[&target].controller,
        P0,
        "P0 gains control"
    );
    assert_eq!(
        zone_of(&runner, gear),
        Zone::Battlefield,
        "unattached Equipment stays"
    );
    assert_eq!(
        zone_of(&runner, other_gear),
        Zone::Battlefield,
        "other Equipment stays"
    );
}

// ---------------------------------------------------------------------------
// Merciful Mandate — "Untap all creatures you control. If it's a combat phase,
// you may end the combat phase." (CR 506.1 + CR 724.2)
// ---------------------------------------------------------------------------

const MERCIFUL_MANDATE: &str = "Untap all creatures you control. If it's a combat phase, you may end the combat phase. (Remove all attackers and blockers from combat. Exile all spells and abilities from the stack, including this spell.)";

#[test]
fn merciful_mandate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Merciful Mandate", &[], &["Instant"], &[], MERCIFUL_MANDATE);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// Casts Merciful Mandate in `phase` with a tapped creature of P0's and
/// accepts the "you may". Returns the runner, the creature and the spell.
fn mandate_in(phase: Phase) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(phase);
    let bear = scenario.add_creature(P0, "Tired Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Merciful Mandate", true, MERCIFUL_MANDATE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&bear).unwrap().tapped = true;
    runner.cast(spell).accept_optional().resolve();
    (runner, bear, spell)
}

/// In combat: the creature untaps, the combat phase ends (straight to the
/// postcombat main phase) and the spell is exiled with the stack (CR 724.2b).
#[test]
fn merciful_mandate_ends_the_combat_phase_during_combat() {
    let (runner, bear, spell) = mandate_in(Phase::DeclareAttackers);
    assert!(!runner.state().objects[&bear].tapped, "the creature untaps");
    assert_eq!(runner.state().phase, Phase::PostCombatMain, "combat ended");
    assert_eq!(
        zone_of(&runner, spell),
        Zone::Exile,
        "the Mandate is exiled"
    );
}

/// Control: in a main phase the creature untaps and nothing else happens —
/// the spell goes to the graveyard and the phase does not move.
#[test]
fn merciful_mandate_only_untaps_outside_combat() {
    let (runner, bear, spell) = mandate_in(Phase::PreCombatMain);
    assert!(!runner.state().objects[&bear].tapped, "the creature untaps");
    assert_eq!(
        runner.state().phase,
        Phase::PreCombatMain,
        "phase unchanged"
    );
    assert_eq!(
        zone_of(&runner, spell),
        Zone::Graveyard,
        "the Mandate resolves normally"
    );
}

// ---------------------------------------------------------------------------
// Lethal Throwdown — "As an additional cost to cast this spell, sacrifice a
// creature or sacrifice a modified creature. Destroy target creature or
// planeswalker. If the modified creature was sacrificed, draw a card."
// (CR 700.9 + CR 117.1)
// ---------------------------------------------------------------------------

const LETHAL_THROWDOWN: &str = "As an additional cost to cast this spell, sacrifice a creature or sacrifice a modified creature. (Equipment, Auras you control, and counters are modifications.)\nDestroy target creature or planeswalker. If the modified creature was sacrificed, draw a card.";

#[test]
fn lethal_throwdown_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Lethal Throwdown", &[], &["Instant"], &[], LETHAL_THROWDOWN);
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 sacrifices its only creature (with a +1/+1 counter when `modified`) to
/// destroy P1's creature. Returns the runner, the fodder, the victim and P0's
/// hand size before the cast.
fn throwdown(modified: bool) -> (GameRunner, ObjectId, ObjectId, usize) {
    throwdown_with(modified, false)
}

/// Like [`throwdown`]; with `equipped`, the fodder carries one of P0's
/// Equipment instead of a counter.
fn throwdown_with(modified: bool, equipped: bool) -> (GameRunner, ObjectId, ObjectId, usize) {
    use engine::game::effects::attach;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 5]);
    let fodder = scenario.add_creature(P0, "Fodder", 1, 1).id();
    let victim = scenario.add_creature(P1, "Victim", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Lethal Throwdown", true, LETHAL_THROWDOWN)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let gear = scenario
        .add_artifact_from_oracle(P0, "Test Sword", "Equipped creature gets +1/+1.")
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = scenario.build();
    if equipped {
        attach::attach_to(runner.state_mut(), gear, fodder);
    }
    if modified {
        runner
            .state_mut()
            .objects
            .get_mut(&fodder)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, 1);
    }
    let hand_before = runner.state().players[0].hand.len();
    runner
        .cast(spell)
        .target_object(victim)
        .sacrifice_with(&[fodder])
        .resolve();
    answer_prompts(&mut runner);
    (runner, fodder, victim, hand_before)
}

/// The sacrificed creature had a +1/+1 counter: destroy and draw a card.
#[test]
fn lethal_throwdown_draws_when_the_sacrificed_creature_was_modified() {
    let (runner, fodder, victim, hand_before) = throwdown(true);
    assert_eq!(
        zone_of(&runner, fodder),
        Zone::Graveyard,
        "fodder sacrificed"
    );
    assert_eq!(
        zone_of(&runner, victim),
        Zone::Graveyard,
        "target destroyed"
    );
    // −1 for the spell itself, +1 for the draw.
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand_before,
        "drew a card"
    );
}

/// Control: an unmodified creature was sacrificed — destroy, no draw.
#[test]
fn lethal_throwdown_does_not_draw_for_an_unmodified_creature() {
    let (runner, fodder, victim, hand_before) = throwdown(false);
    assert_eq!(
        zone_of(&runner, fodder),
        Zone::Graveyard,
        "fodder sacrificed"
    );
    assert_eq!(
        zone_of(&runner, victim),
        Zone::Graveyard,
        "target destroyed"
    );
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand_before - 1,
        "no draw"
    );
}

/// The sacrificed creature was modified by its controller's Equipment: draw.
#[test]
fn lethal_throwdown_draws_when_the_sacrificed_creature_was_equipped() {
    let (runner, fodder, victim, hand_before) = throwdown_with(false, true);
    assert_eq!(
        zone_of(&runner, fodder),
        Zone::Graveyard,
        "fodder sacrificed"
    );
    assert_eq!(
        zone_of(&runner, victim),
        Zone::Graveyard,
        "target destroyed"
    );
    assert_eq!(
        runner.state().players[0].hand.len(),
        hand_before,
        "drew a card"
    );
}
