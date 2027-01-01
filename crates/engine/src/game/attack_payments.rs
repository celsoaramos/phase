//! CR 508.1g–j + CR 509.1d–f: combat costs paid with permanents or with life — "This creature
//! can't attack unless you sacrifice two Islands. (This cost is paid as attackers are declared.)"
//! (Leviathan), "… unless you return an enchantment you control to its owner's hand" (Floodtide
//! Serpent), "Green creatures can't attack unless their controller sacrifices a land of their
//! choice for each green creature they control that's attacking" (Flooded Woodlands), "… unless
//! their controller pays 1 life for each blocking creature they control" (Heat Wave).
//!
//! The mana side of the same rule is `combat::compute_combat_tax`, whose prompt also asks for the
//! life. The permanents are chosen one creature at a time once the declaration has been validated
//! and any mana and life paid; only when every choice is made are all of them paid, together with
//! the declaration (CR 508.1j, CR 509.1f).

use crate::types::ability::{
    PermanentPayment, StaticCondition, StaticDefinition, TapCreaturesSelectionMode, TargetFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{
    AttackPaymentResume, CombatTaxContext, CostResume, GameState, PayCostKind, WaitingFor,
};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::statics::{StaticMode, StaticModeKind};
use crate::types::zones::Zone;

use super::combat::AttackTarget;
use super::engine::EngineError;
use super::filter::{matches_target_filter, FilterContext};
use super::functioning_abilities::{game_functioning_statics, static_kind_present};
use super::game_object::ObjectIncarnationRefExt;
use super::sacrifice::{sacrifice_permanent, SacrificeOutcome};
use super::zone_pipeline::{move_objects_simultaneously, SimultaneousMoveResult, ZoneMoveRequest};

/// A creature being declared, with what it attacks or the attackers it blocks.
#[derive(Debug, Clone)]
pub(crate) struct Declared {
    pub creature: ObjectId,
    pub target: Option<AttackTarget>,
    pub blocked: Vec<ObjectId>,
}

pub(crate) fn declared_attacks(attacks: &[(ObjectId, AttackTarget)]) -> Vec<Declared> {
    attacks
        .iter()
        .map(|(creature, target)| Declared {
            creature: *creature,
            target: Some(*target),
            blocked: Vec::new(),
        })
        .collect()
}

/// CR 509.1a: a creature that blocks several attackers is one blocking creature.
pub(crate) fn declared_blocks(assignments: &[(ObjectId, ObjectId)]) -> Vec<Declared> {
    let mut declared: Vec<Declared> = Vec::new();
    for (blocker, attacker) in assignments {
        match declared.iter_mut().find(|held| held.creature == *blocker) {
            Some(held) => held.blocked.push(*attacker),
            None => declared.push(Declared {
                creature: *blocker,
                target: None,
                blocked: vec![*attacker],
            }),
        }
    }
    declared
}

/// What one static ability asks for one declared creature.
struct CombatCost {
    creature: ObjectId,
    source: ObjectId,
    payment: PermanentPayment,
    count: u32,
    filter: TargetFilter,
}

/// CR 118.3: the permanents `player` can pay with for `creature`, apart from those already set
/// aside for another cost of this declaration and, for tapping, the declared creatures.
fn payment_choices(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
    creature: ObjectId,
    payment: PermanentPayment,
    filter: &TargetFilter,
    taken: &[ObjectId],
) -> Vec<ObjectId> {
    let ctx = FilterContext::from_source_with_controller(source, player);
    let in_combat = |id: ObjectId| {
        id == creature
            || state.combat.as_ref().is_some_and(|combat| {
                combat
                    .attackers
                    .iter()
                    .any(|attacker| attacker.object_id == id)
                    || combat.blocker_to_attacker.contains_key(&id)
            })
    };
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| !taken.contains(id))
        .filter(|id| {
            state.objects.get(id).is_some_and(|object| {
                object.controller == player
                    && !object.is_phased_out()
                    && (payment != PermanentPayment::Tap
                        || (!object.tapped
                            && !in_combat(*id)
                            && !super::restrictions::object_cant_tap(state, *id)))
            })
        })
        .filter(|id| {
            payment != PermanentPayment::Sacrifice
                || !super::static_abilities::object_has_static_other(state, *id, "CantBeSacrificed")
        })
        .filter(|id| matches_target_filter(state, *id, filter, &ctx))
        .collect()
}

