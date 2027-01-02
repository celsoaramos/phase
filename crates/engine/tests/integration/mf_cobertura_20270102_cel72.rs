//! MagicFinder coverage block cel72: Dralnu, Lich Lord's "sacrifice that many permanents
//! instead" in a combat damage batch. The sacrifice is the modified event (CR 614.6), so it
//! happens with the batch's damage (CR 510.2), after every recipient's replacements were
//! chosen, and a prevention's additional effect follows it (CR 615.5).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::ability::{EffectKind, TargetRef};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, CombatDamageAssignmentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

use crate::support::shared_card_db;

const DRALNU: &str = "Dralnu, Lich Lord";
const DRALNU_ORACLE: &str = "If damage would be dealt to Dralnu, sacrifice that many permanents instead.\n{T}: Target instant or sorcery card in your graveyard gains flashback until end of turn. The flashback cost is equal to its mana cost. (You may cast that card from your graveyard for its flashback cost. Then exile it.)";

/// One sacrifice prompt as it was asked: (chooser, count, Dralnu offered).
type Sacrifice = (PlayerId, usize, bool);

/// A scenario in P0's precombat main phase, with the card database checked for Dralnu's
/// verbatim printed Oracle text.
fn scenario_with_dralnu() -> Option<(GameScenario, &'static engine::database::CardDatabase)> {
    let db = shared_card_db()?;
    assert_eq!(
        db.get_face_by_name(DRALNU)
            .expect("Dralnu, Lich Lord is in the card database")
            .oracle_text
            .as_deref(),
        Some(DRALNU_ORACLE),
        "the verbatim printed Oracle text"
    );
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    Some((scenario, db))
}

/// Drive one combat from the precombat main phase to the end of combat. `attacker` attacks
/// with `attacks` (each at the other player), `blocks` are declared by the other player, and
/// each sacrifice prompt picks `picks`. Returns the sacrifice prompts as they were asked.
fn fight(
    runner: &mut GameRunner,
    attacks: &[ObjectId],
    blocks: &[(ObjectId, ObjectId)],
    picks: &[ObjectId],
) -> Vec<Sacrifice> {
    let defender = if runner.state().active_player == P0 {
        P1
    } else {
        P0
    };
    let mut sacrifices = Vec::new();
    let (mut attacked, mut blocked) = (false, false);
    for _ in 0..200 {
        let state = runner.state();
        // CR 510.2: no priority window while the combat damage batch is parked.
        assert!(
            !(matches!(state.waiting_for, WaitingFor::Priority { .. })
                && state.pending_combat_lifelink.is_some()),
            "priority inside the combat damage batch"
        );
        if matches!(state.phase, Phase::EndCombat | Phase::PostCombatMain) {
            return sacrifices;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::DeclareAttackers { .. } => {
                let attacks = if attacked {
                    Vec::new()
                } else {
                    attacks
                        .iter()
                        .map(|&attacker| (attacker, AttackTarget::Player(defender)))
                        .collect()
                };
                attacked = true;
                GameAction::DeclareAttackers {
                    attacks,
                    bands: vec![],
                }
            }
            WaitingFor::DeclareBlockers { .. } => {
                let assignments = if blocked { Vec::new() } else { blocks.to_vec() };
                blocked = true;
                GameAction::DeclareBlockers { assignments }
            }
            WaitingFor::AssignCombatDamage {
                blockers,
                total_damage,
                ..
            } => GameAction::AssignCombatDamage {
                mode: CombatDamageAssignmentMode::Normal,
                assignments: vec![(blockers[0].blocker_id, *total_damage)],
                trample_damage: 0,
                controller_damage: 0,
            },
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                count,
                effect_kind,
                ..
            } => {
                assert_eq!(*effect_kind, EffectKind::Sacrifice);
                // CR 616.1 + CR 510.2: the sacrifice is asked inside the parked batch.
                assert!(state.pending_combat_lifelink.is_some());
                sacrifices.push((*player, *count, cards.iter().any(|&c| is_named(runner, c))));
                GameAction::SelectCards {
                    cards: picks.to_vec(),
                }
            }
            other => panic!("combat stopped at {other:?}"),
        };
        runner.act(action).expect("combat action");
    }
    panic!("combat did not end");
}

