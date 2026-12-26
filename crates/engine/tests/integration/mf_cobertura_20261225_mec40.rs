//! Faixa C cobertura (mec40): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;

/// Coverage gaps of the face assembled from the Oracle text.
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
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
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

fn pool(types: &[ManaType]) -> Vec<ManaUnit> {
    types
        .iter()
        .map(|t| ManaUnit::new(*t, ObjectId(0), false, vec![]))
        .collect()
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

/// Pass priority until the stack is empty (both players pass each object).
fn drain_stack(runner: &mut GameRunner) {
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack did not drain");
}

// ---------------------------------------------------------------------------
// Detection Tower
// ---------------------------------------------------------------------------

const DETECTION_TOWER: &str = "{T}: Add {C}.\n{1}, {T}: Until end of turn, your opponents and creatures your opponents control with hexproof can be the targets of spells and abilities you control as though they didn't have hexproof.";

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// What P0's Shock may target once the opponent has hexproof and controls a
/// hexproof creature, after (`activate`) or without Detection Tower's ability.
struct TowerTargets {
    bogle: bool,
    opponent: bool,
    own_creature: bool,
}

fn shock_targets_with_tower(activate: bool) -> TowerTargets {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let tower = sc
        .add_land_from_oracle(P0, "Detection Tower", DETECTION_TOWER)
        .id();
    let bogle = sc
        .add_creature(P1, "Slippery Bogle", 1, 1)
        .with_keyword(Keyword::Hexproof)
        .id();
    sc.add_enchantment_from_oracle(P1, "Leyline of Sanctity", "You have hexproof.");
    let own = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    sc.with_mana_pool(P0, pool(&[ManaType::Red, ManaType::Colorless]));
    let mut runner = sc.build();
    if activate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: tower,
                ability_index: 1,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("Detection Tower's ability is activated");
        drain_stack(&mut runner);
    }
    cast(&mut runner, shock);
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "Shock asks for its target, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal = &target_slots[0].legal_targets;
    TowerTargets {
        bogle: legal.contains(&TargetRef::Object(bogle)),
        opponent: legal.contains(&TargetRef::Player(P1)),
        own_creature: legal.contains(&TargetRef::Object(own)),
    }
}

/// CR 702.11b + CR 702.11c + CR 611.2a: after the ability resolves, the
/// opponent's hexproof creature and the hexproof opponent are legal targets
/// for P0's spell this turn.
#[test]
fn detection_tower_lets_your_spells_target_hexproof_opponents_and_creatures() {
    let targets = shock_targets_with_tower(true);
    assert!(targets.bogle, "the hexproof creature can be targeted");
    assert!(targets.opponent, "the hexproof opponent can be targeted");
    assert!(targets.own_creature);
}

/// Control: without the activation, hexproof keeps both off the target list.
#[test]
fn detection_tower_unused_leaves_hexproof_in_force() {
    let targets = shock_targets_with_tower(false);
    assert!(!targets.bogle);
    assert!(!targets.opponent);
    assert!(targets.own_creature);
}

// ---------------------------------------------------------------------------
// Burn at the Stake
// ---------------------------------------------------------------------------

const BURN_AT_THE_STAKE: &str = "As an additional cost to cast this spell, tap any number of untapped creatures you control.\nBurn at the Stake deals damage to any target equal to three times the number of creatures tapped this way.";

/// P0 controls three untapped creatures and casts Burn at the Stake at P1,
/// tapping the first `tapped` of them for the additional cost. Returns P1's
/// life loss and how many of P0's creatures are tapped afterwards.
fn burn_at_the_stake(tapped: usize) -> (i32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let creatures: Vec<ObjectId> = ["Bear A", "Bear B", "Bear C"]
        .into_iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Burn at the Stake", false, BURN_AT_THE_STAKE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let life_before = runner.state().players[P1.0 as usize].life;
    runner
        .cast(spell)
        .pay_cost_with(&creatures[..tapped])
        .target_player(P1)
        .resolve();
    let state = runner.state();
    (
        life_before - state.players[P1.0 as usize].life,
        creatures
            .iter()
            .filter(|id| state.objects[*id].tapped)
            .count(),
    )
}

