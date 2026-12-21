//! Cobertura (MEC, bloco mec17): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Cast `spell` (P0, free) choosing exactly `targets`, then answer every prompt
/// with its first legal answer until the stack is empty.
fn cast_with_targets(runner: &mut GameRunner, spell: ObjectId, targets: &[ObjectId]) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    for _ in 0..40 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: targets.iter().copied().map(TargetRef::Object).collect(),
            },
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
}

const BLOW_YOUR_HOUSE_DOWN: &str =
    "Up to three target creatures can't block this turn. Destroy any of them that are Walls.";

/// Where Blow Your House Down left P1's targeted Wall, targeted bear and
/// untargeted Wall.
#[derive(Debug, PartialEq, Eq)]
struct HouseOutcome {
    targeted_wall: Zone,
    bear: Zone,
    other_wall: Zone,
    bear_can_block: bool,
    other_wall_can_block: bool,
}

/// P0 casts Blow Your House Down at the creatures `pick` names.
fn blow_your_house_down(pick: fn(ObjectId, ObjectId) -> Vec<ObjectId>) -> HouseOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let wall = sc
        .add_creature(P1, "Stone Wall", 0, 8)
        .with_subtypes(vec!["Wall"])
        .id();
    let bear = sc.add_creature(P1, "Bear", 2, 2).id();
    let other_wall = sc
        .add_creature(P1, "Brick Wall", 0, 6)
        .with_subtypes(vec!["Wall"])
        .id();
    let raider = sc.add_creature(P0, "Raider", 2, 2).id();
    let spell = sc
        .add_spell_to_hand(P0, "Blow Your House Down", false)
        .from_oracle_text(BLOW_YOUR_HOUSE_DOWN)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    cast_with_targets(&mut runner, spell, &pick(wall, bear));
    let state = runner.state();
    HouseOutcome {
        targeted_wall: state.objects[&wall].zone,
        bear: state.objects[&bear].zone,
        other_wall: state.objects[&other_wall].zone,
        bear_can_block: engine::game::combat::can_block_pair(state, bear, raider),
        other_wall_can_block: engine::game::combat::can_block_pair(state, other_wall, raider),
    }
}

/// CR 608.2c + CR 701.8a: "Up to three target creatures can't block this
/// turn. Destroy any of them that are Walls." Only the targeted Wall is
/// destroyed; the targeted non-Wall stays but can't block, and the untargeted
/// Wall stays able to block.
#[test]
fn blow_your_house_down_plays() {
    assert_eq!(
        blow_your_house_down(|wall, bear| vec![wall, bear]),
        HouseOutcome {
            targeted_wall: Zone::Graveyard,
            bear: Zone::Battlefield,
            other_wall: Zone::Battlefield,
            bear_can_block: false,
            other_wall_can_block: true,
        }
    );
    // Control: with only the bear targeted, no Wall is destroyed.
    assert_eq!(
        blow_your_house_down(|_, bear| vec![bear]),
        HouseOutcome {
            targeted_wall: Zone::Battlefield,
            bear: Zone::Battlefield,
            other_wall: Zone::Battlefield,
            bear_can_block: false,
            other_wall_can_block: true,
        }
    );
}
