//! Relatos da mesa de 30/11/2026 (rodada das 11h).
//!
//! Spell Swindle: "Counter target spell. Create X Treasure tokens, where X is
//! that spell's mana value." Field report: the opponent's four-mana spell was
//! countered and no Treasure was created.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SPELL_SWINDLE: &str = "Counter target spell. Create X Treasure tokens, where X is that spell's mana value. (They're artifacts with \"{T}, Sacrifice this token: Add one mana of any color.\")";

fn cast(runner: &mut GameRunner, object_id: ObjectId) {
    let card_id = runner.state().objects[&object_id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .unwrap_or_else(|err| panic!("cast {object_id:?}: {err:?}"));
}

fn treasures_of(runner: &GameRunner, player: engine::types::player::PlayerId) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[id];
            obj.controller == player && obj.name == "Treasure"
        })
        .count()
}

/// CR 701.6a + CR 608.2h: the countered spell's mana value is read from its
/// last known information — the spell is already in the graveyard when the
/// Treasure instruction resolves.
#[test]
fn spell_swindle_creates_treasures_equal_to_countered_spells_mana_value() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        scenario.add_basic_land(P0, ManaColor::Red);
    }
    for _ in 0..5 {
        scenario.add_basic_land(P1, ManaColor::Blue);
    }
    let bear = scenario
        .add_creature_to_hand(P0, "Four Drop", 4, 4)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Red],
        })
        .id();
    let swindle = scenario
        .add_spell_to_hand_from_oracle(P1, "Spell Swindle", true, SPELL_SWINDLE)
        .with_mana_cost(ManaCost::Cost {
            generic: 3,
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
        })
        .id();
    let mut runner = scenario.build();

    cast(&mut runner, bear);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Stack);
    runner.act(GameAction::PassPriority).expect("P0 passes");
    cast(&mut runner, swindle);
    for _ in 0..32 {
        if runner.state().stack.is_empty() {
            break;
        }
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected wait: {other:?}"),
        }
    }
    assert_eq!(runner.state().objects[&bear].zone, Zone::Graveyard);
    assert_eq!(
        treasures_of(&runner, P1),
        4,
        "Spell Swindle countered a mana value 4 spell: 4 Treasures"
    );
}