/// CR 107.1c + CR 601.2h: two creatures tapped for the cost — 6 damage, and
/// the third creature stays untapped.
#[test]
fn burn_at_the_stake_deals_three_per_creature_tapped_for_its_cost() {
    assert_eq!(burn_at_the_stake(2), (6, 2));
    assert_eq!(burn_at_the_stake(3), (9, 3));
}

/// Control: "any number" includes zero — nothing tapped, no damage.
#[test]
fn burn_at_the_stake_with_nothing_tapped_deals_no_damage() {
    assert_eq!(burn_at_the_stake(0), (0, 0));
}

/// CR 608.2c: the count is the set Burn at the Stake's own cost tapped, even
/// when a response resolves first and taps creatures of its own. P0 taps two
/// creatures for the cost; P1 answers with an instant that taps P1's three
/// creatures. Returns P1's life loss.
fn burn_at_the_stake_after_a_tapping_response() -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let creatures: Vec<ObjectId> = ["Bear A", "Bear B"]
        .into_iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    for name in ["Wolf A", "Wolf B", "Wolf C"] {
        sc.add_creature(P1, name, 2, 2);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Burn at the Stake", false, BURN_AT_THE_STAKE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let response = sc
        .add_spell_to_hand_from_oracle(P1, "Mass Rest", true, "Tap all creatures you control.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let life_before = runner.state().players[P1.0 as usize].life;
    runner
        .cast(spell)
        .pay_cost_with(&creatures)
        .target_player(P1)
        .commit();
    runner.act(GameAction::PassPriority).expect("P0 passes");
    cast(&mut runner, response);
    drain_stack(&mut runner);
    life_before - runner.state().players[P1.0 as usize].life
}

#[test]
fn burn_at_the_stake_counts_its_own_cost_after_a_response() {
    assert_eq!(burn_at_the_stake_after_a_tapping_response(), 6);
}

// ---------------------------------------------------------------------------
// Wall of Shadows
// ---------------------------------------------------------------------------

const WALL_OF_SHADOWS: &str = "Defender (This creature can't attack.)\nPrevent all damage that would be dealt to this creature by creatures it's blocking.\nThis creature can't be the target of spells that can target only Walls or of abilities that can target only Walls.";

/// Which Walls a P0 spell or ability with `oracle` may target: Wall of
/// Shadows (P1) and another Wall (P1), beside a third Wall. `ability` puts the text on an artifact
/// as a `{T}:` ability instead of an instant.
fn wall_targets(oracle: &str, ability: bool) -> (bool, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let shadows = sc
        .add_creature_from_oracle(P1, "Wall of Shadows", 0, 1, WALL_OF_SHADOWS)
        .with_subtypes(vec!["Wall"])
        .id();
    let stone = sc
        .add_creature(P1, "Wall of Stone", 0, 8)
        .with_subtypes(vec!["Wall"])
        .with_keyword(Keyword::Defender)
        .id();
    // A second ordinary Wall keeps the target prompt open (one legal target
    // would be chosen automatically).
    sc.add_creature(P1, "Wall of Wood", 0, 3)
        .with_subtypes(vec!["Wall"])
        .with_keyword(Keyword::Defender);
    let mut runner = if ability {
        let rod = sc
            .add_artifact_from_oracle(P0, "Wall Breaker", &format!("{{T}}: {oracle}"))
            .id();
        let mut runner = sc.build();
        runner
            .act(GameAction::ActivateAbility {
                source_id: rod,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("the ability is activated");
        runner
    } else {
        let spell = sc
            .add_spell_to_hand_from_oracle(P0, "Wall Spell", true, oracle)
            .with_mana_cost(ManaCost::generic(0))
            .id();
        let mut runner = sc.build();
        cast(&mut runner, spell);
        runner
    };
    let WaitingFor::TargetSelection { target_slots, .. } = runner.state().waiting_for.clone()
    else {
        panic!(
            "a target is asked for, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal = &target_slots[0].legal_targets;
    let _ = &mut runner;
    (
        legal.contains(&TargetRef::Object(shadows)),
        legal.contains(&TargetRef::Object(stone)),
    )
}

/// CR 115.1a + CR 115.1c: a spell or an ability whose only targets are Walls
/// can't target Wall of Shadows; it can still target the other Wall.
#[test]
fn wall_of_shadows_cant_be_targeted_by_wall_only_spells_and_abilities() {
    assert_eq!(wall_targets("Destroy target Wall.", false), (false, true));
    assert_eq!(wall_targets("Destroy target Wall.", true), (false, true));
}

/// Control: a requirement that can name other creatures ("target creature")
/// may target Wall of Shadows.
#[test]
fn wall_of_shadows_can_be_targeted_by_wider_requirements() {
    assert_eq!(
        wall_targets("Destroy target creature.", false),
        (true, true)
    );
    assert_eq!(wall_targets("Destroy target creature.", true), (true, true));
}

/// The whole printed face carries no coverage gap.
#[test]
fn wall_of_shadows_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Wall of Shadows",
            &["Defender"],
            &["Creature"],
            &["Wall"],
            WALL_OF_SHADOWS
        ),
        Vec::<String>::new()
    );
}

// --- Carth the Lion: CR 606.4 + CR 606.5 additional loyalty cost ---

const CARTH_THE_LION: &str = "Whenever Carth enters or a planeswalker you control dies, look at the top seven cards of your library. You may reveal a planeswalker card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.\nPlaneswalkers' loyalty abilities you activate cost an additional [+1] to activate.";

const LOYALTY_WALKER: &str = "+1: You gain 1 life.\n\u{2212}1: You gain 2 life.\n\u{2212}3: You gain 3 life.\n\u{2212}4: You gain 4 life.";

/// Activates `LOYALTY_WALKER`'s ability `index` (0: [+1], 1: [−1], 2: [−3],
/// 3: [−4]) from 3 loyalty, with Carth controlled by `carth` (or absent), and
/// returns the walker's loyalty after paying the cost (0 once it has left the
/// battlefield), or `None` when the activation is refused.
fn walker_loyalty_after(
    carth: Option<engine::types::player::PlayerId>,
    index: usize,
) -> Option<u32> {
    walker_after(carth, index).map(|(loyalty, _)| loyalty)
}

/// [`walker_loyalty_after`] with the stack size right after the activation.
fn walker_after(
    carth: Option<engine::types::player::PlayerId>,
    index: usize,
) -> Option<(u32, usize)> {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if let Some(owner) = carth {
        scenario.add_creature_from_oracle(owner, "Carth the Lion", 3, 5, CARTH_THE_LION);
    }
    let walker = scenario
        .add_planeswalker_from_oracle(P0, "Test Walker", "Test", 3, LOYALTY_WALKER)
        .id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: walker,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .ok()?;
    let stack = runner.state().stack.len();
    assert!(stack >= 1, "the ability is on the stack");
    // A walker left with no loyalty is put into its owner's graveyard (CR 704.5i).
    let loyalty = runner
        .state()
        .objects
        .get(&walker)
        .filter(|walker| walker.zone == engine::types::zones::Zone::Battlefield)
        .and_then(|walker| walker.loyalty)
        .unwrap_or(0);
    Some((loyalty, stack))
}

#[test]
fn carth_the_lion_adds_one_loyalty_to_each_cost() {
    // CR 606.5's own example: a [+1] puts two counters, a [−3] removes two.
    assert_eq!(walker_loyalty_after(Some(P0), 0), Some(5));
    assert_eq!(walker_loyalty_after(Some(P0), 2), Some(1));
    // A [−1] becomes a cost that adds and removes nothing.
    assert_eq!(walker_loyalty_after(Some(P0), 1), Some(3));
}

#[test]
fn carth_the_lion_makes_an_otherwise_unaffordable_minus_ability_activatable() {
    // CR 606.6: the [−4] counts the additional cost, so 3 loyalty suffices.
    assert_eq!(walker_loyalty_after(None, 3), None);
    assert_eq!(walker_loyalty_after(Some(P0), 3), Some(0));
    // The walker paid its last loyalty and died (CR 704.5i), so Carth's own
    // "a planeswalker you control dies" trigger waits above the ability.
    assert_eq!(walker_after(Some(P0), 3).map(|(_, stack)| stack), Some(2));
}

#[test]
fn loyalty_costs_are_unchanged_without_your_carth() {
    assert_eq!(walker_loyalty_after(None, 0), Some(4));
    assert_eq!(walker_loyalty_after(None, 2), Some(0));
    // An opponent's Carth changes only the abilities that player activates.
    assert_eq!(walker_loyalty_after(Some(P1), 0), Some(4));
    assert_eq!(walker_loyalty_after(Some(P1), 2), Some(0));
}

#[test]
fn carth_the_lion_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Carth the Lion",
            &[],
            &["Creature"],
            &["Human", "Warrior"],
            CARTH_THE_LION
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// Old Fat Spider Can't See Me
// ---------------------------------------------------------------------------

const OLD_FAT_SPIDER: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after IV.)\nI — Target creature you control gains hexproof for as long as this Saga remains on the battlefield.\nII — Prevent all damage that would be dealt by up to one target creature for as long as this Saga remains on the battlefield.\nIII, IV — Draw a card.";

const PREY_UPON: &str = "Target creature you control fights target creature you don't control.";

const DISENCHANT: &str = "Destroy target artifact or enchantment.";

/// What chapter II's single target is, if any.
#[derive(Clone, Copy)]
enum ChapterTwoTarget {
    Ogre,
    Declined,
}

/// The Saga (one lore counter) reaches chapter II after P0's draw step and
/// shields `chapter_two`'s choice; `destroy_saga` then has P0 Disenchant it.
/// P0's 2/2 bear then fights P1's 3/3 ogre. Returns (bear survived, damage
/// marked on the ogre).
fn old_fat_spider_fight(chapter_two: ChapterTwoTarget, destroy_saga: bool) -> (bool, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Forest"; 6]);
    let saga = sc
        .add_enchantment_from_oracle(P0, "Old Fat Spider Can't See Me", "")
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(OLD_FAT_SPIDER)
        .id();
    sc.with_counter(saga, engine::types::counter::CounterType::Lore, 1);
    let bear = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let ogre = sc.add_creature(P1, "Gray Ogre", 3, 3).id();
    let prey = sc
        .add_spell_to_hand_from_oracle(P0, "Prey Upon", false, PREY_UPON)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let disenchant = sc
        .add_spell_to_hand_from_oracle(P0, "Disenchant", true, DISENCHANT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P0;
        state.phase = Phase::Draw;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    runner.advance_to_phase(Phase::PreCombatMain);
    let mut asked = false;
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                asked = true;
                assert!(
                    target_slots[0]
                        .legal_targets
                        .contains(&TargetRef::Object(ogre)),
                    "chapter II may target any creature"
                );
                let target = match chapter_two {
                    ChapterTwoTarget::Ogre => Some(TargetRef::Object(ogre)),
                    ChapterTwoTarget::Declined => None,
                };
                runner
                    .act(GameAction::ChooseTarget { target })
                    .expect("chapter II's target is chosen");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(asked, "chapter II asks for its optional target");
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    if destroy_saga {
        cast(&mut runner, disenchant);
        choose_targets(&mut runner, &[saga]);
        drain_stack(&mut runner);
        assert!(
            !runner.state().battlefield.contains(&saga),
            "the Saga is destroyed"
        );
    }
    cast(&mut runner, prey);
    choose_targets(&mut runner, &[bear, ogre]);
    drain_stack(&mut runner);
    (
        runner.state().battlefield.contains(&bear),
        runner.state().objects[&ogre].damage_marked,
    )
}

/// Answer each target prompt with the next object (a slot with a single
/// legal choice is filled by the engine and asks nothing), then check that
/// the spell was cast.
fn choose_targets(runner: &mut GameRunner, wanted: &[ObjectId]) {
    for &object in wanted {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) {
            runner
                .act(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(object)),
                })
                .expect("the target is chosen");
        }
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "the spell is cast, got {:?}",
        runner.state().waiting_for
    );
}

