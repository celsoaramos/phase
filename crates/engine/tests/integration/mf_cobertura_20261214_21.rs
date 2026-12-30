//! Cartas da fila de cobertura do motor (rodada das 18h de 14/12/2026).
//!
//! A triagem mediu estas cartas no motor publicado e elas já jogam sem lacuna
//! (correções de rodadas anteriores as cobriram). Aqui ficam os testes que as
//! JOGAM, cada um com o caso de controle.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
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

fn on_battlefield(runner: &GameRunner, player: engine::types::player::PlayerId) -> Vec<ObjectId> {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].controller == player)
        .collect()
}

fn tokens_named(runner: &GameRunner, name: &str) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].is_token && state.objects[id].name.contains(name))
        .count()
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

// ── Sagas ─────────────────────────────────────────────────────────────────

const READ_AHEAD: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\n";
const SAGA_REMINDER: &str =
    "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n";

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
    }
    advance_to(&mut runner, 3, Phase::PreCombatMain);
    answer_prompts(&mut runner);
    (runner, saga)
}

fn saga_gaps(name: &str, read_ahead: bool, oracle: &str) -> Vec<String> {
    let keywords: &[&str] = if read_ahead { &["Read Ahead"] } else { &[] };
    gaps_with_subtypes(name, keywords, &["Enchantment"], &["Saga"], oracle)
}

const ELDER_DRAGON_WAR: &str = "I — This Saga deals 2 damage to each creature and each opponent.\nII — Discard any number of cards, then draw that many cards.\nIII — Create a 4/4 red Dragon creature token with flying.";
const WEATHERSEED_TREATY: &str = "I — Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.\nII — Create a 1/1 green Saproling creature token.\nIII — Domain — Target creature you control gets +X/+X and gains trample until end of turn, where X is the number of basic land types among lands you control.";
const PHASING_OF_ZHALFIR: &str = "I, II — Another target nonland permanent phases out. It can't phase in for as long as you control this Saga.\nIII — Destroy all creatures. For each creature destroyed this way, its controller creates a 2/2 black Phyrexian creature token.";
const BATTLE_FOR_BRETAGARD: &str = "I — Create a 1/1 white Human Warrior creature token.\nII — Create a 1/1 green Elf Warrior creature token.\nIII — Choose any number of artifact tokens and/or creature tokens you control with different names. For each of them, create a token that's a copy of it.";
const BIRTH_OF_THE_IMPERIUM: &str = "I — Create a 2/2 white Astartes Warrior creature token with vigilance for each opponent you have.\nII — Each opponent sacrifices a creature of their choice.\nIII — Draw two cards for each opponent who controls fewer creatures than you.";
const BRAIDS_FRIGHTFUL_RETURN: &str = "I — You may sacrifice a creature. If you do, each opponent discards a card.\nII — Return target creature card from your graveyard to your hand.\nIII — Target opponent may sacrifice a nonland, nontoken permanent of their choice. If they don't, they lose 2 life and you draw a card.";
const LOVE_SONG: &str = "I — You and target opponent each draw two cards.\nII — Create a 1/1 white Bird creature token with flying.\nIII — Put a +1/+1 counter on each of up to two target creatures.";
const FOUNDING_THE_THIRD_PATH: &str = "I — You may cast an instant or sorcery spell with mana value 1 or 2 from your hand without paying its mana cost.\nII — Target player mills four cards.\nIII — Exile target instant or sorcery card from your graveyard. Copy it. You may cast the copy.";
const TRIAL_OF_A_TIME_LORD: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI, II, III — Exile target nontoken creature an opponent controls until this Saga leaves the battlefield.\nIV — Starting with you, each player votes for innocent or guilty. If guilty gets more votes, the owner of each card exiled with this Saga puts that card on the bottom of their library.";
const WAR_IN_HEAVEN: &str = "I — You draw three cards and you lose 3 life.\nII — Mill three cards.\nIII — Choose up to three target creature cards with total mana value 8 or less in your graveyard. Return each of them to the battlefield with a necrodermis counter on it. They're artifacts in addition to their other types.";
const WORLD_SPELL: &str = "I, II — Look at the top seven cards of your library. You may reveal a non-Saga permanent card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.\nIII — Put up to two non-Saga permanent cards from your hand onto the battlefield.";
const YOTIA_DECLARES_WAR: &str = "I — Create a 0/2 colorless Thopter artifact creature token with flying named Ornithopter.\nII — Tap any number of untapped artifacts you control. When you do, this Saga deals that much damage to target creature or planeswalker.\nIII — Up to one target artifact you control becomes an artifact creature with base power and toughness 4/4 until end of turn.";

fn read_ahead(body: &str) -> String {
    format!("{READ_AHEAD}{body}")
}

fn plain_saga(body: &str) -> String {
    format!("{SAGA_REMINDER}{body}")
}

