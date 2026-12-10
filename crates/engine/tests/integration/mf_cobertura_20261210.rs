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
