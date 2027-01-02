//! CR 115.1 + CR 608.2d + CR 701.21a: Barrin's Spite — "Choose two target
//! creatures controlled by the same player. Their controller chooses and
//! sacrifices one of them. Return the other to its owner's hand." The two
//! creatures' controller decides which is sacrificed; the other goes to its
//! owner's hand.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const BARRINS_SPITE: &str = "Choose two target creatures controlled by the same player. Their controller chooses and sacrifices one of them. Return the other to its owner's hand.";

/// Three players, each with two 2/2s. P0 casts Barrin's Spite at `owner`'s two
/// creatures; their controller sacrifices the first. Returns the runner, the
/// two targets and the player asked to choose.
fn barrins_spite(owner: PlayerId) -> (GameRunner, [ObjectId; 2], Option<PlayerId>) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let mut creatures = std::collections::HashMap::new();
    for seat in [P0, P1, P2] {
        let pair = [
            sc.add_creature(seat, "Bear A", 2, 2).id(),
            sc.add_creature(seat, "Bear B", 2, 2).id(),
        ];
        creatures.insert(seat, pair);
    }
    let targets = creatures[&owner];
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Barrin's Spite", true, BARRINS_SPITE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_objects(&targets).commit();
    let mut chooser = None;
    for _ in 0..30 {
        if runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                assert_eq!(cards.len(), 2, "both targets are offered");
                chooser = Some(player);
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![targets[0]],
                    })
                    .expect("choose");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty(), "Barrin's Spite resolved");
    (runner, targets, chooser)
}

/// An opponent's two creatures: that opponent chooses, the chosen one is
/// sacrificed and the other returns to its owner's hand.
#[test]
fn barrins_spite_sacrifices_the_chosen_one_and_bounces_the_other() {
    let (runner, [lost, other], chooser) = barrins_spite(P1);
    assert_eq!(chooser, Some(P1), "their controller chooses");
    assert_eq!(runner.state().objects[&lost].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&other].zone, Zone::Hand);
    assert!(runner.state().players[1].hand.contains(&other));
    assert_eq!(runner.state().battlefield.len(), 4);
}

/// "The same player" includes the caster: targeting two of their own, the
/// caster chooses which to sacrifice.
#[test]
fn barrins_spite_at_the_casters_own_creatures_lets_the_caster_choose() {
    let (runner, [lost, other], chooser) = barrins_spite(P0);
    assert_eq!(chooser, Some(P0));
    assert_eq!(runner.state().objects[&lost].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&other].zone, Zone::Hand);
    assert!(runner.state().players[0].hand.contains(&other));
}