#[test]
fn ja_joga_sagas_have_no_coverage_gaps() {
    for (name, read, oracle) in [
        ("The Elder Dragon War", true, read_ahead(ELDER_DRAGON_WAR)),
        (
            "The Weatherseed Treaty",
            true,
            read_ahead(WEATHERSEED_TREATY),
        ),
        (
            "The Phasing of Zhalfir",
            true,
            read_ahead(PHASING_OF_ZHALFIR),
        ),
        (
            "Battle for Bretagard",
            false,
            plain_saga(BATTLE_FOR_BRETAGARD),
        ),
        (
            "Birth of the Imperium",
            false,
            plain_saga(BIRTH_OF_THE_IMPERIUM),
        ),
        (
            "Braids's Frightful Return",
            true,
            read_ahead(BRAIDS_FRIGHTFUL_RETURN),
        ),
        ("Love Song of Night and Day", true, read_ahead(LOVE_SONG)),
        (
            "Founding the Third Path",
            true,
            read_ahead(FOUNDING_THE_THIRD_PATH),
        ),
        ("The War in Heaven", false, plain_saga(WAR_IN_HEAVEN)),
        ("The World Spell", true, read_ahead(WORLD_SPELL)),
        ("Yotia Declares War", true, read_ahead(YOTIA_DECLARES_WAR)),
    ] {
        assert_eq!(
            saga_gaps(name, read, &oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

/// Chapter I: 2 damage to each creature and to each opponent, not to P0.
#[test]
fn elder_dragon_war_chapter_one_hits_each_creature_and_opponent() {
    let mut bear = None;
    let mut big = None;
    let (runner, _) = run_saga(
        "The Elder Dragon War",
        &read_ahead(ELDER_DRAGON_WAR),
        0,
        |s| {
            bear = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
            big = Some(s.add_creature(P0, "My Big", 3, 3).id());
        },
    );
    assert_eq!(runner.life(P1), 18);
    assert_eq!(runner.life(P0), 20, "P0 is not an opponent");
    assert_eq!(zone_of(&runner, bear.unwrap()), Zone::Graveyard);
    assert_eq!(zone_of(&runner, big.unwrap()), Zone::Battlefield);
    // Control: a neutral saga leaves the Bear alive and P1 at 20.
    let mut bear = None;
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |s| {
        bear = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
    });
    assert_eq!(control.life(P1), 20);
    assert_eq!(zone_of(&control, bear.unwrap()), Zone::Battlefield);
}

/// Chapter II (one lore counter already): a 1/1 Saproling.
#[test]
fn weatherseed_treaty_chapter_two_makes_a_saproling() {
    let (runner, _) = run_saga(
        "The Weatherseed Treaty",
        &read_ahead(WEATHERSEED_TREATY),
        1,
        |_| {},
    );
    assert_eq!(tokens_named(&runner, "Saproling"), 1);
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 1, |_| {});
    assert_eq!(tokens_named(&control, "Saproling"), 0);
}

/// Chapter I: the opponent's creature phases out; the land does not.
#[test]
fn phasing_of_zhalfir_chapter_one_phases_out_a_nonland_permanent() {
    use engine::game::game_object::PhaseStatus;
    let mut bear = None;
    let (runner, _) = run_saga(
        "The Phasing of Zhalfir",
        &read_ahead(PHASING_OF_ZHALFIR),
        0,
        |s| {
            bear = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
        },
    );
    assert!(matches!(
        runner.state().objects[&bear.unwrap()].phase_status,
        PhaseStatus::PhasedOut { .. }
    ));
    let mut bear = None;
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |s| {
        bear = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
    });
    assert!(matches!(
        control.state().objects[&bear.unwrap()].phase_status,
        PhaseStatus::PhasedIn
    ));
}

#[test]
fn battle_for_bretagard_chapter_one_makes_a_human_warrior() {
    let (runner, _) = run_saga(
        "Battle for Bretagard",
        &plain_saga(BATTLE_FOR_BRETAGARD),
        0,
        |_| {},
    );
    assert_eq!(tokens_named(&runner, "Human Warrior"), 1);
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |_| {});
    assert_eq!(tokens_named(&control, "Human Warrior"), 0);
}

/// Chapter I: one Astartes per opponent (one opponent here).
#[test]
fn birth_of_the_imperium_chapter_one_makes_one_astartes_per_opponent() {
    let (runner, _) = run_saga(
        "Birth of the Imperium",
        &plain_saga(BIRTH_OF_THE_IMPERIUM),
        0,
        |_| {},
    );
    assert_eq!(tokens_named(&runner, "Astartes"), 1);
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |_| {});
    assert_eq!(tokens_named(&control, "Astartes"), 0);
}

/// Chapter II: the creature card comes back to hand; the land card stays.
#[test]
fn braids_frightful_return_chapter_two_returns_a_creature_card() {
    let mut dead = None;
    let mut land = None;
    let (runner, _) = run_saga(
        "Braids's Frightful Return",
        &read_ahead(BRAIDS_FRIGHTFUL_RETURN),
        1,
        |s| {
            dead = Some(s.add_creature_to_graveyard(P0, "Dead Bear", 2, 2).id());
            land = Some(s.add_land_to_graveyard(P0, "Dead Land").id());
        },
    );
    assert_eq!(zone_of(&runner, dead.unwrap()), Zone::Hand);
    assert_eq!(zone_of(&runner, land.unwrap()), Zone::Graveyard);
}