#[test]
fn old_fat_spider_chapter_two_prevents_damage_dealt_by_its_target() {
    // The ogre's 3 fight damage is prevented; the bear's 2 still lands.
    assert_eq!(
        old_fat_spider_fight(ChapterTwoTarget::Ogre, false),
        (true, 2)
    );
}

#[test]
fn old_fat_spider_shield_ends_when_the_saga_leaves() {
    // CR 611.2b: the duration ended with the Saga, so the ogre kills the bear.
    assert_eq!(
        old_fat_spider_fight(ChapterTwoTarget::Ogre, true),
        (false, 2)
    );
}

#[test]
fn old_fat_spider_chapter_two_with_no_target_prevents_nothing() {
    assert_eq!(
        old_fat_spider_fight(ChapterTwoTarget::Declined, false),
        (false, 2)
    );
}

#[test]
fn old_fat_spider_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Old Fat Spider Can't See Me",
            &[],
            &["Enchantment"],
            &["Saga"],
            OLD_FAT_SPIDER
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------- Sokrates, Athenian Teacher

const SOKRATES: &str = "Defender\nSokrates has hexproof as long as it's untapped.\nSokratic Dialogue \u{2014} {T}: Until end of turn, target creature gains \"If this creature would deal combat damage to a player, prevent that damage. This creature's controller and that player each draw half that many cards, rounded down.\"";

