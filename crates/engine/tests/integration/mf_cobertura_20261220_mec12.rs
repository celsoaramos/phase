//! Cobertura 20/12/2026 (mec12): cards played through production entry points.

use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::triggers::process_triggers;
use engine::types::ability::{TargetFilter, TypedFilter};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const CONDUIT_OF_STORMS: &str = "Whenever this creature attacks, add {R} at the beginning of your next main phase this turn.\n{3}{R}{R}: Transform this creature.";

fn red(runner: &GameRunner) -> usize {
    runner
        .state()
        .players
        .iter()
        .find(|p| p.id == P0)
        .map(|p| p.mana_pool.count_color(ManaType::Red))
        .unwrap_or(0)
}

fn pass_until_stack_empty(runner: &mut GameRunner) {
    for _ in 0..8 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    panic!("stack did not empty");
}

fn pass_until_phase(runner: &mut GameRunner, phase: Phase) {
    for _ in 0..16 {
        if runner.state().phase == phase {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass priority");
    }
    panic!("never reached {phase:?}");
}

/// Runs a turn with Conduit of Storms, attacking with it or not. Returns the
/// red mana in P0's pool at end of combat and in the postcombat main phase.
fn conduit_turn(attack: bool) -> (usize, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let conduit = sc
        .add_creature(P0, "Conduit of Storms", 2, 3)
        .from_oracle_text(CONDUIT_OF_STORMS)
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&conduit)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    let attacks = if attack {
        vec![(conduit, AttackTarget::Player(P1))]
    } else {
        vec![]
    };
    runner
        .declare_attackers(&attacks)
        .expect("declare attackers");
    pass_until_stack_empty(&mut runner);
    pass_until_phase(&mut runner, Phase::EndCombat);
    let in_combat = red(&runner);
    pass_until_phase(&mut runner, Phase::PostCombatMain);
    pass_until_stack_empty(&mut runner);
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    (in_combat, red(&runner))
}

/// The attack trigger's {R} arrives at the beginning of the postcombat main
/// phase, not during combat.
#[test]
fn conduit_of_storms_adds_red_at_the_next_main_phase() {
    assert_eq!(conduit_turn(true), (0, 1));
}

/// Control: no attack, no mana.
#[test]
fn conduit_of_storms_adds_nothing_without_attacking() {
    assert_eq!(conduit_turn(false), (0, 0));
}

const PAROXYSM: &str = "Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player reveals the top card of their library. If that card is a land card, destroy that creature. Otherwise, it gets +3/+3 until end of turn.";

/// Paroxysm enchants the opponent's 2/2. At that player's upkeep the top card
/// of their library is a land or not. Returns the enchanted creature's zone and
/// power/toughness, and the revealed card's zone.
fn paroxysm_upkeep(top_is_land: bool) -> (Zone, (i32, i32), Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let revealed = if top_is_land {
        sc.add_land_to_library_top(P1, "Revealed Land").id()
    } else {
        sc.add_creature_to_library_top(P1, "Revealed Creature", 1, 1)
            .id()
    };
    let victim = sc.add_creature(P1, "Enchanted Bear", 2, 2).id();
    let aura = sc
        .add_enchantment_from_oracle(P0, "Paroxysm", PAROXYSM)
        .with_subtypes(vec!["Aura"])
        .with_keyword(Keyword::Enchant(TargetFilter::Typed(
            TypedFilter::creature(),
        )))
        .id();
    let mut runner = sc.build();
    attach_to(runner.state_mut(), aura, victim);
    runner.state_mut().active_player = P1;
    process_triggers(
        runner.state_mut(),
        &[GameEvent::PhaseChanged {
            phase: Phase::Upkeep,
        }],
    );
    assert!(!runner.state().stack.is_empty(), "Paroxysm triggers");
    runner.advance_until_stack_empty();
    let state = runner.state();
    let bear = &state.objects[&victim];
    (
        bear.zone,
        (bear.power.unwrap_or(0), bear.toughness.unwrap_or(0)),
        state.objects[&revealed].zone,
    )
}

/// A revealed land destroys the enchanted creature; the land stays on top.
#[test]
fn paroxysm_destroys_the_enchanted_creature_on_a_land() {
    let (zone, _, revealed) = paroxysm_upkeep(true);
    assert_eq!(zone, Zone::Graveyard);
    assert_eq!(revealed, Zone::Library);
}

/// Otherwise the enchanted creature gets +3/+3 and survives.
#[test]
fn paroxysm_pumps_the_enchanted_creature_on_a_nonland() {
    assert_eq!(
        paroxysm_upkeep(false),
        (Zone::Battlefield, (5, 5), Zone::Library)
    );
}

const CURSED_SCROLL: &str = "{3}, {T}: Choose a card name, then reveal a card at random from your hand. If that card has the chosen name, Cursed Scroll deals 2 damage to any target.";

/// Cursed Scroll with a one-card hand ("Grizzly Bears"), activated naming
/// `named` at P1. Returns P1's life after resolution.
fn cursed_scroll_life_after(named: &str) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Forest"]);
    scenario.with_library_top(P1, &["Forest"]);
    let scroll = scenario
        .add_artifact_from_oracle(P0, "Cursed Scroll", CURSED_SCROLL)
        .id();
    scenario.add_card_to_hand(P0, "Grizzly Bears");
    let mut runner = scenario.build();
    let seat = runner
        .state_mut()
        .players
        .iter_mut()
        .find(|seat| seat.id == P0)
        .expect("P0 is seated");
    for _ in 0..3 {
        seat.mana_pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            Vec::new(),
        ));
    }
    // CR 201.4: the name is chosen from the Oracle card reference.
    runner.state_mut().all_card_names =
        std::sync::Arc::from(["Grizzly Bears".to_string(), "Lightning Bolt".to_string()]);
    let before = runner.life(P1);
    runner
        .activate(scroll, 0)
        .choose_option(named)
        .target_player(P1)
        .resolve();
    assert!(
        runner.state().objects[&scroll].tapped,
        "the {{T}} cost was paid"
    );
    before - runner.life(P1)
}