/// Chapter I: P0 and the opponent each draw two more than a neutral saga.
#[test]
fn love_song_chapter_one_draws_two_for_each_player() {
    let (runner, _) = run_saga(
        "Love Song of Night and Day",
        &read_ahead(LOVE_SONG),
        0,
        |_| {},
    );
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |_| {});
    for player in [P0, P1] {
        let i = player.0 as usize;
        assert_eq!(
            control.state().players[i].library.len() - runner.state().players[i].library.len(),
            2
        );
    }
}

/// Chapter II: four cards go from a library to a graveyard.
#[test]
fn founding_the_third_path_chapter_two_mills_four() {
    let graveyards =
        |r: &GameRunner| -> usize { r.state().players.iter().map(|p| p.graveyard.len()).sum() };
    let (runner, _) = run_saga(
        "Founding the Third Path",
        &read_ahead(FOUNDING_THE_THIRD_PATH),
        1,
        |_| {},
    );
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 1, |_| {});
    assert_eq!(graveyards(&runner) - graveyards(&control), 4);
}

/// Chapter I: the opponent's nontoken creature is exiled; P0's stays. (On
/// v0.145 the chapter IV vote keeps a `Swallow:Condition_If` gap; chapter I
/// plays.)
#[test]
fn trial_of_a_time_lord_chapter_one_exiles_an_opposing_creature() {
    let mut theirs = None;
    let mut mine = None;
    let (runner, _) = run_saga("Trial of a Time Lord", TRIAL_OF_A_TIME_LORD, 0, |s| {
        theirs = Some(s.add_creature(P1, "Their Bear", 2, 2).id());
        mine = Some(s.add_creature(P0, "My Bear", 2, 2).id());
    });
    assert_eq!(zone_of(&runner, theirs.unwrap()), Zone::Exile);
    assert_eq!(zone_of(&runner, mine.unwrap()), Zone::Battlefield);
}

/// Chapter I: three cards and 3 life.
#[test]
fn war_in_heaven_chapter_one_draws_three_and_loses_three() {
    let (runner, _) = run_saga("The War in Heaven", &plain_saga(WAR_IN_HEAVEN), 0, |_| {});
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |_| {});
    assert_eq!(
        control.state().players[0].library.len() - runner.state().players[0].library.len(),
        3
    );
    assert_eq!(runner.life(P0), 17);
    assert_eq!(control.life(P0), 21);
}

/// Chapter III: up to two permanent cards from hand go onto the battlefield;
/// the third one and the instant stay in hand.
#[test]
fn world_spell_chapter_three_puts_permanents_from_hand_onto_the_battlefield() {
    let mut bears = Vec::new();
    let mut shock = None;
    let (runner, _) = run_saga("The World Spell", &read_ahead(WORLD_SPELL), 2, |s| {
        for name in ["Hand Bear A", "Hand Bear B", "Hand Bear C"] {
            bears.push(s.add_creature_to_hand(P0, name, 2, 2).id());
        }
        shock = Some(s.add_spell_to_hand(P0, "Hand Shock", true).id());
    });
    let entered = bears
        .iter()
        .filter(|id| zone_of(&runner, **id) == Zone::Battlefield)
        .count();
    assert_eq!(entered, 2, "at most two");
    assert_eq!(zone_of(&runner, shock.unwrap()), Zone::Hand);
}

/// Chapter I: a 0/2 flying artifact Thopter named Ornithopter.
#[test]
fn yotia_declares_war_chapter_one_makes_an_ornithopter() {
    use engine::types::keywords::Keyword;
    let (runner, _) = run_saga(
        "Yotia Declares War",
        &read_ahead(YOTIA_DECLARES_WAR),
        0,
        |_| {},
    );
    let state = runner.state();
    let thopter = state
        .battlefield
        .iter()
        .find(|id| state.objects[id].is_token && state.objects[id].name == "Ornithopter")
        .expect("Ornithopter token");
    let obj = &state.objects[thopter];
    assert_eq!((obj.power, obj.toughness), (Some(0), Some(2)));
    assert!(obj.has_keyword(&Keyword::Flying));
    let (control, _) = run_saga("Neutral", NEUTRAL_SAGA, 0, |_| {});
    assert_eq!(tokens_named(&control, "Ornithopter"), 0);
}

// ── Criaturas, mágicas e auras ────────────────────────────────────────────