const LIBRARY: [&str; 6] = ["Card A", "Card B", "Card C", "Card D", "Card E", "Card F"];

/// What a 5-power attacker's combat damage did to its defending player.
#[derive(Debug, PartialEq, Eq)]
struct DialogueOutcome {
    defender_life: i32,
    attacker_controller_drew: usize,
    defender_drew: usize,
}

/// P0's 5/5 attacks P1, optionally after Sokrates' dialogue made it gain the
/// shield. Both players have libraries to draw from.
fn sokratic_attack(dialogue: bool) -> DialogueOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let sokrates = sc
        .add_creature_from_oracle(P0, "Sokrates, Athenian Teacher", 0, 4, SOKRATES)
        .id();
    let attacker = sc.add_creature(P0, "Craw Beast", 5, 5).id();
    sc.with_library_top(P0, &LIBRARY);
    sc.with_library_top(P1, &LIBRARY);
    let mut runner = sc.build();
    let hand = |runner: &GameRunner, player: usize| runner.state().players[player].hand.len();
    let hands_before = (hand(&runner, 0), hand(&runner, 1));

    if dialogue {
        runner
            .activate(sokrates, 0)
            .target_object(attacker)
            .resolve();
        assert!(runner.state().objects[&sokrates].tapped);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P1))])
        .expect("the 5/5 attacks");
    for _ in 0..40 {
        if runner.state().phase == Phase::EndCombat || runner.state().phase == Phase::PostCombatMain
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    DialogueOutcome {
        defender_life: runner.life(P1),
        attacker_controller_drew: hand(&runner, 0) - hands_before.0,
        defender_drew: hand(&runner, 1) - hands_before.1,
    }
}

