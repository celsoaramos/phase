//! Relatos da mesa de 12/12/2026, rodada das 14h (MagicFinder).

use engine::game::casting::effective_spell_cost;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::parser::oracle_static::parse_static_line;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::statics::StaticMode;
use engine::types::zones::Zone;

const FORTUNE_TELLER_L3: &str =
    "Spells you cast from anywhere other than your hand cost {2} less to cast.";

/// Fortune Teller's Talent, level 3 (relato e08ea079): "Spells you cast from anywhere
/// other than your hand cost {2} less to cast." The zone clause was dropped and the
/// reduction applied to every spell, hand included. CR 601.2a + 601.2f: only a spell
/// cast from another zone is cheaper.
#[test]
fn fortune_tellers_talent_reduction_skips_spells_cast_from_hand() {
    let def = parse_static_line(FORTUNE_TELLER_L3).expect("static parses");
    let StaticMode::ModifyCost { spell_filter, .. } = &def.mode else {
        panic!("expected ModifyCost, got {:?}", def.mode);
    };
    // Fork: v0.145 reads the zone clause itself (as "not in your hand"); the
    // cost checks below are what the report needs.
    assert!(
        format!("{spell_filter:?}").contains("Hand"),
        "the reduction names the hand it excludes: {spell_filter:?}"
    );

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature(P0, "Talent Holder", 0, 1)
        .with_static_definition(def.clone());
    let in_hand = {
        let mut b =
            scenario.add_spell_to_hand_from_oracle(P0, "Hand Spell", false, "Draw two cards.");
        b.with_mana_cost(ManaCost::generic(4));
        b.id()
    };
    let in_graveyard = {
        let mut b = scenario.add_spell_to_graveyard(P0, "Graveyard Spell", false);
        b.from_oracle_text("Draw two cards.\nFlashback {4}");
        b.with_mana_cost(ManaCost::generic(4));
        b.id()
    };
    let runner = scenario.build();
    assert_eq!(runner.state().objects[&in_graveyard].zone, Zone::Graveyard);

    let hand_cost = effective_spell_cost(runner.state(), P0, in_hand).expect("hand spell castable");
    assert_eq!(
        hand_cost.mana_value(),
        4,
        "a spell cast from the hand keeps its cost: {hand_cost:?}"
    );
    let gy_cost =
        effective_spell_cost(runner.state(), P0, in_graveyard).expect("flashback spell castable");
    assert_eq!(
        gy_cost.mana_value(),
        2,
        "a spell cast from the graveyard costs {{2}} less: {gy_cost:?}"
    );
}

const SMUGGLERS_SHARE: &str = "At the beginning of each end step, draw a card for each opponent who drew two or more cards this turn, then create a Treasure token for each opponent who had two or more lands enter the battlefield under their control this turn.";

fn share_draws_with_opponent_draws(opp_drawn: u32) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.add_enchantment_from_oracle(P1, "Smuggler's Share", SMUGGLERS_SHARE);
    for i in 0..4 {
        scenario.add_card_to_library_top(P1, &format!("P1 Card {i}"));
        scenario.add_card_to_library_top(P0, &format!("P0 Card {i}"));
    }
    let mut runner = scenario.build();
    runner.state_mut().players[0].cards_drawn_this_turn = opp_drawn;
    runner.state_mut().players[1].cards_drawn_this_turn = 3;
    let before = runner.state().players[1].hand.len();
    runner.advance_to_end_step();
    runner.advance_until_stack_empty();
    runner.state().players[1].hand.len() - before
}

/// Smuggler's Share (relato 5bf331b9): "draw a card for each opponent who drew two or
/// more cards this turn". An opponent who drew one card does not count; the
/// controller's own draws never count.
#[test]
fn smugglers_share_draws_only_for_opponents_with_two_draws() {
    assert_eq!(
        share_draws_with_opponent_draws(1),
        0,
        "the opponent drew one card: Smuggler's Share draws nothing"
    );
    assert_eq!(
        share_draws_with_opponent_draws(2),
        1,
        "the opponent drew two cards: Smuggler's Share draws one"
    );
}