fn resolve_all(runner: &mut GameRunner) {
    for _ in 0..8 {
        answer_prompts(runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
}

const EDGAR: &str = "Once during each of your turns, you may cast an artifact spell from your graveyard. If you cast a spell this way, that artifact enters tapped.\nTools — Whenever Edgar attacks, it gets +X/+0 until end of turn, where X is the greatest mana value among artifacts you control.";

/// Edgar attacks next to artifacts with mana values 1 and 3: +3/+0.
fn edgar_power_on_attack(with_artifacts: bool) -> Option<i32> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let edgar = scenario
        .add_creature_from_oracle(P0, "Edgar, Master Machinist", 2, 4, EDGAR)
        .id();
    if with_artifacts {
        scenario
            .add_artifact_from_oracle(P0, "Three Drop", "")
            .with_mana_cost(engine::types::mana::ManaCost::generic(3));
        scenario
            .add_artifact_from_oracle(P0, "One Drop", "")
            .with_mana_cost(engine::types::mana::ManaCost::generic(1));
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(edgar, AttackTarget::Player(P1))])
        .expect("attack");
    resolve_all(&mut runner);
    runner.state().objects[&edgar].power
}

#[test]
fn edgar_gets_the_greatest_artifact_mana_value_when_attacking() {
    assert_eq!(
        gaps_with_subtypes(
            "Edgar, Master Machinist",
            &[],
            &["Creature"],
            &["Human", "Artificer", "Noble"],
            EDGAR
        ),
        Vec::<String>::new()
    );
    assert_eq!(edgar_power_on_attack(true), Some(5));
    // Control: no artifacts, X = 0.
    assert_eq!(edgar_power_on_attack(false), Some(2));
}

const FBLTHP: &str = "When one or more of your opponents are dealt combat damage during your turn, draw two cards. If your library has no cards in it, you win the game. Fblthp's owner shuffles him into their library. (If you draw from an empty library this way, you still win the game.)";

/// Fblthp attacks; with `blocked`, a 0/4 blocks it. Returns how many cards P0
/// drew and where Fblthp ends up.
fn fblthp_draws(blocked: bool) -> (usize, Zone) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 10]);
    let fblthp = scenario
        .add_creature_from_oracle(P0, "Fblthp, Impossibly Lost", 1, 1, FBLTHP)
        .id();
    let wall = scenario.add_creature(P1, "Their Wall", 0, 4).id();
    let mut runner = scenario.build();
    let before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(fblthp, AttackTarget::Player(P1))])
        .expect("attack");
    runner.pass_both_players();
    let blocks: Vec<(ObjectId, ObjectId)> = if blocked {
        vec![(wall, fblthp)]
    } else {
        vec![]
    };
    runner.declare_blockers(&blocks).expect("blocks");
    runner.combat_damage();
    resolve_all(&mut runner);
    (
        runner.state().players[0].hand.len() - before,
        zone_of(&runner, fblthp),
    )
}

#[test]
fn fblthp_draws_two_when_an_opponent_takes_combat_damage() {
    assert_eq!(
        gaps_with_subtypes(
            "Fblthp, Impossibly Lost",
            &[],
            &["Creature"],
            &["Homunculus"],
            FBLTHP
        ),
        Vec::<String>::new()
    );
    // Two cards, then Fblthp shuffles himself into the library.
    assert_eq!(fblthp_draws(false), (2, Zone::Library));
    // Control: blocked, no combat damage to the opponent.
    assert_eq!(fblthp_draws(true), (0, Zone::Battlefield));
}

const VISLOR_TURLOUGH: &str = "Deal with the Black Guardian — When Vislor Turlough enters, you may have an opponent gain control of it. If you do, it's goaded for as long as they control it.\nAt the beginning of your end step, draw a card, then you lose life equal to the number of cards in your hand.";

/// P0 with `hand` cards in hand reaches its end step with Vislor in play.
fn vislor_life_after_end_step(hand: usize) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 4]);
    for i in 0..hand {
        scenario.add_card_to_hand(P0, &format!("Card {i}"));
    }
    scenario.add_creature_from_oracle(P0, "Vislor Turlough", 2, 5, VISLOR_TURLOUGH);
    let mut runner = scenario.build();
    runner.advance_to_end_step();
    resolve_all(&mut runner);
    runner.life(P0)
}

#[test]
fn vislor_turlough_draws_then_loses_life_for_each_card_in_hand() {
    assert_eq!(
        gaps_with_subtypes(
            "Vislor Turlough",
            &[],
            &["Creature"],
            &["Rogue"],
            VISLOR_TURLOUGH
        ),
        Vec::<String>::new()
    );
    // Empty hand: draws one, loses 1.
    assert_eq!(vislor_life_after_end_step(0), 19);
    // Control: two cards already in hand, three after the draw.
    assert_eq!(vislor_life_after_end_step(2), 17);
}

const GRENZO: &str = "Grenzo enters with X +1/+1 counters on it.\n{2}: Put the bottom card of your library into your graveyard. If it's a creature card with power less than or equal to Grenzo's power, put it onto the battlefield.";

