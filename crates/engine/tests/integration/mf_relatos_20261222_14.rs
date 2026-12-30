//! Relatos da mesa, rodada de 22/12/2026 14h.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ChosenAttribute, TargetRef};
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

fn tokens_named(runner: &GameRunner, name: &str) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| state.objects[*id].is_token && state.objects[*id].name == name)
        .count()
}

fn cost(shards: Vec<ManaCostShard>) -> ManaCost {
    ManaCost::Cost { shards, generic: 0 }
}

/// Passes priority until the stack is empty.
fn settle(runner: &mut GameRunner) {
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            || !matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never empties: {}", runner.state().stack.len());
}

const CAT_COLLECTOR: &str = "Whenever you gain life for the first time during each of your turns, create a 1/1 white Cat creature token.";
const SANCTIFIER: &str = "Whenever another creature you control enters, you gain 1 life.";

/// Cat Collector (relato 9bfb2440): it made a Cat for every life gain and looped with
/// Hinterland Sanctifier. CR 603.2: one Cat, for the turn's first gain.
#[test]
fn cat_collector_triggers_for_the_first_gain_of_your_turn_only() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Cat Collector", 3, 2, CAT_COLLECTOR);
    scenario.add_creature_from_oracle(P0, "Hinterland Sanctifier", 1, 2, SANCTIFIER);
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "First Gain", true, "You gain 1 life.")
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Second Gain", true, "You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let life = runner.life(P0);
    assert!(cast(&mut runner, first));
    settle(&mut runner);
    assert_eq!(tokens_named(&runner, "Cat"), 1);
    assert_eq!(runner.life(P0), life + 2, "the Cat gives one more life");
    assert!(cast(&mut runner, second));
    settle(&mut runner);
    assert_eq!(tokens_named(&runner, "Cat"), 1, "not the turn's first gain");
}

/// "Each of YOUR turns": a gain on the opponent's turn makes no Cat.
#[test]
fn cat_collector_ignores_life_gained_on_the_opponents_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P1, "Cat Collector", 3, 2, CAT_COLLECTOR);
    let gain = scenario
        .add_spell_to_hand_from_oracle(P1, "Gain", true, "You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let life = runner.life(P1);
    runner.act(GameAction::PassPriority).expect("P0 passes");
    assert!(cast(&mut runner, gain));
    settle(&mut runner);
    assert_eq!(runner.life(P1), life + 1);
    assert_eq!(tokens_named(&runner, "Cat"), 0);
}

const COURTYARD: &str = "As this land enters, choose a creature type.\n{T}: Add {C}.\n{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type or activate an ability of a creature source of the chosen type.";
const TERRITORY: &str = "As this land enters, choose a creature type.\n{T}: Add {C}.\n{T}: Add one mana of any color. Spend this mana only to cast a creature spell of the chosen type.";
const REALMS: &str = "As this land enters, choose Elemental, Elf, Faerie, Giant, Goblin, Kithkin, Merfolk, or Treefolk.\n{T}: Add {C}.\n{T}: Add one mana of any color. Spend this mana only to cast a spell of the chosen type or activate an ability of a source of the chosen type.";

/// One untapped land that chose `Sliver`, and what the {W} of its second ability pays for.
struct ChosenTypeLand {
    changeling: bool,
    bear: bool,
    kindred_sorcery: bool,
    sliver_ability: bool,
    sliver_artifact_ability: bool,
    bear_ability: bool,
}

