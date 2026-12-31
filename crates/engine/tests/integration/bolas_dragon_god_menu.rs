//! Relato 6a8fd7bf (31/12/2026): Nicol Bolas, Dragon-God com Jace Beleren, Commodore Guff,
//! Nicol Bolas, God-Pharaoh e a Ichormoon Gauntlet em campo.

use engine::ai_support::legal_actions;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::AbilityCost;
use engine::types::actions::GameAction;
use engine::types::phase::Phase;

const DRAGON_GOD: &str = "Nicol Bolas has all loyalty abilities of all other planeswalkers on the battlefield.\n[+1]: You draw a card. Each opponent exiles a card from their hand or a permanent they control.\n[\u{2212}3]: Destroy target creature or planeswalker.\n[\u{2212}8]: Each opponent who doesn't control a legendary creature or planeswalker loses the game.";
const GOD_PHARAOH: &str = "[+2]: Target opponent exiles cards from the top of their library until they exile a nonland card. Until end of turn, you may cast that card without paying its mana cost.\n[+1]: Each opponent exiles two cards from their hand.\n[\u{2212}4]: Nicol Bolas deals 7 damage to target opponent, creature an opponent controls, or planeswalker an opponent controls.\n[\u{2212}12]: Exile each nonland permanent your opponents control.";
const JACE: &str = "[+2]: Each player draws a card.\n[\u{2212}1]: Target player draws a card.\n[\u{2212}10]: Target player mills twenty cards.";
const GUFF: &str = "At the beginning of your end step, put a loyalty counter on another target planeswalker you control.\n[+1]: Create a 1/1 red Wizard creature token with \"{T}: Add {R}. Spend this mana only to cast a planeswalker spell.\"\n[\u{2212}3]: You draw X cards and Commodore Guff deals X damage to each opponent, where X is the number of planeswalkers you control.\nCommodore Guff can be your commander.";
const GAUNTLET: &str = "Planeswalkers you control have \"[0]: Proliferate\" and \"[\u{2212}12]: Take an extra turn after this one.\"\nWhenever you cast a noncreature spell, choose a counter on target permanent. Put an additional counter of that kind on that permanent.";

/// CR 606.3 + CR 613.1f: every copied ability whose cost Bolas can pay is offered.
#[test]
fn dragon_god_offers_every_payable_copied_loyalty_ability() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    scenario.add_creature(P1, "Bear", 2, 2);
    scenario.add_planeswalker_from_oracle(P0, "Jace Beleren", "Jace", 8, JACE);
    scenario.add_planeswalker_from_oracle(P0, "Commodore Guff", "Guff", 9, GUFF);
    scenario.add_planeswalker_from_oracle(
        P0,
        "Nicol Bolas, God-Pharaoh",
        "Bolas",
        15,
        GOD_PHARAOH,
    );
    let bolas = scenario
        .add_planeswalker_from_oracle(P0, "Nicol Bolas, Dragon-God", "Bolas", 5, DRAGON_GOD)
        .id();
    scenario.add_artifact_from_oracle(P0, "Ichormoon Gauntlet", GAUNTLET);
    let mut runner = scenario.build();
    runner.state_mut().layers_dirty.mark_full();
    evaluate_layers(runner.state_mut());

    let object = &runner.state().objects[&bolas];
    let mut offered: Vec<i32> = legal_actions(runner.state())
        .iter()
        .filter_map(|action| match action {
            GameAction::ActivateAbility {
                source_id,
                ability_index,
                ..
            } if *source_id == bolas => match object.abilities[*ability_index].cost {
                Some(AbilityCost::Loyalty { amount }) => Some(amount),
                _ => None,
            },
            _ => None,
        })
        .collect();
    offered.sort_unstable();
    offered.dedup_by(|a, b| *a == 0 && *b == 0);
    // Own +1 and -3, Jace +2 and -1, Guff +1 and -3, God-Pharaoh +2, +1 and -4, Gauntlet 0.
    assert_eq!(offered, [-4, -3, -3, -1, 0, 1, 1, 1, 2, 2], "{:?}", object.abilities);
}
