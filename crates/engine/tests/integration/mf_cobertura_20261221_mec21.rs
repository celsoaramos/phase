//! Cobertura (MEC, bloco mec21): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityTag, Effect};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, ManaChoice, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SORCERER_CLASS: &str = "(Gain the next level as a sorcery to add its ability.)\nWhen this Class enters, draw two cards, then discard two cards.\n{U}{R}: Level 2\nCreatures you control have \"{T}: Add {U} or {R}. Spend this mana only to cast an instant or sorcery spell or to gain a Class level.\"\n{3}{U}{R}: Level 3\nWhenever you cast an instant or sorcery spell, that spell deals damage to each opponent equal to the number of instant and sorcery spells you've cast this turn.";

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

fn pool_size(runner: &GameRunner) -> usize {
    runner.state().players[0].mana_pool.units().count()
}

struct ClassBoard {
    runner: GameRunner,
    class: ObjectId,
    bears: [ObjectId; 2],
    insight: ObjectId,
    wizard: ObjectId,
}

/// Sorcerer Class (level 1) and two creatures on P0's battlefield; an instant
/// ("Quick Insight", {U}) and a creature spell ("Tide Wizard", {U}) in hand.
fn class_board() -> ClassBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E", "Filler F"]);
    let class = {
        let mut builder = sc.add_enchantment_from_oracle(P0, "Sorcerer Class", "");
        builder.with_subtypes(vec!["Class"]);
        builder.from_oracle_text(SORCERER_CLASS);
        builder.id()
    };
    let bears = [
        sc.add_creature(P0, "Bear One", 2, 2).id(),
        sc.add_creature(P0, "Bear Two", 2, 2).id(),
    ];
    let insight = sc
        .add_spell_to_hand(P0, "Quick Insight", true)
        .from_oracle_text("Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let wizard = sc
        .add_creature_to_hand(P0, "Tide Wizard", 1, 1)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&class)
        .unwrap()
        .class_level = Some(1);
    ClassBoard {
        runner,
        class,
        bears,
        insight,
        wizard,
    }
}

fn level_bar(runner: &GameRunner, class: ObjectId, level: u8) -> usize {
    runner.state().objects[&class]
        .abilities
        .iter()
        .position(
            |a| matches!(a.effect.as_ref(), Effect::SetClassLevel { level: l } if *l == level),
        )
        .expect("the Class carries its level bar")
}

fn gain_level(runner: &mut GameRunner, class: ObjectId, level: u8) {
    let index = level_bar(runner, class, level);
    runner.activate(class, index).resolve();
}

/// Tap `creature` for one mana of `color` with the granted ability.
fn tap_for(runner: &mut GameRunner, creature: ObjectId, color: ManaType) {
    let index = runner.state().objects[&creature]
        .abilities
        .iter()
        .position(|a| matches!(a.effect.as_ref(), Effect::Mana { .. }))
        .expect("the Class grants the creature a mana ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: creature,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the creature taps for mana");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::ChooseManaColor { .. }
    ) {
        runner
            .act(GameAction::ChooseManaColor {
                choice: ManaChoice::SingleColor(color),
                count: 1,
            })
            .expect("the color is chosen");
    }
    assert!(
        runner.state().objects[&creature].tapped,
        "the creature tapped"
    );
}

fn cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: Vec::new(),
        payment_mode: Default::default(),
    });
    if cast.is_err() {
        return false;
    }
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    true
}

fn hand_size(runner: &GameRunner) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Hand)
        .count()
}

#[test]
fn sorcerer_class_level_bars_are_class_level_abilities() {
    let ClassBoard { runner, class, .. } = class_board();
    for level in [2, 3] {
        let index = level_bar(&runner, class, level);
        assert_eq!(
            runner.state().objects[&class].abilities[index].ability_tag,
            Some(AbilityTag::ClassLevel),
            "CR 716.2c: Level {level} is gained by a class level ability"
        );
    }
}

#[test]
fn sorcerer_class_creature_mana_casts_an_instant() {
    let ClassBoard {
        mut runner,
        class,
        bears,
        insight,
        ..
    } = class_board();
    give_mana(&mut runner, &[ManaType::Blue, ManaType::Red]);
    gain_level(&mut runner, class, 2);
    assert_eq!(runner.state().objects[&class].class_level, Some(2));
    tap_for(&mut runner, bears[0], ManaType::Blue);
    let before = hand_size(&runner);
    assert!(
        cast(&mut runner, insight),
        "the instant is paid with the mana"
    );
    assert_eq!(
        runner.state().objects[&insight].zone,
        Zone::Graveyard,
        "the instant resolved"
    );
    assert_eq!(hand_size(&runner), before, "cast one card, drew one card");
    assert_eq!(pool_size(&runner), 0, "the creature's mana was spent");
}

#[test]
fn sorcerer_class_creature_mana_gains_the_next_level() {
    let ClassBoard {
        mut runner,
        class,
        bears,
        ..
    } = class_board();
    give_mana(&mut runner, &[ManaType::Blue, ManaType::Red]);
    gain_level(&mut runner, class, 2);
    give_mana(
        &mut runner,
        &[
            ManaType::Colorless,
            ManaType::Colorless,
            ManaType::Colorless,
        ],
    );
    tap_for(&mut runner, bears[0], ManaType::Blue);
    tap_for(&mut runner, bears[1], ManaType::Red);
    gain_level(&mut runner, class, 3);
    assert_eq!(
        runner.state().objects[&class].class_level,
        Some(3),
        "CR 716.2c: the creature mana pays to gain a Class level"
    );
    assert_eq!(pool_size(&runner), 0, "all five mana were spent");
}

#[test]
fn sorcerer_class_creature_mana_cannot_cast_a_creature_spell() {
    let ClassBoard {
        mut runner,
        class,
        bears,
        wizard,
        ..
    } = class_board();
    give_mana(&mut runner, &[ManaType::Blue, ManaType::Red]);
    gain_level(&mut runner, class, 2);
    tap_for(&mut runner, bears[0], ManaType::Blue);
    cast(&mut runner, wizard);
    assert_eq!(
        runner.state().objects[&wizard].zone,
        Zone::Hand,
        "CR 106.6: the restricted mana can't pay for a creature spell"
    );
    assert_eq!(pool_size(&runner), 1, "the mana is still floating");
    // Unrestricted mana casts the same creature spell.
    give_mana(&mut runner, &[ManaType::Blue]);
    assert!(cast(&mut runner, wizard), "plain {{U}} casts the creature");
    assert_eq!(runner.state().objects[&wizard].zone, Zone::Battlefield);
    assert_eq!(pool_size(&runner), 1, "the restricted mana is left over");
}
