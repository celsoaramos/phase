//! CR 506.4 + CR 509.1h: instructions that change who blocks whom after blockers were
//! declared (False Orders, Balduvian Warlord, Ydwen Efreet, General Jarkeld).

use crate::game::combat;
use crate::types::ability::{
    BlockInstruction, EffectError, EffectKind, ResolvedAbility, TargetFilter, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::ObjectId;

/// The one object `filter` names for this instruction.
fn named(state: &GameState, ability: &ResolvedAbility, filter: &TargetFilter) -> Option<ObjectId> {
    match filter {
        TargetFilter::SelfRef => ability.self_ref_binding(state),
        TargetFilter::ParentTarget => targeted(ability).first().copied(),
        filter => super::tap_untap::mass_population(state, ability, filter)
            .first()
            .copied(),
    }
}

fn targeted(ability: &ResolvedAbility) -> Vec<ObjectId> {
    ability
        .targets
        .iter()
        .filter_map(|target| match target {
            TargetRef::Object(id) => Some(*id),
            TargetRef::Player(_) => None,
        })
        .collect()
}

pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    instruction: &BlockInstruction,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    match instruction {
        BlockInstruction::ReleaseBlocked { blocker } => {
            if let Some(blocker) = named(state, ability, blocker) {
                combat::release_blocked_only_by(state, blocker);
            }
        }
        BlockInstruction::Block { blocker, attacker } => {
            let pair = named(state, ability, blocker).zip(named(state, ability, attacker));
            if let Some((blocker, attacker)) = pair {
                combat::block_by_instruction(state, blocker, attacker, events);
            }
        }
        BlockInstruction::TradeBlockers => {
            if let [one, other] = targeted(ability).as_slice() {
                combat::trade_blockers(state, *one, *other);
            }
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::from(&ability.effect),
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