fn is_named(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].name == DRALNU
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 510.2 + CR 614.6 + CR 616.1: P0 attacks P1 with Grizzly Bears and Centaur Courser. P1's
/// Dralnu, Lich Lord blocks the Bears; the Courser is unblocked, and P1's Urza's Armor ("If a
/// source would deal damage to you, prevent 1 of that damage.") applies to its 3 damage. The
/// Bears' 2 damage to Dralnu is replaced by P1 sacrificing two permanents, P1's choice
/// (CR 701.21a), and P1 sacrifices Urza's Armor with its own Grizzly Bears. All combat damage is
/// dealt simultaneously, so the Armor's prevention was applied as the batch's replacements were
/// chosen, before the sacrifice that happens in the damage's place: P1 loses 2 life, whichever
/// attacker is declared first.
#[test]
fn dralnus_sacrifice_does_not_remove_another_recipients_shield_mid_batch() {
    for courser_first in [false, true] {
        let Some((mut scenario, db)) = scenario_with_dralnu() else {
            return;
        };
        let dralnu = scenario.add_real_card(P1, DRALNU, Zone::Battlefield, db);
        let armor = scenario.add_real_card(P1, "Urza's Armor", Zone::Battlefield, db);
        let p1_bears = scenario.add_real_card(P1, "Grizzly Bears", Zone::Battlefield, db);
        let bears = scenario.add_real_card(P0, "Grizzly Bears", Zone::Battlefield, db);
        let courser = scenario.add_real_card(P0, "Centaur Courser", Zone::Battlefield, db);
        let mut runner = scenario.build();
        engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);
        let attacks = if courser_first {
            [courser, bears]
        } else {
            [bears, courser]
        };

        let sacrifices = fight(
            &mut runner,
            &attacks,
            &[(dralnu, bears)],
            &[armor, p1_bears],
        );

        let label = format!("courser first: {courser_first}");
        assert_eq!(sacrifices, vec![(P1, 2, true)], "{label}");
        assert_eq!(zone(&runner, armor), Zone::Graveyard, "{label}");
        assert_eq!(zone(&runner, p1_bears), Zone::Graveyard, "{label}");
        assert_eq!(runner.state().players[1].life, 18, "{label}");
        assert_eq!(zone(&runner, dralnu), Zone::Battlefield, "{label}");
        assert_eq!(runner.state().objects[&dralnu].damage_marked, 0, "{label}");
        assert_eq!(zone(&runner, bears), Zone::Graveyard, "{label}");
    }
}

/// CR 510.2 + CR 614.6 + CR 615.5: P0 casts Test of Faith ("Prevent the next 3 damage that
/// would be dealt to target creature this turn. For each 1 damage prevented this way, put a
/// +1/+1 counter on that creature.") on its Grizzly Bears, then attacks with the Bears and
/// Dralnu, Lich Lord. P0 controls Hardened Scales ("If one or more +1/+1 counters would be put
/// on a creature you control, that many plus one +1/+1 counters are put on it instead."). P1's
/// Centaur Courser blocks the Bears and P1's Grizzly Bears block Dralnu. The shield prevents
/// the Courser's 3, and the 2 damage to Dralnu is replaced by P0 sacrificing Hardened Scales
/// and a Plains. The sacrifice happens with the batch's damage, and the shield's counters take
/// place immediately afterward, so they meet no Hardened Scales: 3 counters, whichever attacker
/// is declared first.
#[test]
fn test_of_faiths_counters_follow_dralnus_sacrifice_in_another_leg() {
    for dralnu_first in [false, true] {
        let Some((mut scenario, db)) = scenario_with_dralnu() else {
            return;
        };
        let dralnu = scenario.add_real_card(P0, DRALNU, Zone::Battlefield, db);
        let bears = scenario.add_real_card(P0, "Grizzly Bears", Zone::Battlefield, db);
        let scales = scenario.add_real_card(P0, "Hardened Scales", Zone::Battlefield, db);
        let plains = scenario.add_basic_land(P0, ManaColor::White);
        scenario.add_basic_land(P0, ManaColor::White);
        let faith = scenario.add_real_card(P0, "Test of Faith", Zone::Hand, db);
        let courser = scenario.add_real_card(P1, "Centaur Courser", Zone::Battlefield, db);
        let p1_bears = scenario.add_real_card(P1, "Grizzly Bears", Zone::Battlefield, db);
        let mut runner = scenario.build();
        engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);

        let card_id = runner.state().objects[&faith].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: faith,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("cast Test of Faith");
        for _ in 0..20 {
            let action = match &runner.state().waiting_for {
                WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(bears)),
                },
                WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    GameAction::PassPriority
                }
                _ => break,
            };
            runner.act(action).expect("resolve Test of Faith");
        }
        assert_eq!(zone(&runner, faith), Zone::Graveyard);
        let attacks = if dralnu_first {
            [dralnu, bears]
        } else {
            [bears, dralnu]
        };

        let sacrifices = fight(
            &mut runner,
            &attacks,
            &[(courser, bears), (p1_bears, dralnu)],
            &[scales, plains],
        );

        let label = format!("Dralnu first: {dralnu_first}");
        assert_eq!(sacrifices, vec![(P0, 2, true)], "{label}");
        assert_eq!(zone(&runner, scales), Zone::Graveyard, "{label}");
        assert_eq!(zone(&runner, plains), Zone::Graveyard, "{label}");
        assert_eq!(plus_counters(&runner, bears), 3, "{label}");
        assert_eq!(runner.state().objects[&bears].damage_marked, 0, "{label}");
        assert_eq!(runner.state().objects[&dralnu].damage_marked, 0, "{label}");
        assert_eq!(zone(&runner, dralnu), Zone::Battlefield, "{label}");
        assert_eq!(zone(&runner, p1_bears), Zone::Graveyard, "{label}");
    }
}