/// CR 118.3 + CR 119.4: whether `player` could pay one such cost by itself.
pub(crate) fn can_pay(
    state: &GameState,
    player: PlayerId,
    source: ObjectId,
    creature: ObjectId,
    payment: PermanentPayment,
    count: u32,
    filter: &TargetFilter,
) -> bool {
    if payment == PermanentPayment::Life {
        return super::life_costs::can_pay_life_cost(state, player, count);
    }
    payment_choices(state, player, source, creature, payment, filter, &[]).len() >= count as usize
}

/// Whether this declaration of `creature` is one `definition` restricts, apart from its condition.
fn restricts(
    state: &GameState,
    source: ObjectId,
    definition: &StaticDefinition,
    context: &CombatTaxContext,
    declared: &Declared,
) -> bool {
    let ctx = FilterContext::from_source(state, source);
    let side = match (&definition.mode, context) {
        (StaticMode::CantAttackOrBlock, _)
        | (StaticMode::CantAttack, CombatTaxContext::Attacking)
        | (StaticMode::CantBlock, CombatTaxContext::Blocking) => true,
        // CR 509.1b: "can't block creatures you control" names which attackers it is about.
        (StaticMode::BlockRestriction { filter }, CombatTaxContext::Blocking) => declared
            .blocked
            .iter()
            .any(|attacker| !matches_target_filter(state, *attacker, filter, &ctx)),
        _ => false,
    };
    side && match &definition.affected {
        None => source == declared.creature,
        Some(filter) => matches_target_filter(state, declared.creature, filter, &ctx),
    }
}

/// CR 508.1h + CR 509.1d: the costs every functioning static ability asks for the declaration.
fn combat_costs(
    state: &GameState,
    context: &CombatTaxContext,
    declared: &[Declared],
) -> Vec<CombatCost> {
    let kinds: &[StaticModeKind] = match context {
        CombatTaxContext::Attacking => &[
            StaticModeKind::CantAttack,
            StaticModeKind::CantAttackOrBlock,
        ],
        CombatTaxContext::Blocking => &[
            StaticModeKind::CantBlock,
            StaticModeKind::CantAttackOrBlock,
            StaticModeKind::BlockRestriction,
        ],
    };
    if declared.is_empty() || !kinds.iter().any(|kind| static_kind_present(state, *kind)) {
        return Vec::new();
    }
    let asking: Vec<_> = game_functioning_statics(state)
        .filter_map(|(source, definition)| match &definition.condition {
            Some(StaticCondition::UnlessPermanentsPaid {
                payment,
                count,
                filter,
                defended,
            }) => Some((source, definition, *payment, *count, filter, defended)),
            _ => None,
        })
        .collect();
    declared
        .iter()
        .flat_map(|creature| {
            asking
                .iter()
                .filter(|(source, definition, .., defended)| {
                    restricts(state, source.id, definition, context, creature)
                        && defended.as_ref().is_none_or(|defended| {
                            super::restrictions::attack_target_matches_defended_scope(
                                state,
                                source.id,
                                creature.target.as_ref(),
                                defended,
                                source.controller,
                                source.owner,
                            )
                        })
                })
                .map(|(source, _, payment, count, filter, _)| CombatCost {
                    creature: creature.creature,
                    source: source.id,
                    payment: *payment,
                    count: *count,
                    filter: (*filter).clone(),
                })
        })
        .collect()
}

/// CR 119.4: the life each declared creature costs its controller.
pub(crate) fn life_costs(
    state: &GameState,
    context: &CombatTaxContext,
    declared: &[Declared],
) -> Vec<(ObjectId, u32)> {
    combat_costs(state, context, declared)
        .into_iter()
        .filter(|cost| cost.payment == PermanentPayment::Life)
        .map(|cost| (cost.creature, cost.count))
        .collect()
}

pub(crate) fn life_owed(
    state: &GameState,
    context: &CombatTaxContext,
    declared: &[Declared],
) -> u32 {
    life_costs(state, context, declared)
        .into_iter()
        .map(|(_, life)| life)
        .sum()
}

