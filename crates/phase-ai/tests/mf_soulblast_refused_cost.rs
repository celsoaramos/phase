//! Soulblast beside Angel of Jubilation: the robot must not loop on a cast
//! whose cost is refused.
//!
//! Soulblast: "As an additional cost to cast this spell, sacrifice all
//! creatures you control. Soulblast deals damage to any target equal to the
//! total power of the sacrificed creatures." Angel of Jubilation: "Players
//! can't pay life or sacrifice creatures to cast spells or activate
//! abilities."
//!
//! Since the sacrificed total is read from the objects paid in the cost, the
//! spell is announced and its target chosen before the cost is paid
//! (CR 601.2c before CR 601.2h); the payment is then refused (CR 118.3) and
//! the cast is undone, the card back in hand and no mana spent. The robot
//! drives its own decisions here: it may try the cast, but it must not keep
//! trying it, and the board must come back intact.

use engine::game::engine::apply_as_current_for_simulation;
use engine::game::scenario::GameScenario;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use phase_ai::config::AiConfig;
use phase_ai::search::choose_action;
use rand::rngs::SmallRng;
use rand::SeedableRng;

const P0: PlayerId = PlayerId(0);
const MAX_STEPS: usize = 40;

const SOULBLAST: &str = "As an additional cost to cast this spell, sacrifice all creatures you control.\nSoulblast deals damage to any target equal to the total power of the sacrificed creatures.";
const ANGEL_OF_JUBILATION: &str = "Flying\nOther nonblack creatures you control get +1/+1.\nPlayers can't pay life or sacrifice creatures to cast spells or activate abilities.";

#[test]
fn robot_does_not_repeat_a_soulblast_whose_sacrifice_is_refused() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let angel = sc
        .add_creature_from_oracle(P0, "Angel of Jubilation", 3, 3, ANGEL_OF_JUBILATION)
        .id();
    let bear = sc.add_vanilla(P0, 2, 2);
    let lands: Vec<_> = (0..6)
        .map(|_| sc.add_basic_land(P0, ManaColor::Red))
        .collect();
    let soulblast = sc
        .add_spell_to_hand_from_oracle(P0, "Soulblast", true, SOULBLAST)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red; 3],
            generic: 3,
        })
        .id();
    let mut state = sc.build().state().clone();
    state.waiting_for = WaitingFor::Priority { player: P0 };

    let config = AiConfig::default();
    let mut rng = SmallRng::seed_from_u64(7);
    let mut soulblast_casts = 0;
    let mut refusals = 0;
    let mut ended_by_pass = false;
    for _ in 0..MAX_STEPS {
        let Some(action) = choose_action(&state, P0, &config, &mut rng) else {
            break;
        };
        if matches!(&action, GameAction::CastSpell { object_id, .. } if *object_id == soulblast) {
            soulblast_casts += 1;
        }
        if matches!(action, GameAction::PassPriority) {
            ended_by_pass = true;
            break;
        }
        if apply_as_current_for_simulation(&mut state, action).is_err() {
            refusals += 1;
        }
    }

    assert!(
        ended_by_pass,
        "the robot must settle on passing, not loop until the step bound \
         (Soulblast tried {soulblast_casts} times, {refusals} refusals)"
    );
    assert!(
        soulblast_casts <= 1,
        "a refused Soulblast must not be tried again (tried {soulblast_casts} times)"
    );
    // CR 118.3: the refused cast is undone — card in hand, creatures and
    // untapped lands intact.
    assert_eq!(state.objects[&soulblast].zone, Zone::Hand);
    assert_eq!(state.objects[&angel].zone, Zone::Battlefield);
    assert_eq!(state.objects[&bear].zone, Zone::Battlefield);
    assert!(lands.iter().all(|land| !state.objects[land].tapped));
    assert!(state.stack.is_empty());
}