/// Grenzo (2/2) activates with a creature of `power` at the bottom of the
/// library. Returns where that creature ends up.
fn grenzo_bottom_card(power: i32) -> Zone {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Library Card"; 3]);
    let grenzo = scenario
        .add_creature_from_oracle(P0, "Grenzo, Dungeon Warden", 2, 2, GRENZO)
        .id();
    let bottom = scenario
        .add_creature_to_graveyard(P0, "Bottom Creature", power, 2)
        .id();
    scenario.with_mana_pool(
        P0,
        vec![
            engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ),
            engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ),
        ],
    );
    let mut runner = scenario.build();
    engine::game::zones::move_to_library_position(
        runner.state_mut(),
        bottom,
        false,
        &mut Vec::new(),
    );
    runner.activate(grenzo, 0).resolve();
    resolve_all(&mut runner);
    zone_of(&runner, bottom)
}

#[test]
fn grenzo_puts_a_small_enough_creature_onto_the_battlefield() {
    assert_eq!(
        gaps_with_subtypes(
            "Grenzo, Dungeon Warden",
            &[],
            &["Creature"],
            &["Goblin", "Rogue"],
            GRENZO
        ),
        Vec::<String>::new()
    );
    assert_eq!(grenzo_bottom_card(2), Zone::Battlefield);
    // Control: power 5 is bigger than Grenzo's 2, it stays in the graveyard.
    assert_eq!(grenzo_bottom_card(5), Zone::Graveyard);
}

const GIFT_OF_PERFECTION: &str = "Each opponent reveals cards from the top of their library until they reveal a creature card. Assimilate one of the creature cards revealed this way. Then each opponent puts the other cards they revealed this way on the bottom of their library in a random order. (To assimilate a card, put it onto the battlefield under your control with a +1/+1 counter. It's a Borg artifact creature and loses all other creature types.)";

#[test]
fn gift_of_perfection_assimilates_the_first_creature_card() {
    assert_eq!(
        gaps_with_subtypes(
            "Gift of Perfection",
            &[],
            &["Sorcery"],
            &[],
            GIFT_OF_PERFECTION
        ),
        Vec::<String>::new()
    );
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P1, &["Library Card"; 3]);
    let creature = scenario
        .add_creature_to_graveyard(P1, "Their Creature", 3, 3)
        .id();
    let land = scenario.add_land_to_graveyard(P1, "Their Land").id();
    let gift = scenario
        .add_spell_to_hand_from_oracle(P0, "Gift of Perfection", false, GIFT_OF_PERFECTION)
        .id();
    let mut runner = scenario.build();
    // Library top: land, creature, then the rest.
    engine::game::zones::move_to_library_position(
        runner.state_mut(),
        creature,
        true,
        &mut Vec::new(),
    );
    engine::game::zones::move_to_library_position(runner.state_mut(), land, true, &mut Vec::new());
    runner.cast(gift).resolve();
    resolve_all(&mut runner);
    let state = runner.state();
    let obj = &state.objects[&creature];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert_eq!(obj.controller, P0, "assimilated under P0's control");
    assert_eq!(obj.counters.get(&CounterType::Plus1Plus1).copied(), Some(1));
    // Control: the land revealed first goes to the bottom, not the battlefield.
    assert_eq!(state.objects[&land].zone, Zone::Library);
    assert_eq!(state.players[1].library.back().copied(), Some(land));
    assert!(on_battlefield(&runner, P0).contains(&creature));
}

const REVERENT_SILENCE: &str = "If you control a Forest, rather than pay this spell's mana cost, you may have each other player gain 6 life.\nDestroy all enchantments.";
const INVIGORATE: &str = "If you control a Forest, rather than pay this spell's mana cost, you may have an opponent gain 3 life.\nTarget creature gets +4/+4 until end of turn.";

/// Casts Reverent Silence ({3}{G}, no mana floating) paying the alternative
/// cost when offered. Returns (offered, P1 life, the enchantment's zone).
fn reverent_silence(with_forest: bool) -> (bool, i32, Zone) {
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if with_forest {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let ench = scenario
        .add_enchantment_from_oracle(P1, "Their Enchantment", "")
        .id();
    let mut builder =
        scenario.add_spell_to_hand_from_oracle(P0, "Reverent Silence", false, REVERENT_SILENCE);
    builder.with_mana_cost(ManaCost::Cost {
        generic: 3,
        shards: vec![ManaCostShard::Green],
    });
    let spell = builder.id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    let mut offered = false;
    if runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
    {
        for _ in 0..16 {
            match runner.state().waiting_for.clone() {
                WaitingFor::OptionalCostChoice { .. } => {
                    offered = true;
                    runner
                        .act(GameAction::DecideOptionalCost { index: 0 })
                        .expect("pay the alternative cost");
                }
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    runner.act(GameAction::PassPriority).expect("pass");
                }
                _ => break,
            }
        }
    }
    (offered, runner.life(P1), zone_of(&runner, ench))
}