fn chosen_type_land(oracle: &str) -> ChosenTypeLand {
    let run = |what: &str| {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let land = scenario
            .add_land_from_oracle(P0, "Chosen Type Land", oracle)
            .id();
        let white = || cost(vec![ManaCostShard::White]);
        let subject = match what {
            "changeling" => scenario
                .add_creature_to_hand_from_oracle(P0, "Mirror Entity", 1, 1, "Changeling")
                .with_keyword(Keyword::Changeling)
                .with_mana_cost(white())
                .id(),
            "bear" => scenario
                .add_creature_to_hand_from_oracle(P0, "Bear", 1, 1, "")
                .with_subtypes(vec!["Bear"])
                .with_mana_cost(white())
                .id(),
            "kindred" => scenario
                .add_spell_to_hand_from_oracle(P0, "Sliver Rite", false, "You gain 1 life.")
                .with_subtypes(vec!["Sliver"])
                .with_mana_cost(white())
                .id(),
            "sliver ability" | "bear ability" => scenario
                .add_creature_from_oracle(P0, "Activator", 1, 1, "{W}: You gain 1 life.")
                .with_subtypes(vec![if what == "bear ability" {
                    "Bear"
                } else {
                    "Sliver"
                }])
                .id(),
            _ => scenario
                .add_artifact_from_oracle(P0, "Sliver Relic", "{W}: You gain 1 life.")
                .with_subtypes(vec!["Sliver"])
                .id(),
        };
        let mut runner = scenario.build();
        if what == "sliver artifact ability" {
            // CR 205.3d: only a kindred artifact keeps a creature type.
            let relic = runner.state_mut().objects.get_mut(&subject).unwrap();
            relic.card_types.core_types.push(CoreType::Kindred);
            relic.base_card_types = relic.card_types.clone();
        }
        runner.state_mut().all_creature_types =
            vec!["Bear".into(), "Shapeshifter".into(), "Sliver".into()];
        runner
            .state_mut()
            .objects
            .get_mut(&land)
            .unwrap()
            .chosen_attributes
            .push(ChosenAttribute::CreatureType("Sliver".into()));
        if runner.state().objects[&subject].zone == Zone::Hand {
            cast(&mut runner, subject)
        } else {
            runner
                .act(GameAction::ActivateAbility {
                    source_id: subject,
                    ability_index: 0,
                    payment_mode: CastPaymentMode::Auto,
                })
                .is_ok()
        }
    };
    ChosenTypeLand {
        changeling: run("changeling"),
        bear: run("bear"),
        kindred_sorcery: run("kindred"),
        sliver_ability: run("sliver ability"),
        sliver_artifact_ability: run("sliver artifact ability"),
        bear_ability: run("bear ability"),
    }
}

/// Secluded Courtyard (relato 017bd84a): Mirror Entity in hand wasn't of the chosen type.
/// CR 702.73a + CR 604.3: changeling works in every zone. CR 106.6: the same mana also
/// activates abilities of creatures of the type.
#[test]
fn secluded_courtyard_pays_for_changelings_and_abilities_of_the_type() {
    let land = chosen_type_land(COURTYARD);
    assert!(land.changeling, "a changeling is a Sliver");
    assert!(land.sliver_ability, "ability of a Sliver creature");
    assert!(!land.bear && !land.bear_ability, "Bears aren't Slivers");
    assert!(!land.kindred_sorcery, "only creature spells");
    assert!(!land.sliver_artifact_ability, "only creature sources");
}

/// Unclaimed Territory prints no ability half.
#[test]
fn unclaimed_territory_pays_for_changelings_but_no_ability() {
    let land = chosen_type_land(TERRITORY);
    assert!(land.changeling);
    assert!(!land.bear && !land.sliver_ability && !land.bear_ability);
}

/// Eclipsed Realms names any spell and any source of the type.
#[test]
fn eclipsed_realms_pays_for_any_spell_or_source_of_the_type() {
    let land = chosen_type_land(REALMS);
    assert!(land.changeling && land.kindred_sorcery);
    assert!(land.sliver_ability && land.sliver_artifact_ability);
    assert!(!land.bear && !land.bear_ability);
}

const MULTIPLE_CHOICE: &str = "If X is 1, scry 1, then draw a card.\nIf X is 2, you may choose a player. They return a creature they control to its owner's hand.\nIf X is 3, create a 4/4 blue and red Elemental creature token.\nIf X is 4 or more, do all of the above.";

/// (cards drawn, P1's creatures returned, Elementals) for one value of X.
fn multiple_choice(x: u32, choose_player: bool) -> (usize, usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..6 {
        scenario.add_basic_land(P0, ManaColor::Blue);
    }
    scenario.with_library_top(P0, &["Top", "Second", "Third"]);
    let bears = [
        scenario.add_creature(P1, "Bear", 2, 2).id(),
        scenario.add_creature(P1, "Other Bear", 2, 2).id(),
    ];
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Multiple Choice", false, MULTIPLE_CHOICE)
        .with_mana_cost(cost(vec![ManaCostShard::X, ManaCostShard::Blue]))
        .id();
    let mut runner = scenario.build();
    assert!(cast(&mut runner, spell));
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseXValue { .. } => {
                runner.act(GameAction::ChooseX { value: x }).expect("X");
            }
            WaitingFor::ScryChoice { cards, .. } => {
                runner
                    .act(GameAction::SelectCards { cards })
                    .expect("keep on top");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect {
                        accept: choose_player,
                    })
                    .expect("may");
            }
            WaitingFor::NamedChoice { player, .. } => {
                assert_eq!(player, P0, "the caster chooses the player");
                runner
                    .act(GameAction::ChooseOption { choice: "1".into() })
                    .expect("P1 is chosen");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(player, P1, "\"they return\": the chosen player picks");
                assert_eq!(cards.len(), 2);
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![cards[0]],
                    })
                    .expect("one creature");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    assert!(state.stack.is_empty());
    (
        state.players[0].hand.len(),
        bears
            .iter()
            .filter(|id| state.objects[*id].zone == Zone::Hand)
            .count(),
        tokens_named(&runner, "Elemental"),
    )
}