/// CR 701.20a + CR 201.4: the only card in hand is revealed; it has the chosen
/// name, so Cursed Scroll deals 2 damage.
#[test]
fn cursed_scroll_deals_two_when_the_revealed_card_has_the_chosen_name() {
    assert_eq!(cursed_scroll_life_after("Grizzly Bears"), 2);
}

/// Control: the revealed card has another name, so no damage is dealt.
#[test]
fn cursed_scroll_deals_nothing_when_the_revealed_card_has_another_name() {
    assert_eq!(cursed_scroll_life_after("Lightning Bolt"), 0);
}

const DOOM_FORETOLD: &str = "At the beginning of each player's upkeep, that player sacrifices a nonland, nontoken permanent of their choice. If that player can't, they discard a card, they lose 2 life, you draw a card, you gain 2 life, you create a 2/2 white Knight creature token with vigilance, then you sacrifice this enchantment.";

struct DoomOutcome {
    doom: Zone,
    p1_hand: usize,
    p1_life_lost: i32,
    p0_hand: usize,
    p0_life_gained: i32,
    knights: usize,
}

/// P0 controls Doom Foretold; on P1's upkeep P1 either has a creature to
/// sacrifice or has none (and one card in hand).
fn doom_foretold_upkeep(p1_has_permanent: bool) -> DoomOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let doom = sc
        .add_enchantment_from_oracle(P0, "Doom Foretold", DOOM_FORETOLD)
        .id();
    if p1_has_permanent {
        sc.add_creature(P1, "Offered Bear", 2, 2);
    }
    sc.add_card_to_hand(P1, "Grizzly Bears");
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    let (p0_life, p1_life) = (runner.life(P0), runner.life(P1));
    process_triggers(
        runner.state_mut(),
        &[GameEvent::PhaseChanged {
            phase: Phase::Upkeep,
        }],
    );
    assert!(!runner.state().stack.is_empty(), "Doom Foretold triggers");
    runner.advance_until_stack_empty();
    let state = runner.state();
    let hand = |player| {
        state
            .players
            .iter()
            .find(|seat| seat.id == player)
            .map_or(0, |seat| seat.hand.len())
    };
    DoomOutcome {
        doom: state.objects[&doom].zone,
        p1_hand: hand(P1),
        p1_life_lost: p1_life - runner.life(P1),
        p0_hand: hand(P0),
        p0_life_gained: runner.life(P0) - p0_life,
        knights: runner
            .battlefield_names()
            .iter()
            .filter(|name| name.as_str() == "Knight")
            .count(),
    }
}

/// CR 608.2c + CR 701.21a: P1 can't sacrifice, so the whole list happens once:
/// discard, lose 2, P0 draws and gains 2, a Knight, then Doom Foretold goes.
#[test]
fn doom_foretold_runs_the_whole_list_when_the_player_cant_sacrifice() {
    let out = doom_foretold_upkeep(false);
    assert_eq!(out.p1_hand, 0, "P1 discarded");
    assert_eq!(out.p1_life_lost, 2);
    assert_eq!(out.p0_hand, 1, "P0 drew a card");
    assert_eq!(out.p0_life_gained, 2);
    assert_eq!(out.knights, 1);
    assert_eq!(out.doom, Zone::Graveyard);
}

/// Control: P1 sacrifices a permanent, so nothing else happens.
#[test]
fn doom_foretold_stops_after_a_sacrifice() {
    let out = doom_foretold_upkeep(true);
    assert_eq!(out.p1_hand, 1);
    assert_eq!(out.p1_life_lost, 0);
    assert_eq!(out.p0_hand, 0);
    assert_eq!(out.p0_life_gained, 0);
    assert_eq!(out.knights, 0);
    assert_eq!(out.doom, Zone::Battlefield);
}

const MANOR_GARGOYLE: &str = "Defender\nThis creature has indestructible as long as it has defender.\n{1}: Until end of turn, this creature loses defender and gains flying.";

/// Manor Gargoyle, optionally after its `{1}` ability, hit by "Destroy target
/// creature." Returns the Gargoyle's zone.
fn manor_gargoyle_after_destroy(activate_first: bool) -> Zone {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let gargoyle = sc
        .add_creature(P0, "Manor Gargoyle", 4, 4)
        .from_oracle_text_with_keywords(&["Defender"], MANOR_GARGOYLE)
        .id();
    let doom = sc
        .add_spell_to_hand_from_oracle(P0, "Doom Blade", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    if activate_first {
        let seat = runner
            .state_mut()
            .players
            .iter_mut()
            .find(|seat| seat.id == P0)
            .expect("P0 is seated");
        seat.mana_pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            Vec::new(),
        ));
        runner.activate(gargoyle, 0).resolve();
    }
    runner.cast(doom).target_objects(&[gargoyle]).resolve();
    runner.state().objects[&gargoyle].zone
}

/// CR 702.12b + CR 611.3a: with defender, the Gargoyle is indestructible.
#[test]
fn manor_gargoyle_with_defender_survives_destroy() {
    assert_eq!(manor_gargoyle_after_destroy(false), Zone::Battlefield);
}

/// Once its ability removes defender, the gate is false and it is destroyed.
#[test]
fn manor_gargoyle_without_defender_is_destroyed() {
    assert_eq!(manor_gargoyle_after_destroy(true), Zone::Graveyard);
}
