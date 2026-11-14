//! Cartas que a varredura dos decks do MagicFinder (10/12/2026) marcava como
//! "o motor não joga por inteiro".
//!
//! - **Corrompido** (Skrelv's Hive e o ciclo de Phyrexia: All Will Be One):
//!   "As long as an opponent has three or more poison counters, …" é lido na
//!   passada de camadas, e o veneno não marcava as camadas como sujas — o efeito
//!   só ligava quando outra coisa mexia nelas.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;

const CORRUPTED_LIFELINK: &str =
    "As long as an opponent has three or more poison counters, creatures you control have lifelink.";

const POISON_EACH_OPPONENT: &str = "{0}: Each opponent gets three poison counters.";

#[test]
fn corrupted_static_turns_on_as_soon_as_the_opponent_reaches_three_poison() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Skrelv's Hive Stand-in", 0, 1, CORRUPTED_LIFELINK);
    let bear = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let poisoner = scenario
        .add_creature_from_oracle(P0, "Poisoner", 1, 1, POISON_EACH_OPPONENT)
        .id();

    let mut runner = scenario.build();
    assert!(
        !runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "reach guard: no lifelink before the opponent has poison"
    );

    runner.activate(poisoner, 0).resolve();
    assert_eq!(runner.state().players[P1.0 as usize].poison_counters, 3);
    assert!(
        runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "CR 613.1: the corrupted static must apply once the opponent has three poison"
    );
}

const DROWN_IN_THE_LOCH: &str = "Choose one —\n• Counter target spell with mana value less than or equal to the number of cards in its controller's graveyard.\n• Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.";

/// CR 404.1 + CR 202.3: Drown in the Loch's destroy mode reaches only a
/// creature whose mana value fits its controller's graveyard count.
#[test]
fn drown_in_the_loch_reads_the_targets_controllers_graveyard() {
    use engine::game::filter::{matches_target_filter, FilterContext};
    use engine::types::ability::Effect;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drown = scenario
        .add_spell_to_hand_from_oracle(P0, "Drown in the Loch", true, DROWN_IN_THE_LOCH)
        .id();
    let two_drop = scenario
        .add_creature(P1, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let three_drop = scenario
        .add_creature(P1, "Three Drop", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    scenario.add_spell_to_graveyard(P1, "Gone One", true);
    scenario.add_spell_to_graveyard(P1, "Gone Two", true);

    let runner = scenario.build();
    let state = runner.state();
    let target = state.objects[&drown]
        .abilities
        .iter()
        .find_map(|a| match &*a.effect {
            Effect::Destroy { target, .. } => Some(target.clone()),
            _ => None,
        })
        .expect("destroy mode");
    let ctx = FilterContext::from_source(state, drown);
    assert!(matches_target_filter(state, two_drop, &target, &ctx));
    assert!(
        !matches_target_filter(state, three_drop, &target, &ctx),
        "mana value 3 exceeds the two cards in its controller's graveyard"
    );
}