/// CR 615.1a + CR 615.5: the granted shield prevents the 5 combat damage, and
/// the creature's controller and the player it would have been dealt to each
/// draw half of it, rounded down (2).
#[test]
fn sokrates_dialogue_turns_combat_damage_into_cards_for_both_players() {
    assert_eq!(
        sokratic_attack(true),
        DialogueOutcome {
            defender_life: 20,
            attacker_controller_drew: 2,
            defender_drew: 2,
        }
    );
}

#[test]
fn creature_without_the_dialogue_deals_its_combat_damage() {
    assert_eq!(
        sokratic_attack(false),
        DialogueOutcome {
            defender_life: 15,
            attacker_controller_drew: 0,
            defender_drew: 0,
        }
    );
}

#[test]
fn sokrates_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Sokrates, Athenian Teacher",
        &["Defender"],
        &["Legendary", "Creature"],
        &["Human", "Advisor"],
        SOKRATES,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

// ----------------------------------------------------- Ian Malcolm, Chaotician

const IAN_MALCOLM: &str = "Whenever a player draws their second card each turn, that player exiles the top card of their library.\nDuring each player's turn, that player may cast a spell from among the cards they don't own exiled with Ian Malcolm, and mana of any type can be spent to cast it.";

const DRAW_TWO: &str = "Target player draws two cards.";