/// Multiple Choice (relato 52abec23): the spell did nothing. CR 107.3a + CR 608.2c.
#[test]
fn multiple_choice_follows_the_line_for_the_chosen_x() {
    assert_eq!(multiple_choice(0, true), (0, 0, 0));
    assert_eq!(multiple_choice(1, true), (1, 0, 0));
    assert_eq!(multiple_choice(2, true), (0, 1, 0));
    assert_eq!(multiple_choice(3, true), (0, 0, 1));
}

#[test]
fn multiple_choice_with_four_or_more_does_all_of_the_above() {
    assert_eq!(multiple_choice(4, true), (1, 1, 1));
    assert_eq!(multiple_choice(5, true), (1, 1, 1));
    assert_eq!(multiple_choice(4, false), (1, 0, 1), "no player chosen");
}

const LEORI: &str = "Flying, vigilance\nWhenever Leori deals combat damage to a player, choose a planeswalker type. Until end of turn, whenever you activate an ability of a planeswalker of that type, copy that ability. You may choose new targets for the copies.";

/// Life gained by activating a Jace and a Teferi ("+1: You gain 1 life." each) after
/// Leori connects and `chosen` is the answer.
fn leori(chosen: &str) -> (i32, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let leori = scenario
        .add_creature_from_oracle(P0, "Leori, Sparktouched Hunter", 3, 3, LEORI)
        .id();
    let jace = scenario
        .add_planeswalker_from_oracle(P0, "Jace", "Jace", 4, "[+1]: You gain 1 life.")
        .id();
    let teferi = scenario
        .add_planeswalker_from_oracle(P0, "Teferi", "Teferi", 4, "[+1]: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(leori, AttackTarget::Player(P1))])
        .expect("Leori attacks");
    let mut asked = 0;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                assert_eq!(player, P0);
                assert!(options.iter().any(|o| o == "Jace"));
                assert!(!options.iter().any(|o| o == "Goblin"));
                asked += 1;
                runner
                    .act(GameAction::ChooseOption {
                        choice: chosen.into(),
                    })
                    .expect("the type is accepted");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { .. }
                if runner.state().phase == Phase::PostCombatMain
                    && runner.state().stack.is_empty() =>
            {
                break;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(asked, 1, "the damage asks for a planeswalker type");
    let mut gained = Vec::new();
    for walker in [jace, teferi] {
        let life = runner.life(P0);
        runner
            .act(GameAction::ActivateAbility {
                source_id: walker,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("the loyalty ability is activated");
        settle(&mut runner);
        gained.push(runner.life(P0) - life);
    }
    (gained[0], gained[1])
}

/// Leori, Sparktouched Hunter (relato da39f83f): the trigger did nothing.
/// CR 205.3j + CR 603.7c: abilities of planeswalkers of the chosen type are copied.
#[test]
fn leori_copies_abilities_of_the_chosen_planeswalker_type() {
    assert_eq!(leori("Jace"), (2, 1));
    assert_eq!(leori("Teferi"), (1, 2));
}

/// The copy may get a new target (CR 707.10c), and the original keeps its own.
#[test]
fn leori_offers_new_targets_for_the_copy() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let leori = scenario
        .add_creature_from_oracle(P0, "Leori, Sparktouched Hunter", 3, 3, LEORI)
        .id();
    let foes = [
        scenario.add_creature(P1, "Foe", 2, 2).id(),
        scenario.add_creature(P1, "Other Foe", 2, 2).id(),
    ];
    let jace = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Jace",
            "Jace",
            4,
            "[-1]: Return target creature to its owner's hand.",
        )
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(leori, AttackTarget::Player(P1))])
        .expect("Leori attacks");
    let mut activated = false;
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { .. } => {
                runner
                    .act(GameAction::ChooseOption {
                        choice: "Jace".into(),
                    })
                    .expect("the type is accepted");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(foes[0])),
                    })
                    .expect("the original's target");
            }
            WaitingFor::CopyRetarget { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(foes[1])),
                    })
                    .expect("the copy's new target");
            }
            WaitingFor::Priority { .. }
                if runner.state().phase == Phase::PostCombatMain
                    && runner.state().stack.is_empty() =>
            {
                if activated {
                    break;
                }
                activated = true;
                runner
                    .act(GameAction::ActivateAbility {
                        source_id: jace,
                        ability_index: 0,
                        payment_mode: CastPaymentMode::Auto,
                    })
                    .expect("the loyalty ability is activated");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    for foe in foes {
        assert_eq!(runner.state().objects[&foe].zone, Zone::Hand);
    }
}