/// The alternative cost "have each other player gain 6 life" gives the
/// opponent the 6 life (on v0.126 it was accepted and nobody gained life).
#[test]
fn reverent_silence_alternative_cost_gives_each_other_player_six_life() {
    assert_eq!(
        gaps_with_subtypes("Reverent Silence", &[], &["Sorcery"], &[], REVERENT_SILENCE),
        Vec::<String>::new()
    );
    assert_eq!(reverent_silence(true), (true, 26, Zone::Graveyard));
    // Control: no Forest, no alternative cost and no mana — nothing happens.
    assert_eq!(reverent_silence(false), (false, 20, Zone::Battlefield));
    // Invigorate's chosen-opponent cost stays supported next to it.
    assert_eq!(
        gaps_with_subtypes("Invigorate", &[], &["Instant"], &[], INVIGORATE),
        Vec::<String>::new()
    );
}

const CUSTODY_BATTLE: &str = "Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, target opponent gains control of this creature unless you sacrifice a land.\"";

/// Custody Battle on P0's creature; P0 controls `lands` lands and answers the
/// "unless you sacrifice a land" with `pay`. Through P0's next upkeep; returns
/// (creature's controller, P0's lands left).
fn custody_battle(lands: usize, pay: bool) -> (engine::types::player::PlayerId, usize) {
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 6]);
    }
    let host = scenario.add_creature(P0, "My Creature", 2, 2).id();
    for _ in 0..lands {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    let aura = scenario
        .add_spell_to_hand(P0, "Custody Battle", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], CUSTODY_BATTLE)
        .id();
    let mut runner = scenario.build();
    runner.cast(aura).free_cast().target_object(host).resolve();
    let turn = runner.state().turn_number;
    advance_to(&mut runner, turn + 2, Phase::Upkeep);
    for _ in 0..8 {
        if matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { .. }) {
            runner
                .act(GameAction::PayUnlessCost { pay })
                .expect("answer the unless cost");
            continue;
        }
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            runner.resolve_top();
        } else {
            answer_prompts(&mut runner);
        }
    }
    let state = runner.state();
    let lands_left = state
        .battlefield
        .iter()
        .filter(|id| {
            state.objects[id].controller == P0 && state.objects[id].name.contains("Mountain")
        })
        .count();
    (state.objects[&host].controller, lands_left)
}

#[test]
fn custody_battle_gives_the_creature_away_unless_a_land_is_sacrificed() {
    assert_eq!(
        gaps_with_subtypes(
            "Custody Battle",
            &[],
            &["Enchantment"],
            &["Aura"],
            CUSTODY_BATTLE.trim_start_matches("Enchant creature\n")
        ),
        Vec::<String>::new()
    );
    // No land to sacrifice: the opponent gains control.
    assert_eq!(custody_battle(0, true).0, P1);
    // Control: with a land, P0 sacrifices it and keeps the creature.
    assert_eq!(custody_battle(1, true), (P0, 0));
    // Declining keeps the land and hands the creature over.
    assert_eq!(custody_battle(1, false), (P1, 1));
}

// ── "Until end of combat, you don't lose this mana as steps end" ──────────

const AVATAR_ROKU: &str = "Whenever a player attacks, add six {R}. Until end of combat, you don't lose this mana as steps end.\n{R}{R}{R}: Target creature gets +3/+0 until end of turn.";
const FIRE_LORD_OZAI: &str = "Whenever Fire Lord Ozai attacks, you may sacrifice another creature. If you do, add an amount of {R} equal to the sacrificed creature's power. Until end of combat, you don't lose this mana as steps end.\n{6}: Exile the top card of each opponent's library. Until end of turn, you may play one of those cards without paying its mana cost.";

/// Answers prompts, accepting optional effects ("you may sacrifice").
fn answer_accepting(runner: &mut GameRunner) {
    for _ in 0..16 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass priority");
            continue;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains("accept: true"))
            .cloned()
            .or_else(|| {
                actions
                    .iter()
                    .filter_map(|a| match a {
                        GameAction::SelectCards { cards } => Some((cards.len(), a.clone())),
                        _ => None,
                    })
                    .max_by_key(|(len, _)| *len)
                    .map(|(_, a)| a)
            })
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer the prompt");
    }
}

/// P0 attacks with `attacker_oracle` on its attacker (or a vanilla attacker
/// next to Roku). Returns P0's pool size after the trigger, in the declare
/// blockers step, and after combat.
fn combat_mana(
    name: &str,
    oracle: &str,
    source_attacks: bool,
    fodder_power: Option<i32>,
) -> (usize, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let source = scenario
        .add_creature_from_oracle(P0, name, 3, 3, oracle)
        .id();
    let attacker = if source_attacks {
        source
    } else {
        scenario.add_creature(P0, "My Attacker", 2, 2).id()
    };
    if let Some(power) = fodder_power {
        scenario.add_creature(P0, "Fodder", power, 1);
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attack");
    answer_accepting(&mut runner);
    let pool = |r: &GameRunner| r.state().players[0].mana_pool.total();
    let after_trigger = pool(&runner);
    // The opponent has no creatures: passing moves straight into the declare
    // blockers step with priority.
    runner.pass_both_players();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        runner.declare_blockers(&[]).expect("no blocks");
    }
    assert_eq!(runner.state().phase, Phase::DeclareBlockers);
    let in_blockers = pool(&runner);
    for _ in 0..8 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        runner.pass_both_players();
    }
    (after_trigger, in_blockers, pool(&runner))
}

