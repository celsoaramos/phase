//! MagicFinder coverage, lane C (mec56): cards from the marcadas-C triage
//! played through the engine with their real Oracle text, each beside a
//! control case, on a three-player table.

use engine::game::scenario::{GameRunner, GameScenario, P0};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Elsha of the Infinite
// ---------------------------------------------------------------------------

const ELSHA_OF_THE_INFINITE: &str = "Prowess (Whenever you cast a noncreature spell, this creature gets +1/+1 until end of turn.)\nYou may look at the top card of your library any time.\nYou may cast noncreature spells from the top of your library. If you cast a spell this way, you may cast it as though it had flash.";

const GAIN_THREE: &str = "You gain 3 life.";

fn blue() -> ManaCost {
    ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 0,
    }
}

/// Three players; P0 controls Elsha in a beginning-of-combat step, outside
/// sorcery timing. `top_is_creature` puts a creature card on top of P0's
/// library instead of the sorcery; a second copy of the sorcery waits in hand.
fn elsha_board(top_is_creature: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 56);
    s.at_phase(Phase::BeginCombat);
    s.add_creature_from_oracle(P0, "Elsha of the Infinite", 3, 3, ELSHA_OF_THE_INFINITE);
    s.add_land_to_library_top(P0, "Deep Land");
    let top = if top_is_creature {
        s.add_creature_to_library_top(P0, "Top Bear", 2, 2)
            .with_mana_cost(blue())
            .id()
    } else {
        let mut top = s.add_spell_to_library_top(P0, "Top Sorcery", false);
        top.from_oracle_text(GAIN_THREE).with_mana_cost(blue());
        top.id()
    };
    let in_hand = s
        .add_spell_to_hand_from_oracle(P0, "Hand Sorcery", false, GAIN_THREE)
        .with_mana_cost(blue())
        .id();
    s.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    let runner = s.build();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
        "{:?}",
        runner.state().waiting_for
    );
    (runner, top, in_hand)
}

fn cast(runner: &mut GameRunner, object_id: ObjectId) -> Result<(), String> {
    let card_id = runner.state().objects[&object_id].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|error| format!("{error:?}"))
}

fn resolve(runner: &mut GameRunner) {
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the stack never emptied: {:?}", runner.state().stack);
}

/// The sorcery on top of the library is cast outside sorcery timing (as
/// though it had flash) and resolves.
#[test]
fn elsha_casts_a_sorcery_from_the_top_as_though_it_had_flash() {
    let (mut runner, top, _) = elsha_board(false);
    let life = runner.state().players[0].life;
    cast(&mut runner, top).expect("Elsha lets the top sorcery be cast at instant speed");
    resolve(&mut runner);
    assert_eq!(runner.state().players[0].life, life + 3);
    assert_ne!(runner.state().objects[&top].zone, Zone::Library);
}

/// The flash permission covers only spells cast "this way": the same
/// sorcery in hand still waits for sorcery timing, and a creature card on
/// top is not a noncreature spell at all.
#[test]
fn elsha_flash_does_not_reach_the_hand_or_creature_cards() {
    let (mut runner, _, in_hand) = elsha_board(false);
    assert!(
        cast(&mut runner, in_hand).is_err(),
        "the hand sorcery has no flash"
    );
    assert_eq!(runner.state().objects[&in_hand].zone, Zone::Hand);

    let (mut runner, top_bear, _) = elsha_board(true);
    assert!(
        cast(&mut runner, top_bear).is_err(),
        "creatures are not covered"
    );
    assert_eq!(runner.state().objects[&top_bear].zone, Zone::Library);
}
