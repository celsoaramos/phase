//! CR 508.1g–j: attack costs paid with permanents — "This creature can't attack unless
//! you sacrifice two Islands. (This cost is paid as attackers are declared.)"
//! (Leviathan), "… unless you return an enchantment you control to its owner's hand"
//! (Floodtide Serpent).
//!
//! The mana side of the same rule is `combat::compute_attack_tax`. Here the permanents
//! are chosen one attacker at a time once the declaration has been validated and any
//! mana tax paid; only when every choice is made are all of them paid, together with
//! the declaration (CR 508.1j), so backing out leaves nothing paid.

use crate::types::ability::{PermanentPayment, StaticCondition, TargetFilter};
use crate::types::events::GameEvent;
use crate::types::game_state::{
    AttackPaymentResume, CostResume, GameState, PayCostKind, WaitingFor,
};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::statics::StaticMode;
use crate::types::zones::Zone;

use super::engine::EngineError;
use super::game_object::ObjectIncarnationRefExt;
use super::sacrifice::{sacrifice_permanent, SacrificeOutcome};
use super::zone_pipeline::{move_objects_simultaneously, SimultaneousMoveResult, ZoneMoveRequest};

/// One attacker's cost.
struct AttackCost {
    attacker: ObjectId,
    payment: PermanentPayment,
    count: usize,
    filter: TargetFilter,
}

/// CR 118.3: the permanents `player` can pay `filter` with for `attacker`, apart from
/// those already set aside for another cost of this declaration.
pub(crate) fn payment_choices(
    state: &GameState,
    player: PlayerId,
    attacker: ObjectId,
    payment: PermanentPayment,
    filter: &TargetFilter,
    taken: &[ObjectId],
) -> Vec<ObjectId> {
    let ctx = super::filter::FilterContext::from_source_with_controller(attacker, player);
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| !taken.contains(id))
        .filter(|id| {
            state
                .objects
                .get(id)
                .is_some_and(|object| object.controller == player && !object.is_phased_out())
        })
        .filter(|id| {
            payment != PermanentPayment::Sacrifice
                || !super::static_abilities::object_has_static_other(state, *id, "CantBeSacrificed")
        })
        .filter(|id| super::filter::matches_target_filter(state, *id, filter, &ctx))
        .collect()
}

/// CR 508.1h: the costs the declared attackers' own restrictions ask for.
fn attack_costs(state: &GameState, attackers: &[ObjectId]) -> Vec<AttackCost> {
    attackers
        .iter()
        .filter_map(|id| state.objects.get(id))
        .flat_map(|object| {
            object
                .static_definitions
                .iter_all()
                .filter(|def| {
                    matches!(
                        def.mode,
                        StaticMode::CantAttack | StaticMode::CantAttackOrBlock
                    ) && matches!(def.affected, None | Some(TargetFilter::SelfRef))
                })
                .filter_map(|def| match &def.condition {
                    Some(StaticCondition::UnlessPermanentsPaid {
                        payment,
                        count,
                        filter,
                    }) => Some(AttackCost {
                        attacker: object.id,
                        payment: *payment,
                        count: *count as usize,
                        filter: filter.clone(),
                    }),
                    _ => None,
                })
        })
        .collect()
}

fn attackers_of(resume: &AttackPaymentResume) -> Vec<ObjectId> {
    resume
        .attacks
        .iter()
        .map(|(attacker, _)| attacker.object_id)
        .collect()
}

/// CR 508.1c + CR 118.3: whether the declared attackers' costs can all be paid at once.
pub(super) fn attack_costs_are_payable(
    state: &GameState,
    player: PlayerId,
    attackers: &[ObjectId],
) -> bool {
    let mut taken = Vec::new();
    attack_costs(state, attackers).iter().all(|cost| {
        let choices = payment_choices(
            state,
            player,
            cost.attacker,
            cost.payment,
            &cost.filter,
            &taken,
        );
        taken.extend(choices.iter().copied().take(cost.count));
        choices.len() >= cost.count
    })
}

/// CR 508.1i: the next choice of permanents, or `None` once every cost has its own.
pub(super) fn next_payment_prompt(
    state: &GameState,
    player: PlayerId,
    resume: AttackPaymentResume,
) -> Option<WaitingFor> {
    let costs = attack_costs(state, &attackers_of(&resume));
    let cost = costs.get(resume.chosen.len())?;
    let taken: Vec<ObjectId> = resume.chosen.iter().flatten().copied().collect();
    Some(WaitingFor::PayCost {
        player,
        kind: match cost.payment {
            PermanentPayment::Sacrifice => PayCostKind::Sacrifice,
            PermanentPayment::ReturnToHand => PayCostKind::ReturnToHand,
        },
        choices: payment_choices(
            state,
            player,
            cost.attacker,
            cost.payment,
            &cost.filter,
            &taken,
        ),
        count: cost.count,
        min_count: cost.count,
        resume: CostResume::AttackDeclaration {
            attack: Box::new(resume),
        },
    })
}

/// Record one answer. `Some` is the next prompt; `None` means every cost was paid.
pub(super) fn answer_payment_prompt(
    state: &mut GameState,
    player: PlayerId,
    choices: &[ObjectId],
    count: usize,
    chosen: &[ObjectId],
    resume: &mut AttackPaymentResume,
    events: &mut Vec<GameEvent>,
) -> Result<Option<WaitingFor>, EngineError> {
    let mut distinct = chosen.to_vec();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() != count
        || chosen.len() != count
        || !chosen.iter().all(|id| choices.contains(id))
    {
        return Err(EngineError::InvalidAction(format!(
            "Choose exactly {count} of the offered permanents for this attack cost"
        )));
    }
    resume.chosen.push(chosen.to_vec());
    if let Some(prompt) = next_payment_prompt(state, player, resume.clone()) {
        return Ok(Some(prompt));
    }
    let costs = attack_costs(state, &attackers_of(resume));
    for (cost, paid) in costs.iter().zip(&resume.chosen) {
        match cost.payment {
            PermanentPayment::Sacrifice => {
                for id in paid {
                    match sacrifice_permanent(state, *id, player, events)? {
                        SacrificeOutcome::Complete => {}
                        _ => {
                            return Err(EngineError::ActionNotAllowed(
                                "That permanent can't be sacrificed for this attack cost".into(),
                            ))
                        }
                    }
                }
            }
            PermanentPayment::ReturnToHand => {
                let requests = paid
                    .iter()
                    .map(|id| ZoneMoveRequest::effect(*id, Zone::Hand, cost.attacker))
                    .collect();
                if matches!(
                    move_objects_simultaneously(state, requests, events),
                    SimultaneousMoveResult::NeedsChoice(_)
                ) {
                    return Err(EngineError::ActionNotAllowed(
                        "Returning that permanent needs a choice this attack cost can't make"
                            .into(),
                    ));
                }
            }
        }
    }
    Ok(None)
}

/// Whether the declared proposal still names the same objects (CR 400.7).
pub(super) fn attackers_are_current(state: &GameState, resume: &AttackPaymentResume) -> bool {
    resume.attacks.iter().all(|(attacker, _)| {
        state
            .objects
            .get(&attacker.object_id)
            .map(crate::types::identifiers::ObjectIncarnationRef::from_object)
            == Some(*attacker)
    })
}