/// P0 controls Ian Malcolm and makes `drawer` draw two cards during P0's
/// turn, so that player exiles a 2/2 costing {1}{G} from the top of their
/// library. Returns the runner and the exiled creature; P0 has {U}{U}.
fn ian_exiles_from(drawer: engine::types::player::PlayerId) -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Ian Malcolm, Chaotician", 2, 2, IAN_MALCOLM);
    let draw = sc
        .add_spell_to_hand_from_oracle(P0, "Draw Two", false, DRAW_TWO)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let bear = sc
        .add_creature_to_library_top(drawer, "Library Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    sc.with_library_top(drawer, &["Card A", "Card B"]);
    sc.with_mana_pool(P0, pool(&[ManaType::Blue, ManaType::Blue]));
    let mut runner = sc.build();
    runner.cast(draw).target_player(drawer).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&bear].zone,
        engine::types::zones::Zone::Exile,
        "the second draw makes that player exile their top card"
    );
    (runner, bear)
}

/// CR 102.1 + CR 609.4b: during P0's turn, P0 may cast the card P1 owns that
/// was exiled with Ian Malcolm, paying {1}{G} with blue mana.
#[test]
fn ian_malcolm_lets_the_active_player_cast_an_exiled_card_they_dont_own() {
    let (mut runner, bear) = ian_exiles_from(P1);
    cast(&mut runner, bear);
    drain_stack(&mut runner);
    let bear = &runner.state().objects[&bear];
    assert_eq!(bear.zone, engine::types::zones::Zone::Battlefield);
    assert_eq!(bear.controller, P0);
}

/// CR 108.3: a card P0 owns that was exiled with Ian Malcolm is not castable
/// by P0.
#[test]
fn ian_malcolm_does_not_let_a_player_cast_their_own_exiled_card() {
    let (mut runner, bear) = ian_exiles_from(P0);
    let card_id = runner.state().objects[&bear].card_id;
    assert!(runner
        .act(GameAction::CastSpell {
            object_id: bear,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
}

#[test]
fn ian_malcolm_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Ian Malcolm, Chaotician",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Scientist"],
        IAN_MALCOLM,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

// ----------------------------------------------------------- Share the Spoils

const SHARE_THE_SPOILS: &str = "When this enchantment enters and whenever an opponent loses the game, exile the top card of each player's library.\nDuring each player's turn, that player may play a land or cast a spell from among cards exiled with this enchantment, and they may spend mana as though it were mana of any color to cast that spell. When they do, exile the top card of their library.";

struct SpoilsTable {
    runner: GameRunner,
    /// P1's 2/2 costing {1}{G}, exiled by the enters trigger.
    bear: ObjectId,
    /// P0's 1/1 costing {W}, exiled by the enters trigger.
    squire: ObjectId,
    /// The card under P0's exiled one.
    p0_next: ObjectId,
}

/// P0 casts Share the Spoils; its enters trigger exiles P1's bear and P0's
/// squire. P0 then has {U}{U}{U} left.
fn share_the_spoils_table() -> SpoilsTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let spoils = sc
        .add_enchantment_to_hand_from_oracle(P0, "Share the Spoils", SHARE_THE_SPOILS)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let p0_next = sc.add_card_to_library_top(P0, "P0 Next");
    let squire = sc
        .add_creature_to_library_top(P0, "Library Squire", 1, 1)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    sc.add_card_to_library_top(P1, "P1 Next");
    let bear = sc
        .add_creature_to_library_top(P1, "Library Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    sc.with_mana_pool(
        P0,
        pool(&[
            ManaType::Red,
            ManaType::Colorless,
            ManaType::Blue,
            ManaType::Blue,
            ManaType::Blue,
        ]),
    );
    let mut runner = sc.build();
    cast(&mut runner, spoils);
    drain_stack(&mut runner);
    for card in [bear, squire] {
        assert_eq!(
            runner.state().objects[&card].zone,
            engine::types::zones::Zone::Exile,
            "the enters trigger exiles each player's top card"
        );
    }
    SpoilsTable {
        runner,
        bear,
        squire,
        p0_next,
    }
}

/// CR 102.1 + CR 603.2 + CR 607.2a: during P0's turn P0 casts P1's exiled
/// bear with blue mana, and "When they do" exiles the top card of P0's
/// library.
#[test]
fn share_the_spoils_cast_exiles_the_casters_next_card() {
    let SpoilsTable {
        mut runner,
        bear,
        p0_next,
        ..
    } = share_the_spoils_table();
    cast(&mut runner, bear);
    drain_stack(&mut runner);
    let state = runner.state();
    assert_eq!(
        state.objects[&bear].zone,
        engine::types::zones::Zone::Battlefield
    );
    assert_eq!(state.objects[&bear].controller, P0);
    assert_eq!(
        state.objects[&p0_next].zone,
        engine::types::zones::Zone::Exile,
        "the play trigger exiles the top card of the caster's library"
    );
}

/// Ruling: the permission is one land or one spell per turn, so a second
/// exiled card is not castable the same turn.
#[test]
fn share_the_spoils_allows_one_play_per_turn() {
    let SpoilsTable {
        mut runner,
        bear,
        squire,
        ..
    } = share_the_spoils_table();
    cast(&mut runner, bear);
    drain_stack(&mut runner);
    let card_id = runner.state().objects[&squire].card_id;
    assert!(runner
        .act(GameAction::CastSpell {
            object_id: squire,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
}

#[test]
fn share_the_spoils_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Share the Spoils",
        &[],
        &["Enchantment"],
        &[],
        SHARE_THE_SPOILS,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

// ------------------------------------------------ Nathan Drake, Treasure Hunter

const NATHAN_DRAKE: &str = "First strike\nYou may spend mana as though it were mana of any color to cast spells you don't own or to activate abilities of permanents you control but don't own.\nWhenever Nathan Drake attacks, exile the top card of each player's library. You may cast a spell from among those cards.";

/// Nathan Drake attacks; P1's 2/2 costing {1}{G} and P0's own 1/1 costing {W}
/// are exiled, and P0 has {U}{B} while the trigger resolves. Returns the
/// runner at the resolution-time pick, the bear and the squire.
fn nathan_drake_pick() -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let nathan = sc
        .add_creature_from_oracle(P0, "Nathan Drake, Treasure Hunter", 3, 2, NATHAN_DRAKE)
        .with_keyword(Keyword::FirstStrike)
        .id();
    let squire = sc
        .add_creature_to_library_top(P0, "Library Squire", 1, 1)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 0,
        })
        .id();
    let bear = sc
        .add_creature_to_library_top(P1, "Library Bear", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(nathan, engine::game::combat::AttackTarget::Player(P1))])
        .expect("Nathan Drake attacks");
    for unit in pool(&[ManaType::Blue, ManaType::Black]) {
        let _ = runner.state_mut().add_mana_to_pool(P0, unit);
    }
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                return (runner, bear, squire, cards);
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the attack trigger never offered its pick");
}

