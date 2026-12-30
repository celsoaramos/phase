//! Cobertura, faixa A (jog9): engine tests that play each fixed card, with a
//! control case.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;

// ---------------------------------------------------------------------------
// "You choose … for each player instead" (CR 101.4 + CR 701.21a + CR 608.2c):
// Mythos of Snapdax
// ---------------------------------------------------------------------------

const MYTHOS_OF_SNAPDAX: &str = "Each player chooses an artifact, a creature, an enchantment, and a planeswalker from among the nonland permanents they control, then sacrifices the rest. If {B}{R} was spent to cast this spell, you choose the permanents for each player instead.";

struct MythosResult {
    /// (chooser, player whose permanents are chosen) for each prompt.
    prompts: Vec<(
        engine::types::player::PlayerId,
        engine::types::player::PlayerId,
    )>,
    kept: [bool; 4],
}

/// Each player controls two creatures. P0 casts Mythos of Snapdax with the
/// given mana; whoever is asked keeps the first creature listed for that
/// player.
fn mythos_of_snapdax(mana: [engine::types::mana::ManaType; 4]) -> MythosResult {
    use engine::types::mana::{ManaCost, ManaCostShard, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["P0 Top A", "P0 Top B"]);
    scenario.with_library_top(P1, &["P1 Top A", "P1 Top B"]);
    let mythos = scenario
        .add_spell_to_hand_from_oracle(P0, "Mythos of Snapdax", false, MYTHOS_OF_SNAPDAX)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 2,
        })
        .id();
    let p0_keep = scenario.add_creature(P0, "P0 Keep", 2, 2).id();
    let p0_lose = scenario.add_creature(P0, "P0 Lose", 2, 2).id();
    let p1_keep = scenario.add_creature(P1, "P1 Keep", 2, 2).id();
    let p1_lose = scenario.add_creature(P1, "P1 Lose", 2, 2).id();
    let mut runner = scenario.build();
    {
        let pool = &mut runner
            .state_mut()
            .players
            .iter_mut()
            .find(|p| p.id == P0)
            .unwrap()
            .mana_pool;
        for mana_type in mana {
            pool.add(ManaUnit::new(mana_type, ObjectId(0), false, vec![]));
        }
    }
    runner.cast(mythos).resolve();
    let mut prompts = Vec::new();
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::CategoryChoice {
                player,
                target_player,
                eligible_per_category,
                ..
            } => {
                prompts.push((player, target_player));
                let keep = if target_player == P0 {
                    p0_keep
                } else {
                    p1_keep
                };
                let choices = eligible_per_category
                    .iter()
                    .map(|eligible| eligible.contains(&keep).then_some(keep))
                    .collect();
                runner
                    .act(GameAction::SelectCategoryPermanents { choices })
                    .expect("keep one creature");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.resolve_top();
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    let alive = |id: ObjectId| {
        state
            .objects
            .get(&id)
            .is_some_and(|o| o.zone == engine::types::zones::Zone::Battlefield)
    };
    MythosResult {
        prompts,
        kept: [
            alive(p0_keep),
            alive(p0_lose),
            alive(p1_keep),
            alive(p1_lose),
        ],
    }
}

#[test]
fn mythos_of_snapdax_with_black_and_red_lets_the_caster_choose_for_everyone() {
    use engine::types::mana::ManaType;
    let result = mythos_of_snapdax([
        ManaType::White,
        ManaType::White,
        ManaType::Black,
        ManaType::Red,
    ]);
    assert_eq!(result.prompts, vec![(P0, P0), (P0, P1)]);
    assert_eq!(result.kept, [true, false, true, false]);
}

#[test]
fn mythos_of_snapdax_without_black_and_red_lets_each_player_choose() {
    use engine::types::mana::ManaType;
    let result = mythos_of_snapdax([
        ManaType::White,
        ManaType::White,
        ManaType::Black,
        ManaType::Colorless,
    ]);
    assert_eq!(result.prompts, vec![(P0, P0), (P1, P1)]);
    assert_eq!(result.kept, [true, false, true, false]);
}

// ---------------------------------------------------------------------------
// Per-creature count of its creature types, with a ceiling (CR 205.3m +
// CR 613.4c + CR 702.73a): Diligent Zookeeper
// ---------------------------------------------------------------------------

const DILIGENT_ZOOKEEPER: &str = "Each non-Human creature you control gets +1/+1 for each of its creature types, to a maximum of 10.";

#[test]
fn diligent_zookeeper_counts_each_creatures_own_types_up_to_ten() {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let keeper = scenario
        .add_creature_from_oracle(P0, "Diligent Zookeeper", 4, 4, DILIGENT_ZOOKEEPER)
        .with_subtypes(vec!["Human", "Citizen", "Ally"])
        .id();
    let elf_warrior = scenario
        .add_creature(P0, "Elf Warrior", 1, 1)
        .with_subtypes(vec!["Elf", "Warrior"])
        .id();
    let changeling = scenario
        .add_creature(P0, "Shapeshifter", 1, 1)
        .with_keyword(Keyword::Changeling)
        .id();
    let hybrid = scenario
        .add_creature(P0, "Many-Typed Hybrid", 1, 1)
        .with_subtypes(vec![
            "Ally",
            "Citizen",
            "Druid",
            "Elf",
            "Goblin",
            "Merfolk",
            "Shapeshifter",
            "Soldier",
            "Spirit",
            "Warrior",
            "Zombie",
        ])
        .id();
    let human_soldier = scenario
        .add_creature(P0, "Human Soldier", 1, 1)
        .with_subtypes(vec!["Human", "Soldier"])
        .id();
    let opposing_elf = scenario
        .add_creature(P1, "Opposing Elf", 1, 1)
        .with_subtypes(vec!["Elf", "Druid"])
        .id();
    let mut runner = scenario.build();
    // Twelve creature types exist in this game, more than the ceiling.
    runner.state_mut().all_creature_types = [
        "Ally",
        "Citizen",
        "Druid",
        "Elf",
        "Goblin",
        "Human",
        "Merfolk",
        "Shapeshifter",
        "Soldier",
        "Spirit",
        "Warrior",
        "Zombie",
    ]
    .iter()
    .map(|t| t.to_string())
    .collect();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let state = runner.state();
    let pt = |id: ObjectId| (state.objects[&id].power, state.objects[&id].toughness);
    // Two creature types: +2/+2.
    assert_eq!(pt(elf_warrior), (Some(3), Some(3)));
    // Eleven creature types: capped at +10/+10.
    assert_eq!(pt(hybrid), (Some(11), Some(11)));
    // A changeling has every creature type, Human among them (CR 702.73a), so
    // the non-Human anthem skips it.
    assert_eq!(pt(changeling), (Some(1), Some(1)));
    // Humans, the Zookeeper included, and the opponent's creature are unchanged.
    assert_eq!(pt(human_soldier), (Some(1), Some(1)));
    assert_eq!(pt(keeper), (Some(4), Some(4)));
    assert_eq!(pt(opposing_elf), (Some(1), Some(1)));
}
