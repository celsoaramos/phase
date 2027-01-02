//! MagicFinder coverage block cel75: Reflecting Mirror — "{X}, {T}: Change the target of
//! target spell with a single target if that target is you. The new target must be a
//! player. X is twice the mana value of that spell." X is defined by the text, so no one
//! chooses it (CR 107.3c); it is twice the mana value of the spell chosen as the target,
//! priced with the total cost once that target is chosen (CR 601.2f).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const MIRROR: &str = "{X}, {T}: Change the target of target spell with a single target if that \
                      target is you. The new target must be a player. X is twice the mana value \
                      of that spell.";
const BOLT: &str = "This spell deals 3 damage to any target.";

struct Table {
    runner: GameRunner,
    bolt: ObjectId,
    mirror: ObjectId,
}

/// Three players. P0 casts a bolt of mana value `bolt_value` at P1, who holds Reflecting
/// Mirror and `mirror_mana` colorless mana, and P0 passes priority to P1.
fn table(bolt_value: u32, mirror_mana: usize) -> Table {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, P2] {
        for index in 0..8 {
            scenario.add_card_to_library_top(player, &format!("Quiet Card {index}"));
        }
    }
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Small Bolt", true, BOLT)
        .with_mana_cost(ManaCost::generic(bolt_value))
        .id();
    let mirror = scenario
        .add_artifact_from_oracle(P1, "Reflecting Mirror", MIRROR)
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, bolt_value as usize);
    give(&mut runner, P1, mirror_mana);
    let card_id = runner.state().objects[&bolt].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts the bolt");
    runner
        .act(GameAction::ChooseTarget {
            target: Some(TargetRef::Player(P1)),
        })
        .expect("aims the bolt at P1");
    runner.act(GameAction::PassPriority).expect("P0 passes");
    Table {
        runner,
        bolt,
        mirror,
    }
}

fn give(runner: &mut GameRunner, player: PlayerId, amount: usize) {
    for _ in 0..amount {
        runner.state_mut().players[usize::from(player.0)]
            .mana_pool
            .add(ManaUnit::new(
                ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            ));
    }
}

fn mana(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[usize::from(player.0)]
        .mana_pool
        .units()
        .count()
}

fn offered(t: &Table) -> bool {
    engine::ai_support::legal_actions(t.runner.state())
        .iter()
        .any(|action| {
            matches!(
                action,
                GameAction::ActivateAbility { source_id, .. } if *source_id == t.mirror
            )
        })
}

/// Activates the Mirror at the bolt. Returns whether the activation reached the stack, and
/// panics if anyone is asked to choose X.
fn reflect(t: &mut Table) -> bool {
    if t.runner
        .act(GameAction::ActivateAbility {
            source_id: t.mirror,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err()
    {
        return false;
    }
    for _ in 0..8 {
        match &t.runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => panic!("X is defined by the text, not chosen"),
            WaitingFor::TargetSelection { .. } => {
                if t.runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(t.bolt)),
                    })
                    .is_err()
                {
                    return false;
                }
            }
            _ => break,
        }
    }
    t.runner.state().stack.len() == 2
}

/// Passes priority until the stack is empty, sending a retarget to `new_target`.
fn resolve(t: &mut Table, new_target: PlayerId) -> usize {
    let mut retargets = 0;
    for _ in 0..24 {
        if t.runner.state().stack.is_empty()
            && matches!(t.runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match &t.runner.state().waiting_for {
            WaitingFor::RetargetChoice { .. } => {
                retargets += 1;
                GameAction::RetargetSpell {
                    new_targets: vec![Some(TargetRef::Player(new_target))],
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        t.runner.act(action).expect("legal");
    }
    retargets
}

/// CR 107.3c + CR 601.2f: a mana value 2 spell costs exactly {4}; no one chooses X, and the
/// spell goes to the new player.
#[test]
fn reflecting_mirror_costs_twice_the_targets_mana_value() {
    let mut t = table(2, 5);
    assert!(
        offered(&t),
        "the Mirror's ability is a legal action for its controller"
    );
    assert!(reflect(&mut t), "the Mirror's ability is on the stack");
    assert_eq!(
        mana(&t.runner, P1),
        1,
        "X is 4: twice the bolt's mana value"
    );
    assert!(t.runner.state().objects[&t.mirror].tapped);
    assert_eq!(resolve(&mut t, P2), 1);
    assert_eq!((t.runner.life(P1), t.runner.life(P2)), (20, 17));
}

/// CR 601.2f + CR 601.2h: a mana value 3 spell costs {6}; with five mana the cost can't be
/// paid, so the Mirror isn't activated and the bolt still hits P1.
#[test]
fn reflecting_mirror_cannot_reach_a_spell_it_cannot_pay_for() {
    let mut t = table(3, 5);
    assert!(!offered(&t), "no legal action pays six with five");
    assert!(!reflect(&mut t), "six mana is needed");
    assert!(!t.runner.state().objects[&t.mirror].tapped);
    assert_eq!(mana(&t.runner, P1), 5);
    assert_eq!(resolve(&mut t, P2), 0);
    assert_eq!((t.runner.life(P1), t.runner.life(P2)), (17, 20));
}