/// CR 608.2g + CR 609.4b + CR 108.3: as the attack trigger resolves, both
/// exiled cards are offered; P0 picks P1's bear and pays {1}{G} with {U}{B}:
/// mana counts as any color for a spell P0 doesn't own.
#[test]
fn nathan_drake_casts_an_opponents_exiled_card_with_any_color_mana() {
    let (mut runner, bear, squire, mut offered) = nathan_drake_pick();
    offered.sort();
    let mut expected = vec![bear, squire];
    expected.sort();
    assert_eq!(offered, expected);
    runner
        .act(GameAction::SelectCards { cards: vec![bear] })
        .expect("pick the bear");
    pay_from_pool(&mut runner);
    assert_eq!(
        runner.state().objects[&bear].zone,
        engine::types::zones::Zone::Stack,
        "the bear is cast during the trigger's resolution, found {:?}",
        runner.state().waiting_for
    );
    assert_eq!(runner.state().players[0].mana_pool.total(), 0);
}

/// CR 609.4b + CR 108.3 (control): P0's own squire gets no concession, so
/// {U}{B} cannot pay its {W} and it never reaches the stack.
#[test]
fn nathan_drake_gives_no_concession_for_a_card_you_own() {
    let (mut runner, _, squire, _) = nathan_drake_pick();
    runner
        .act(GameAction::SelectCards {
            cards: vec![squire],
        })
        .expect("pick the squire");
    pay_from_pool(&mut runner);
    assert_ne!(
        runner.state().objects[&squire].zone,
        engine::types::zones::Zone::Stack,
        "{{U}}{{B}} must not pay {{W}} for a spell P0 owns"
    );
    assert_eq!(runner.state().players[0].mana_pool.total(), 2);
}

/// Pay a pending mana cost from the pool; stops when nothing more is payable.
fn pay_from_pool(runner: &mut GameRunner) {
    for _ in 0..8 {
        if !matches!(runner.state().waiting_for, WaitingFor::ManaPayment { .. }) {
            return;
        }
        if runner.act(GameAction::PassPriority).is_err() {
            return;
        }
    }
}