#[test]
fn until_end_of_combat_mana_rider_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Avatar Roku, Firebender",
            &[],
            &["Creature"],
            &["Human", "Avatar"],
            AVATAR_ROKU
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps_with_subtypes(
            "Fire Lord Ozai",
            &[],
            &["Creature"],
            &["Human", "Noble"],
            FIRE_LORD_OZAI
        ),
        Vec::<String>::new()
    );
}

/// CR 106.4: Roku's six {R} survive the step change inside combat and drain
/// when combat ends.
#[test]
fn avatar_roku_mana_lasts_until_end_of_combat() {
    assert_eq!(
        combat_mana("Avatar Roku, Firebender", AVATAR_ROKU, false, None),
        (6, 6, 0)
    );
    // Control: without the rider the mana empties at the end of the step.
    let plain = "Whenever a player attacks, add six {R}.";
    let (after, in_blockers, _) = combat_mana("Plain Roku", plain, false, None);
    assert_eq!((after, in_blockers), (6, 0));
}

/// Ozai sacrifices a 4-power creature: four {R} that last through combat.
#[test]
fn fire_lord_ozai_mana_lasts_until_end_of_combat() {
    assert_eq!(
        combat_mana("Fire Lord Ozai", FIRE_LORD_OZAI, true, Some(4)),
        (4, 4, 0)
    );
    // Control: nothing to sacrifice, no mana.
    assert_eq!(
        combat_mana("Fire Lord Ozai", FIRE_LORD_OZAI, true, None),
        (0, 0, 0)
    );
}

// ── Cartas bloqueadas nesta rodada ────────────────────────────────────────

/// "Whenever equipped creature becomes blocked, it deals N damage …" names the
/// blocked attacker as the damage source (`DamageSource::BlockedAttacker`,
/// CR 509.3c); the card now parses without gaps and is played in
/// `mf_cobertura_20261220_mec8`.
#[test]
fn blocked_attacker_damage_cards_parse_without_gaps() {
    const HELM: &str = "Equipped creature gets +1/+1.\nWhenever equipped creature becomes blocked, it deals 1 damage to defending player.";
    assert_eq!(
        gaps_with_subtypes("Tormentor's Helm", &[], &["Artifact"], &["Equipment"], HELM),
        Vec::<String>::new()
    );
}

// ── Ride Down e Nicanzil ──────────────────────────────────────────────────

const RIDE_DOWN: &str = "Destroy target blocking creature. Creatures that were blocked by that creature this combat gain trample until end of turn.";

/// P0 attacks with two 4/4s; P1 blocks each with a 2/2. Ride Down destroys the
/// blocker of the first. Returns (first tramples, second tramples, P1 life).
fn ride_down() -> (bool, bool, i32) {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let a = scenario.add_creature(P0, "Attacker A", 4, 4).id();
    let b = scenario.add_creature(P0, "Attacker B", 4, 4).id();
    let block_a = scenario.add_creature(P1, "Blocker A", 2, 2).id();
    let block_b = scenario.add_creature(P1, "Blocker B", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Ride Down", true, RIDE_DOWN)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(a, AttackTarget::Player(P1)), (b, AttackTarget::Player(P1))])
        .expect("attack");
    runner.pass_both_players();
    runner
        .declare_blockers(&[(block_a, a), (block_b, b)])
        .expect("blocks");
    runner
        .cast(spell)
        .free_cast()
        .target_object(block_a)
        .resolve();
    assert_eq!(zone_of(&runner, block_a), Zone::Graveyard);
    let tramples = |r: &GameRunner, id| r.state().objects[&id].has_keyword(&Keyword::Trample);
    let result = (tramples(&runner, a), tramples(&runner, b));
    runner.combat_damage();
    resolve_all(&mut runner);
    (result.0, result.1, runner.life(P1))
}

#[test]
fn ride_down_gives_trample_only_to_the_creatures_it_had_blocked() {
    assert_eq!(
        gaps_with_subtypes("Ride Down", &[], &["Instant"], &[], RIDE_DOWN),
        Vec::<String>::new()
    );
    // CR 702.19e: the attacker whose blocker was removed tramples over for 4;
    // control: the other attacker, still blocked by its own blocker, does not.
    assert_eq!(ride_down(), (true, false, 16));
}

const NICANZIL: &str = "Whenever a creature you control explores a land card, you may put a land card from your hand onto the battlefield tapped.\nWhenever a creature you control explores a nonland card, put a +1/+1 counter on Nicanzil.";

/// Casts an explorer with a nonland (or land) card on top. Returns Nicanzil's
/// +1/+1 counters.
fn nicanzil_counters(land_on_top: bool) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nicanzil = scenario
        .add_creature_from_oracle(P0, "Nicanzil, Current Conductor", 2, 3, NICANZIL)
        .id();
    let explorer = scenario
        .add_creature_to_hand_from_oracle(
            P0,
            "Explorer",
            1,
            1,
            "When this creature enters, it explores.",
        )
        .id();
    if land_on_top {
        scenario.add_land_to_library_top(P0, "Top Forest");
    } else {
        scenario.add_card_to_library_top(P0, "Nonland Spell");
    }
    let mut runner = scenario.build();
    runner.cast(explorer).accept_optional().resolve();
    answer_accepting(&mut runner);
    runner.state().objects[&nicanzil]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn nicanzil_grows_when_a_creature_explores_a_nonland_card() {
    assert_eq!(
        gaps_with_subtypes(
            "Nicanzil, Current Conductor",
            &[],
            &["Creature"],
            &["Merfolk", "Scout"],
            NICANZIL
        ),
        Vec::<String>::new()
    );
    assert_eq!(nicanzil_counters(false), 1);
    // Control: a land card explored gives no counter.
    assert_eq!(nicanzil_counters(true), 0);
}

// ── "When you lose control of the creature, tap it" ───────────────────────

const RAY_OF_COMMAND: &str = "Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn. When you lose control of the creature, tap it.";
const MAGUS_OF_THE_UNSEEN: &str = "{1}{U}, {T}: Untap target artifact an opponent controls and gain control of it until end of turn. It gains haste until end of turn. When you lose control of the artifact, tap it.";

/// Passes until "until end of turn" ends in turn `turn`'s cleanup step and the
/// lose-control trigger (if any) has resolved, or the next turn begins.
fn advance_to_cleanup_trigger(runner: &mut GameRunner, turn: u32) {
    for _ in 0..40 {
        let state = runner.state();
        if state.turn_number > turn {
            break;
        }
        if state.phase == Phase::Cleanup && !state.stack.is_empty() {
            resolve_all(runner);
            break;
        }
        if matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            runner.pass_both_players();
        } else {
            answer_prompts(runner);
        }
    }
}

