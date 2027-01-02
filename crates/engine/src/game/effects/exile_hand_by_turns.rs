//! CR 608.2c + CR 608.2d: "That player exiles a card from it, then you exile a card from it.
//! Repeat this process until all cards in that hand have been exiled." (Struggle for Sanity)

use crate::game::zone_pipeline::{self, SimultaneousMoveResult, ZoneMoveRequest};
use crate::types::ability::{
    Effect, EffectError, EffectKind, ExileConcealment, LibraryShuffleMode, ResolvedAbility,
    RuntimeHandler, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;
use crate::types::zones::{EtbTapState, Zone};

/// One pick of the process: credits the previous one, asks for the next, and once the hand is
/// empty gives back what its owner exiled and puts the rest into the graveyard.
pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::RuntimeHandled {
        handler:
            RuntimeHandler::ExileHandByTurns {
                hand_before,
                theirs,
                yours,
                you_pick,
            },
    } = &ability.effect
    else {
        return Err(EffectError::InvalidParam(
            "Expected ExileHandByTurns".to_string(),
        ));
    };
    let Some(them) = ability.targets.iter().find_map(|target| match target {
        TargetRef::Player(player) => Some(*player),
        TargetRef::Object(_) => None,
    }) else {
        return Ok(());
    };
    let (mut theirs, mut yours) = (theirs.clone(), yours.clone());
    // A card a replacement effect sent elsewhere was not exiled this way (CR 614.6).
    let just_exiled = in_exile(state, hand_before);
    if *you_pick {
        theirs.extend(just_exiled);
    } else {
        yours.extend(just_exiled);
    }
    let hand: Vec<ObjectId> = state
        .players
        .iter()
        .find(|player| player.id == them)
        .map(|player| player.hand.iter().copied().collect())
        .unwrap_or_default();
    // CR 609.3: a pick that took nothing out of the hand would never end the process.
    let stuck = !hand_before.is_empty() && hand.len() >= hand_before.len();
    if hand.is_empty() || stuck {
        let back = in_exile(state, &theirs)
            .into_iter()
            .map(|id| ZoneMoveRequest::effect(id, Zone::Hand, ability.source_id));
        let rest = in_exile(state, &yours)
            .into_iter()
            .map(|id| ZoneMoveRequest::effect(id, Zone::Graveyard, ability.source_id));
        let requests: Vec<_> = back.chain(rest).collect();
        if matches!(
            zone_pipeline::move_objects_simultaneously(state, requests, events),
            SimultaneousMoveResult::NeedsChoice(_)
        ) {
            return Ok(());
        }
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::from(&ability.effect),
            source_id: ability.source_id,
            subject: None,
        });
        return Ok(());
    }

    let mut next = ability.clone();
    next.sub_ability = None;
    next.effect = Effect::RuntimeHandled {
        handler: RuntimeHandler::ExileHandByTurns {
            hand_before: hand.clone(),
            theirs,
            yours,
            you_pick: !you_pick,
        },
    };
    if let [last] = hand[..] {
        let request = ZoneMoveRequest::effect(last, Zone::Exile, ability.source_id);
        return match zone_pipeline::move_objects_simultaneously(state, vec![request], events) {
            SimultaneousMoveResult::Done => resolve(state, &next, events),
            SimultaneousMoveResult::NeedsChoice(_) => {
                super::append_to_pending_continuation(state, Some(Box::new(next)));
                Ok(())
            }
        };
    }
    let picker = if *you_pick { ability.controller } else { them };
    state.waiting_for = pick_one(picker, hand, ability.source_id);
    super::append_to_pending_continuation(state, Some(Box::new(next)));
    Ok(())
}

fn in_exile(state: &GameState, cards: &[ObjectId]) -> Vec<ObjectId> {
    cards
        .iter()
        .copied()
        .filter(|id| {
            state
                .objects
                .get(id)
                .is_some_and(|card| card.zone == Zone::Exile)
        })
        .collect()
}

fn pick_one(player: PlayerId, cards: Vec<ObjectId>, source_id: ObjectId) -> WaitingFor {
    WaitingFor::EffectZoneChoice {
        performed_by: None,
        player,
        cards,
        count: 1,
        min_count: 1,
        up_to: false,
        source_id,
        effect_kind: EffectKind::ChangeZone,
        zone: Zone::Hand,
        destination: Some(Zone::Exile),
        enter_tapped: EtbTapState::Unspecified,
        enter_transformed: false,
        enters_under_player: None,
        enters_attacking: false,
        owner_library: false,
        track_exiled_by_source: false,
        face_down_in_exile: ExileConcealment::Public,
        face_down_profile: None,
        with_entry_effect: None,
        enter_with_counters: vec![],
        conditional_enter_with_counters: vec![],
        count_param: 0,
        library_position: None,
        library_shuffle: LibraryShuffleMode::PerObject,
        mass_library_order: None,
        is_cost_payment: false,
        enters_modified_if: None,
        duration: None,
        privacy_zones: None,
    }
}
