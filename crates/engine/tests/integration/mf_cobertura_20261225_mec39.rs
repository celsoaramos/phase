//! Faixa C cobertura (mec39): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn pool(types: &[ManaType]) -> Vec<ManaUnit> {
    types
        .iter()
        .map(|t| ManaUnit::new(*t, ObjectId(0), false, vec![]))
        .collect()
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

// ---------------------------------------------------------------------------
// Tectonic Split
// ---------------------------------------------------------------------------

const TECTONIC_SPLIT: &str = "As an additional cost to cast this spell, sacrifice half the lands you control, rounded up.\nHexproof\nLands you control have \"{T}: Add three mana of any one color.\"";

/// Tectonic Split in hand, `lands` Forests on the battlefield and {4}{G}{G}
/// floating, so the lands are only the sacrifice.
fn tectonic_split_board(lands: usize) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let forests = (0..lands)
        .map(|_| sc.add_basic_land(P0, ManaColor::Green))
        .collect::<Vec<_>>();
    let mut builder = sc.add_creature_to_hand(P0, "Tectonic Split", 0, 0);
    builder
        .as_enchantment()
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 4,
        })
        .from_oracle_text_with_keywords(&["Hexproof"], TECTONIC_SPLIT);
    let split = builder.id();
    sc.with_mana_pool(P0, pool(&[ManaType::Green; 6]));
    (sc.build(), split, forests)
}

fn lands_on_battlefield(runner: &GameRunner, lands: &[ObjectId]) -> usize {
    lands
        .iter()
        .filter(|id| runner.state().objects[id].zone == Zone::Battlefield)
        .count()
}

/// CR 601.2f + CR 601.2h + CR 701.21a: with five lands, half rounded up is
/// three; the caster chooses which three to sacrifice, and the remaining two
/// get "{T}: Add three mana of any one color."
#[test]
fn tectonic_split_sacrifices_half_the_lands_rounded_up() {
    let (mut runner, split, forests) = tectonic_split_board(5);
    cast(&mut runner, split);
    let WaitingFor::PayCost {
        kind: PayCostKind::Sacrifice,
        choices,
        count,
        min_count,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "the additional cost asks which lands to sacrifice: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!((count, min_count), (3, 3), "half of five, rounded up");
    assert_eq!(choices.len(), 5, "any of the five lands may be chosen");
    let sacrificed = vec![forests[0], forests[2], forests[4]];
    runner
        .act(GameAction::SelectCards {
            cards: sacrificed.clone(),
        })
        .expect("three lands pay the cost");
    for land in &sacrificed {
        assert_eq!(runner.state().objects[land].zone, Zone::Graveyard);
    }
    assert_eq!(lands_on_battlefield(&runner, &forests), 2);

    runner.resolve_top();
    assert_eq!(runner.state().objects[&split].zone, Zone::Battlefield);
    let kept = forests[1];
    let abilities = &runner.state().objects[&kept].abilities;
    assert!(
        abilities
            .iter()
            .any(|ability| format!("{ability:?}").contains("AnyOneColor")),
        "a remaining land gains the three-mana ability: {abilities:?}"
    );
}

/// Control: two fewer lands still round up — one land means one sacrifice,
/// and with no land the cost is zero, so the spell is cast with nothing
/// sacrificed.
#[test]
fn tectonic_split_with_one_land_or_none() {
    let (mut runner, split, forests) = tectonic_split_board(1);
    cast(&mut runner, split);
    let WaitingFor::PayCost { count, .. } = runner.state().waiting_for.clone() else {
        panic!("one land still pays: {:?}", runner.state().waiting_for);
    };
    assert_eq!(count, 1, "half of one, rounded up");
    runner
        .act(GameAction::SelectCards {
            cards: vec![forests[0]],
        })
        .expect("the only land pays the cost");
    assert_eq!(runner.state().objects[&forests[0]].zone, Zone::Graveyard);

    let (mut runner, split, _) = tectonic_split_board(0);
    cast(&mut runner, split);
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        "no land: nothing to sacrifice, the spell is cast: {:?}",
        runner.state().waiting_for
    );
    runner.resolve_top();
    assert_eq!(runner.state().objects[&split].zone, Zone::Battlefield);
}