/// P0 casts `oracle` on P1's tapped creature, then the turn ends. Returns
/// (controller during P0's turn, controller afterwards, tapped afterwards).
fn ray_of_command(
    oracle: &str,
) -> (
    engine::types::player::PlayerId,
    engine::types::player::PlayerId,
    bool,
) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 4]);
    }
    let theirs = scenario.add_creature(P1, "Their Creature", 3, 3).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Ray of Command", true, oracle)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&theirs).unwrap().tapped = true;
    runner
        .cast(spell)
        .free_cast()
        .target_object(theirs)
        .resolve();
    resolve_all(&mut runner);
    let during = runner.state().objects[&theirs].controller;
    assert!(
        !runner.state().objects[&theirs].tapped,
        "untapped by the spell"
    );
    let turn = runner.state().turn_number;
    // Control returns as P0's turn ends (cleanup); look before P1's untap step.
    advance_to_cleanup_trigger(&mut runner, turn);
    let obj = &runner.state().objects[&theirs];
    (during, obj.controller, obj.tapped)
}

#[test]
fn ray_of_command_taps_the_creature_when_control_returns() {
    assert_eq!(
        gaps_with_subtypes("Ray of Command", &[], &["Instant"], &[], RAY_OF_COMMAND),
        Vec::<String>::new()
    );
    assert_eq!(ray_of_command(RAY_OF_COMMAND), (P0, P1, true));
    // Control: without the last sentence the creature goes back untapped.
    let plain = "Untap target creature an opponent controls and gain control of it until end of turn. That creature gains haste until end of turn.";
    assert_eq!(ray_of_command(plain), (P0, P1, false));
}

#[test]
fn magus_of_the_unseen_taps_the_artifact_when_control_returns() {
    assert_eq!(
        gaps_with_subtypes(
            "Magus of the Unseen",
            &[],
            &["Creature"],
            &["Human", "Wizard"],
            MAGUS_OF_THE_UNSEEN
        ),
        Vec::<String>::new()
    );
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Library Card"; 4]);
    }
    let magus = scenario
        .add_creature_from_oracle(P0, "Magus of the Unseen", 1, 1, MAGUS_OF_THE_UNSEEN)
        .id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Their Relic", "")
        .id();
    let unit = || {
        engine::types::mana::ManaUnit::new(
            engine::types::mana::ManaType::Blue,
            ObjectId(0),
            false,
            vec![],
        )
    };
    scenario.with_mana_pool(P0, vec![unit(), unit()]);
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&relic).unwrap().tapped = true;
    runner.activate(magus, 0).target_object(relic).resolve();
    resolve_all(&mut runner);
    assert_eq!(runner.state().objects[&relic].controller, P0);
    assert!(!runner.state().objects[&relic].tapped);
    let turn = runner.state().turn_number;
    // Control returns as P0's turn ends (cleanup); look before P1's untap step.
    advance_to_cleanup_trigger(&mut runner, turn);
    let obj = &runner.state().objects[&relic];
    assert_eq!((obj.controller, obj.tapped), (P1, true));
}