/// The declaration a resume holds, and the side of combat it belongs to.
fn declaration_of(resume: &AttackPaymentResume) -> (CombatTaxContext, Vec<Declared>) {
    if resume.blocks.is_empty() {
        let attacks: Vec<_> = resume
            .attacks
            .iter()
            .map(|(attacker, target)| (attacker.object_id, *target))
            .collect();
        (CombatTaxContext::Attacking, declared_attacks(&attacks))
    } else {
        let blocks: Vec<_> = resume
            .blocks
            .iter()
            .map(|(blocker, attacker)| (blocker.object_id, attacker.object_id))
            .collect();
        (CombatTaxContext::Blocking, declared_blocks(&blocks))
    }
}

/// The costs paid with permanents, and the declared creatures, which can't be tapped for them.
fn permanent_costs(
    state: &GameState,
    context: &CombatTaxContext,
    declared: &[Declared],
) -> (Vec<CombatCost>, Vec<ObjectId>) {
    let costs = combat_costs(state, context, declared)
        .into_iter()
        .filter(|cost| cost.payment != PermanentPayment::Life)
        .collect();
    (
        costs,
        declared.iter().map(|creature| creature.creature).collect(),
    )
}

/// The permanents `cost` can be paid with once `taken` are spoken for.
fn choices_for(
    state: &GameState,
    player: PlayerId,
    cost: &CombatCost,
    taken: &[ObjectId],
    creatures: &[ObjectId],
) -> Vec<ObjectId> {
    let mut choices = payment_choices(
        state,
        player,
        cost.source,
        cost.creature,
        cost.payment,
        &cost.filter,
        taken,
    );
    if cost.payment == PermanentPayment::Tap {
        choices.retain(|id| !creatures.contains(id));
    }
    choices
}

/// CR 508.1c + CR 509.1c + CR 118.3: whether the declared creatures' costs can all be paid at once.
pub(super) fn costs_are_payable(
    state: &GameState,
    player: PlayerId,
    context: &CombatTaxContext,
    declared: &[Declared],
) -> bool {
    let life = life_owed(state, context, declared);
    if life > 0 && !super::life_costs::can_pay_life_cost(state, player, life) {
        return false;
    }
    let (costs, creatures) = permanent_costs(state, context, declared);
    let mut taken = Vec::new();
    costs.iter().all(|cost| {
        let choices = choices_for(state, player, cost, &taken, &creatures);
        taken.extend(choices.iter().copied().take(cost.count as usize));
        choices.len() >= cost.count as usize
    })
}

/// CR 508.1i + CR 509.1e: the next choice of permanents, or `None` once every cost has its own.
pub(super) fn next_payment_prompt(
    state: &GameState,
    player: PlayerId,
    resume: AttackPaymentResume,
) -> Option<WaitingFor> {
    let (context, declared) = declaration_of(&resume);
    let (costs, creatures) = permanent_costs(state, &context, &declared);
    let cost = costs.get(resume.chosen.len())?;
    let taken: Vec<ObjectId> = resume.chosen.iter().flatten().copied().collect();
    Some(WaitingFor::PayCost {
        player,
        kind: match cost.payment {
            PermanentPayment::Sacrifice => PayCostKind::Sacrifice,
            PermanentPayment::ReturnToHand => PayCostKind::ReturnToHand,
            PermanentPayment::Tap | PermanentPayment::Life => PayCostKind::TapCreatures {
                mode: TapCreaturesSelectionMode::Fixed,
            },
        },
        choices: choices_for(state, player, cost, &taken, &creatures),
        count: cost.count as usize,
        min_count: cost.count as usize,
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
    let (context, declared) = declaration_of(resume);
    let (costs, _) = permanent_costs(state, &context, &declared);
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
            PermanentPayment::Tap => {
                for id in paid {
                    super::restrictions::tap_permanent_for_cost(state, *id, events)?;
                }
            }
            // CR 508.1j: paid with the mana, before any permanent is asked for.
            PermanentPayment::Life => {}
            PermanentPayment::ReturnToHand => {
                let requests = paid
                    .iter()
                    .map(|id| ZoneMoveRequest::effect(*id, Zone::Hand, cost.creature))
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
    resume
        .attacks
        .iter()
        .map(|(attacker, _)| attacker)
        .chain(
            resume
                .blocks
                .iter()
                .flat_map(|(blocker, attacker)| [blocker, attacker]),
        )
        .all(|creature| {
            state
                .objects
                .get(&creature.object_id)
                .map(crate::types::identifiers::ObjectIncarnationRef::from_object)
                == Some(*creature)
        })
}
