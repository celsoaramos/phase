//! CR 101.4 + CR 608.2c: "Each player may tap any number of untapped white creatures they control.
//! For each creature tapped this way, that player chooses up to two Plains. Then destroy all
//! Plains that weren't chosen this way by any player." (Raiding Party)

use crate::game::filter::{matches_target_filter, FilterContext};
use crate::types::ability::{
    Effect, EffectError, ResolvedAbility, RuntimeHandler, TargetFilter, TargetRef,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;

/// What the process has gathered so far (`RuntimeHandler::SpareByTapping`).
struct Tally {
    asked: Vec<PlayerId>,
    to_tap: Vec<ObjectId>,
    tapped: Option<Vec<(PlayerId, u32)>>,
    spared: Vec<ObjectId>,
}

/// One question of the process: credits the previous answer and asks the next player, first what
/// to tap and then what to spare; once everybody answered, destroys the rest.
pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::RuntimeHandled {
        handler:
            RuntimeHandler::SpareByTapping {
                tap,
                spare,
                each,
                asked,
                to_tap,
                tapped,
                spared,
            },
    } = &ability.effect
    else {
        return Err(EffectError::InvalidParam(
            "Expected SpareByTapping".to_string(),
        ));
    };
    let mut tally = Tally {
        asked: asked.clone(),
        to_tap: to_tap.clone(),
        tapped: tapped.clone(),
        spared: spared.clone(),
    };
    if !tally.asked.is_empty() {
        let answer = state
            .chain_tracked_set_id
            .and_then(|id| state.tracked_object_sets.get(&id))
            .cloned()
            .unwrap_or_default();
        if tally.tapped.is_none() {
            tally.to_tap.extend(answer);
        } else {
            tally.spared.extend(answer);
        }
    }
    let players = crate::game::players::apnap_order(state);
    let ask = |state: &mut GameState,
               player: PlayerId,
               eligible: Vec<TargetRef>,
               most: u32,
               tally: &Tally| {
        let mut asked = tally.asked.clone();
        asked.push(player);
        let mut next = ability.clone();
        next.effect = Effect::RuntimeHandled {
            handler: RuntimeHandler::SpareByTapping {
                tap: tap.clone(),
                spare: spare.clone(),
                each: *each,
                asked,
                to_tap: tally.to_tap.clone(),
                tapped: tally.tapped.clone(),
                spared: tally.spared.clone(),
            },
        };
        next.sub_ability = None;
        state.list_slot_choice_joins_chain_set = false;
        state.waiting_for = WaitingFor::ChooseObjectsSelection {
            player,
            eligible,
            min: 0,
            max: Some(most),
            trigger_event: state.current_trigger_event.clone(),
            constraint: None,
            eligibility: None,
        };
        super::append_to_pending_continuation(state, Some(Box::new(next)));
    };

    if tally.tapped.is_none() {
        for &player in players
            .iter()
            .filter(|player| !tally.asked.contains(player))
        {
            let mine = FilterContext::from_ability_with_controller(ability, player);
            let eligible = described(state, tap, &mine);
            if eligible.is_empty() {
                continue;
            }
            let most = count(&eligible);
            ask(state, player, eligible, most, &tally);
            return Ok(());
        }
        // CR 608.2c: only what actually became tapped was "tapped this way".
        let mut counts = Vec::new();
        for player in &players {
            let mut mine = 0;
            for id in &tally.to_tap {
                let controls = |state: &GameState, tapped: bool| {
                    state.objects.get(id).is_some_and(|creature| {
                        creature.controller == *player && creature.tapped == tapped
                    })
                };
                if controls(state, false) {
                    super::tap_untap::process_one_tap(state, *id, ability.source_id, events)?;
                    mine += u32::from(controls(state, true));
                }
            }
            if mine > 0 {
                counts.push((*player, mine));
            }
        }
        tally.tapped = Some(counts);
        tally.asked.clear();
    }
    let everyone = FilterContext::from_ability(ability);
    let eligible = described(state, spare, &everyone);
    for &player in players
        .iter()
        .filter(|player| !tally.asked.contains(player))
    {
        let earned = tally
            .tapped
            .iter()
            .flatten()
            .find_map(|(tapper, number)| (*tapper == player).then_some(number * each))
            .unwrap_or(0);
        if earned == 0 || eligible.is_empty() {
            continue;
        }
        let most = earned.min(count(&eligible));
        ask(state, player, eligible, most, &tally);
        return Ok(());
    }

    super::publish_fresh_tracked_set(state, tally.spared);
    let mut sweep = ability.clone();
    sweep.effect = Effect::DestroyAll {
        target: TargetFilter::And {
            filters: vec![
                spare.clone(),
                TargetFilter::Not {
                    filter: Box::new(TargetFilter::TrackedSet {
                        id: state.chain_tracked_set_id.ok_or_else(|| {
                            EffectError::MissingParam("the spared permanents".to_string())
                        })?,
                    }),
                },
            ],
        },
        cant_regenerate: false,
    };
    sweep.sub_ability = None;
    super::destroy::resolve_all(state, &sweep, events)
}

fn described(state: &GameState, filter: &TargetFilter, ctx: &FilterContext) -> Vec<TargetRef> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| matches_target_filter(state, *id, filter, ctx))
        .map(TargetRef::Object)
        .collect()
}

fn count(eligible: &[TargetRef]) -> u32 {
    u32::try_from(eligible.len()).unwrap_or(u32::MAX)
}
