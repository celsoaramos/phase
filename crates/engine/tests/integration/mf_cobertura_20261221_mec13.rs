//! Cobertura (MEC, bloco mec13): cartas da fila jogadas pelo motor.

use engine::game::effects::attach::attach_to_player;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetFilter;
use engine::types::game_state::WaitingFor;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const CURSE_OF_SHAKEN_FAITH: &str = "Enchant player\nWhenever enchanted player casts a spell other than the first spell they cast each turn or copies a spell, this Aura deals 2 damage to them.";

/// P0's Curse of Shaken Faith enchants P1. On P1's turn P1 casts Shock at P0
/// and, when `copy_it`, holds priority and casts a copy spell on it. Returns
/// the life P1 lost to the Curse (Shock hits P0, never P1).
fn shaken_faith_damage(copy_it: bool) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let curse = sc
        .add_enchantment_from_oracle(P0, "Curse of Shaken Faith", CURSE_OF_SHAKEN_FAITH)
        .with_subtypes(vec!["Aura", "Curse"])
        .with_keyword(Keyword::Enchant(TargetFilter::Player))
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let echo = sc
        .add_spell_to_hand_from_oracle(
            P1,
            "Echo Spell",
            true,
            "Copy target instant or sorcery spell.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    attach_to_player(runner.state_mut(), curse, P1);
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let before = runner.life(P1);
    if copy_it {
        runner.cast(shock).target_player(P0).commit();
        runner.cast(echo).target_object(shock).resolve();
    } else {
        runner.cast(shock).target_player(P0).resolve();
    }
    before - runner.life(P1)
}

/// Control: Shock is P1's first spell this turn, so the Curse does nothing.
#[test]
fn curse_of_shaken_faith_ignores_the_first_spell() {
    assert_eq!(shaken_faith_damage(false), 0);
}

/// CR 603.2 + CR 707.10: the copy spell is P1's second spell (2 damage) and it
/// copies Shock (2 more damage, a copy isn't cast but the copy branch fires).
#[test]
fn curse_of_shaken_faith_punishes_the_second_spell_and_the_copy() {
    assert_eq!(shaken_faith_damage(true), 4);
}
