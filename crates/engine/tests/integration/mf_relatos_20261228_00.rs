//! Relatos da mesa, rodada de 28/12/2026 00h.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{ReplacementDefinition, TargetFilter, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost};
use engine::types::phase::Phase;
use engine::types::replacements::ReplacementEvent;
use engine::types::zones::Zone;

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the spell is cast");
}

/// Passes priority until the stack is empty or the engine asks something else.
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

fn in_play(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].zone == Zone::Battlefield
}

const CATASTROPHE: &str =
    "Destroy all lands or all creatures. Creatures destroyed this way can't be regenerated.";
const REIGN: &str = "Destroy all green creatures or all white creatures. They can't be regenerated. You lose 2 life for each creature that died this way.";

/// Catastrophe (relato c7a216e2): it destroyed every land without asking.
#[test]
fn catastrophe_asks_for_lands_or_creatures() {
    for (index, lands_die) in [(0, true), (1, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let lands = [P0, P1].map(|player| scenario.add_basic_land(player, ManaColor::White));
        let creatures = [P0, P1].map(|player| {
            scenario
                .add_creature(player, "Bear", 2, 2)
                .with_replacement_definition(
                    ReplacementDefinition::new(ReplacementEvent::Destroy)
                        .valid_card(TargetFilter::SelfRef)
                        .description("Regenerate".to_string())
                        .regeneration_shield(),
                )
                .id()
        });
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Catastrophe", false, CATASTROPHE)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, spell);
        settle(&mut runner);
        assert!(
            matches!(
                runner.state().waiting_for,
                WaitingFor::ChooseOneOfBranch { player, .. } if player == P0
            ),
            "the caster chooses: {:?}",
            runner.state().waiting_for
        );
        runner
            .act(GameAction::ChooseBranch { index })
            .expect("the choice is legal");
        settle(&mut runner);
        for land in lands {
            assert_eq!(in_play(&runner, land), !lands_die);
        }
        for creature in creatures {
            assert_eq!(in_play(&runner, creature), lands_die);
        }
    }
}

/// Reign of Terror: the same choice, and the life loss counts the chosen color only.
#[test]
fn reign_of_terror_counts_the_creatures_of_the_chosen_color() {
    for (index, green_dies, lost) in [(0, true, 4), (1, false, 2)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let green = [P0, P1].map(|player| {
            scenario
                .add_creature(player, "Elf", 1, 1)
                .with_color(vec![ManaColor::Green])
                .id()
        });
        let white = scenario
            .add_creature(P1, "Knight", 2, 2)
            .with_color(vec![ManaColor::White])
            .id();
        let red = scenario
            .add_creature(P1, "Goblin", 1, 1)
            .with_color(vec![ManaColor::Red])
            .id();
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Reign of Terror", false, REIGN)
            .id();
        let mut runner = scenario.build();
        let life = runner.life(P0);
        cast(&mut runner, spell);
        settle(&mut runner);
        runner
            .act(GameAction::ChooseBranch { index })
            .expect("the choice is legal");
        settle(&mut runner);
        for creature in green {
            assert_eq!(in_play(&runner, creature), !green_dies);
        }
        assert_eq!(in_play(&runner, white), green_dies);
        assert!(in_play(&runner, red));
        assert_eq!(runner.life(P0), life - lost);
    }
}

const LIZARD: &str = "Trample\nWhen this creature enters, up to one other target creature loses all abilities and becomes a green Lizard creature with base power and toughness 4/4.";

/// Lizard, Connors's Curse (relato 299b0f99): the effect states no duration, so it
/// outlasts the turn (CR 611.2a).
#[test]
fn lizard_keeps_the_creature_a_lizard_after_the_turn_ends() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["A", "B", "C"]);
    scenario.with_library_top(P1, &["A", "B", "C"]);
    let dragon = scenario
        .add_creature_from_oracle(P1, "Lathliss, Dragon Queen", 6, 6, "Flying")
        .id();
    let lizard = scenario
        .add_creature_to_hand_from_oracle(P0, "Lizard, Connors's Curse", 5, 5, LIZARD)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let check = |runner: &GameRunner, when: &str| {
        let object = &runner.state().objects[&dragon];
        assert_eq!(
            (object.power, object.toughness),
            (Some(4), Some(4)),
            "{when}"
        );
        assert!(!object.keywords.contains(&Keyword::Flying), "{when}");
        assert!(
            object.card_types.subtypes.contains(&"Lizard".to_string()),
            "{when}"
        );
    };
    cast(&mut runner, lizard);
    settle(&mut runner);
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. }
    ) {
        runner
            .act(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(dragon)),
            })
            .expect("the dragon is a legal target");
    }
    settle(&mut runner);
    check(&runner, "as the ability resolves");
    let turn = runner.state().turn_number;
    runner.advance_to_phase(Phase::End);
    for _ in 0..30 {
        if runner.state().turn_number > turn {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert!(runner.state().turn_number > turn, "the next turn began");
    check(&runner, "on the next turn");
}

const OKO: &str = "[\u{2212}6]: Choose a creature type. You get an emblem with \"Creatures you control of the chosen type get +3/+3 and have vigilance and hexproof.\"";

/// Oko, Shadowmoor Scion (relato 702f63c3): the emblem never knew the chosen type.
/// It also has to know it when the last loyalty paid for the ability (CR 114.5).
#[test]
fn okos_emblem_boosts_the_chosen_type() {
    for loyalty in [7, 6] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let oko = scenario
            .add_planeswalker_from_oracle(P0, "Oko, Shadowmoor Scion", "Oko", loyalty, OKO)
            .id();
        let mut creature = |player, subtype| {
            scenario
                .add_creature(player, subtype, 1, 1)
                .with_subtypes(vec![subtype])
                .id()
        };
        let elf = creature(P0, "Elf");
        let goblin = creature(P0, "Goblin");
        let their_elf = creature(P1, "Elf");
        let mut runner = scenario.build();
        runner
            .act(GameAction::ActivateAbility {
                source_id: oko,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("-6 is affordable");
        settle(&mut runner);
        assert!(
            matches!(runner.state().waiting_for, WaitingFor::NamedChoice { .. }),
            "{:?}",
            runner.state().waiting_for
        );
        runner
            .act(GameAction::ChooseOption {
                choice: "Elf".to_string(),
            })
            .expect("Elf is a creature type");
        settle(&mut runner);
        assert_eq!(in_play(&runner, oko), loyalty == 7);
        let power = |id: ObjectId| runner.state().objects[&id].power;
        assert_eq!(power(elf), Some(4), "loyalty {loyalty}");
        assert_eq!(power(goblin), Some(1));
        assert_eq!(power(their_elf), Some(1));
        let keywords = &runner.state().objects[&elf].keywords;
        assert!(keywords.contains(&Keyword::Vigilance) && keywords.contains(&Keyword::Hexproof));
    }
}
