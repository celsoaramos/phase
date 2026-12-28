//! Cobertura 28/12, faixa A (jogadores e escolhas), bloco 29. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

const TURF_WAR: &str = "When this enchantment enters, for each player, put a contested counter \
on target land that player controls.\nWhenever a creature deals combat damage to a player, if \
that player controls one or more lands with contested counters on them, that creature's \
controller gains control of one of those lands of their choice and untaps it.";

/// What Turf War left on the board after one combat.
#[derive(Debug, PartialEq)]
struct TurfWar {
    /// The contested counters each land got, in [Forest, Island, Swamp, Mountain].
    contested: [u32; 4],
    /// Each "one of those lands" choice: who chose and among which lands.
    choices: Vec<(PlayerId, Vec<ObjectId>)>,
    /// Who controls [Forest, Island, Swamp, Mountain] after combat.
    controllers: [PlayerId; 4],
    /// Whether the Swamp is still tapped.
    swamp_tapped: bool,
    /// Whether the attacking 2/2 is still tapped.
    attacker_tapped: bool,
}

/// Three players. P0 casts Turf War and puts the counters on its Forest, P1's
/// Swamp and P2's Mountain (P1 also has an Island). Then `attacker`, on its own
/// turn, attacks P1 with a 2/2. `island_contested` adds a counter to P1's
/// Island before combat; `swamp_cleared` removes the Swamp's. The Swamp is
/// tapped going into combat; the chooser picks `pick`.
fn turf_war(
    attacker: PlayerId,
    island_contested: bool,
    swamp_cleared: bool,
    pick: usize,
) -> TurfWar {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let war = sc
        .add_enchantment_to_hand_from_oracle(P0, "Turf War", TURF_WAR)
        .id();
    let lands = [
        sc.add_land(P0, "Forest").id(),
        sc.add_land(P1, "Island").id(),
        sc.add_land(P1, "Swamp").id(),
        sc.add_land(P2, "Mountain").id(),
    ];
    let bear = sc.add_creature(attacker, "Urso", 2, 2).id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&war].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: war,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    // CR 115.1 + CR 603.3d: one target land for each player, each among the
    // lands that player controls.
    let mut seats = vec![lands[0], lands[2], lands[3]].into_iter();
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { selection, .. } => {
                offered.push(selection.current_legal_targets.clone());
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(seats.next().expect("a land per player"))),
                }
            }
            other => panic!("Turf War entering: {other:?}"),
        };
        act(&mut runner, action);
    }
    let own = |ids: &[ObjectId]| {
        ids.iter()
            .map(|id| TargetRef::Object(*id))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        offered,
        vec![
            own(&[lands[0]]),
            own(&[lands[1], lands[2]]),
            own(&[lands[3]])
        ]
    );
    let contested = CounterType::Generic("contested".to_string());
    {
        let state = runner.state_mut();
        if island_contested {
            state
                .objects
                .get_mut(&lands[1])
                .unwrap()
                .counters
                .insert(contested.clone(), 1);
        }
        if swamp_cleared {
            state
                .objects
                .get_mut(&lands[2])
                .unwrap()
                .counters
                .remove(&contested);
        }
        state.objects.get_mut(&lands[2]).unwrap().tapped = true;
        state.objects.get_mut(&bear).unwrap().summoning_sick = false;
        state.active_player = attacker;
        state.priority_player = attacker;
        state.waiting_for = WaitingFor::Priority { player: attacker };
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("the 2/2 attacks P1");
    let mut choices = Vec::new();
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
                continue;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                let eligible: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                let chosen = eligible[pick];
                choices.push((player, eligible));
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(chosen)],
                }
            }
            other => panic!("combat: {other:?}"),
        };
        act(&mut runner, action);
    }
    assert_eq!(runner.state().players[1].life, 18, "the 2/2 hit P1");
    let state = runner.state();
    TurfWar {
        contested: lands.map(|id| {
            state.objects[&id]
                .counters
                .get(&contested)
                .copied()
                .unwrap_or(0)
        }),
        choices,
        controllers: lands.map(|id| state.objects[&id].controller),
        swamp_tapped: state.objects[&lands[2]].tapped,
        attacker_tapped: state.objects[&bear].tapped,
    }
}

/// CR 603.4 + CR 613.1b: P2's creature hits P1, who controls a contested
/// Swamp. P2 — the creature's controller, not Turf War's — takes the Swamp and
/// untaps it; nothing else changes hands.
#[test]
fn turf_war_gives_the_attackers_controller_a_contested_land() {
    let war = turf_war(P2, false, false, 0);
    assert_eq!(war.contested, [1, 0, 1, 1]);
    assert_eq!(war.choices, vec![(P2, vec![ObjectId(4)])]);
    assert_eq!(war.controllers, [P0, P1, P2, P2]);
    assert!(!war.swamp_tapped, "the land is untapped");
    assert!(war.attacker_tapped, "the creature is not");
}

/// CR 608.2d: with two contested lands, the creature's controller chooses which
/// one; only the damaged player's contested lands are offered.
#[test]
fn turf_war_lets_the_attackers_controller_choose_among_the_contested_lands() {
    let war = turf_war(P0, true, false, 0);
    assert_eq!(war.choices, vec![(P0, vec![ObjectId(3), ObjectId(4)])]);
    assert_eq!(war.controllers, [P0, P0, P1, P2]);
    assert!(war.swamp_tapped);
}

/// CR 603.4: a player with no contested land loses nothing.
#[test]
fn turf_war_does_nothing_when_the_damaged_player_has_no_contested_land() {
    let war = turf_war(P2, false, true, 0);
    assert!(war.choices.is_empty());
    assert_eq!(war.controllers, [P0, P1, P1, P2]);
}
