//! CR 707.10 + CR 707.10c: Meletis Charlatan — "{2}{U}, {T}: The controller
//! of target instant or sorcery spell copies it. That player may choose new
//! targets for the copy." The spell's controller, not the activator, puts the
//! copy onto the stack and picks its new target.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::{AbilityKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const CHARLATAN: &str = "{2}{U}, {T}: The controller of target instant or sorcery spell copies it. That player may choose new targets for the copy.";
const DRAIN: &str = "Target player loses 2 life.";

/// Three players. `caster` casts "Drain" at P2; P0 then activates the
/// Charlatan at it, and the copy is retargeted at `new_target`. Returns the
/// runner and the player asked to choose the copy's target.
fn charlatan(caster: PlayerId, new_target: PlayerId) -> (GameRunner, Option<PlayerId>) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let mage = sc
        .add_creature_from_oracle(P0, "Meletis Charlatan", 2, 3, CHARLATAN)
        .id();
    let drain = sc
        .add_spell_to_hand_from_oracle(caster, "Drain", true, DRAIN)
        .with_mana_cost(ManaCost::zero())
        .id();
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    if caster != P0 {
        runner.state_mut().priority_player = caster;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: caster };
    }
    runner.cast(drain).target_players(&[P2]).commit();
    // Hand priority to P0 with Drain on the stack.
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::Priority { player } if player == P0
    ) {
        runner.act(GameAction::PassPriority).expect("pass to P0");
    }
    let index = runner.state().objects[&mage]
        .abilities
        .iter()
        .position(|a| matches!(a.kind, AbilityKind::Activated))
        .expect("Meletis Charlatan has an activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: mage,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate");
    let mut retargeter = None;
    for _ in 0..40 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(drain)),
                    })
                    .expect("target Drain");
            }
            WaitingFor::ManaPayment { .. } | WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("choose new targets for the copy");
            }
            WaitingFor::CopyRetarget { player, .. } => {
                retargeter = Some(player);
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(new_target)),
                    })
                    .expect("retarget the copy");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "everything resolved");
    (runner, retargeter)
}

/// P1's spell: P1 copies it and aims the copy at P0; P2 still loses 2.
#[test]
fn charlatan_lets_the_spells_controller_copy_and_retarget() {
    let (runner, retargeter) = charlatan(P1, P0);
    assert_eq!(
        retargeter,
        Some(P1),
        "the spell's controller chooses new targets"
    );
    assert_eq!(runner.life(P0), 18, "the copy hits the activator");
    assert_eq!(runner.life(P2), 18);
    assert_eq!(runner.life(P1), 20);
}

/// Control: the activator's own spell is copied by the activator.
#[test]
fn charlatan_at_your_own_spell_copies_it_yourself() {
    let (runner, retargeter) = charlatan(P0, P1);
    assert_eq!(retargeter, Some(P0));
    assert_eq!(runner.life(P1), 18);
    assert_eq!(runner.life(P2), 18);
    assert_eq!(runner.life(P0), 20);
}