/// CR 608.2g: declining the pick leaves no later permission over the batch.
#[test]
fn nathan_drake_declined_pick_grants_nothing_later() {
    let (mut runner, bear, _, _) = nathan_drake_pick();
    runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("decline");
    for _ in 0..20 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    for unit in pool(&[ManaType::Green, ManaType::Green]) {
        let _ = runner.state_mut().add_mana_to_pool(P0, unit);
    }
    let card_id = runner.state().objects[&bear].card_id;
    assert!(runner
        .act(GameAction::CastSpell {
            object_id: bear,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
}

#[test]
fn nathan_drake_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Nathan Drake, Treasure Hunter",
        &["First strike"],
        &["Legendary", "Creature"],
        &["Human", "Rogue"],
        NATHAN_DRAKE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

// ------------------------------------------------------- Sanwell, Avenger Ace

const SANWELL: &str = "As long as an artifact creature you control is attacking, prevent all damage that would be dealt to Sanwell.\nWhenever Sanwell becomes tapped, exile the top six cards of your library. You may cast a Vehicle or artifact creature spell from among them. Then put the rest on the bottom of your library in a random order.";

/// Sanwell attacks (and so becomes tapped): the top six of P0's library are an
/// artifact-creature golem costing {2}, a plain 2/2 costing {2} and four
/// fillers; a seventh card sits under them. P0 has {C}{C}.
struct SanwellTable {
    runner: GameRunner,
    golem: ObjectId,
    bear: ObjectId,
    deep: ObjectId,
    offered: Vec<ObjectId>,
}

fn sanwell_table() -> SanwellTable {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let sanwell = sc
        .add_creature_from_oracle(P0, "Sanwell, Avenger Ace", 3, 1, SANWELL)
        .id();
    let deep = sc.add_card_to_library_top(P0, "Deep Card");
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C", "Filler D"]);
    let bear = sc
        .add_creature_to_library_top(P0, "Library Bear", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let golem = sc
        .add_creature_to_library_top(P0, "Library Golem", 2, 2)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(sanwell, engine::game::combat::AttackTarget::Player(P1))])
        .expect("Sanwell attacks");
    for unit in pool(&[ManaType::Colorless, ManaType::Colorless]) {
        let _ = runner.state_mut().add_mana_to_pool(P0, unit);
    }
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                return SanwellTable {
                    runner,
                    golem,
                    bear,
                    deep,
                    offered: cards,
                };
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the tapped trigger never offered its pick");
}

/// CR 608.2g + CR 401.4: only the artifact creature is offered; P0 casts it for
/// {2} during the resolution and the other five exiled cards go to the bottom
/// of the library, under the card that was seventh.
#[test]
fn sanwell_casts_one_artifact_creature_and_bottoms_the_rest() {
    let SanwellTable {
        mut runner,
        golem,
        bear,
        deep,
        offered,
    } = sanwell_table();
    assert_eq!(offered, vec![golem], "the plain creature is not offered");
    runner
        .act(GameAction::SelectCards { cards: vec![golem] })
        .expect("pick the golem");
    pay_from_pool(&mut runner);
    let state = runner.state();
    assert_eq!(
        state.objects[&golem].zone,
        engine::types::zones::Zone::Stack,
        "found {:?}",
        state.waiting_for
    );
    let library = &state.players[0].library;
    assert_eq!(
        library.len(),
        6,
        "the five uncast cards return under the deep card"
    );
    assert_eq!(library[0], deep);
    assert!(library.contains(&bear));
}

/// CR 608.2g (control): declining casts nothing and all six go to the bottom.
#[test]
fn sanwell_declined_pick_bottoms_all_six() {
    let SanwellTable {
        mut runner,
        golem,
        deep,
        ..
    } = sanwell_table();
    runner
        .act(GameAction::SelectCards { cards: vec![] })
        .expect("decline");
    let library = &runner.state().players[0].library;
    assert_eq!(library.len(), 7);
    assert_eq!(library[0], deep);
    assert!(library.contains(&golem));
}

#[test]
fn sanwell_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Sanwell, Avenger Ace",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Pilot"],
        SANWELL,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}
