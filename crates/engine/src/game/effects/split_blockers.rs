//! CR 700.3 + CR 509.1b: Resolver for `Effect::SplitBlockers` — each defending player divides
//! their creatures without flying into two piles, and each attacking creature is given one
//! of the two (Raging River).
//!
//! Every pile assignment and every side is one labelled choice of the resolving ability. The
//! rest waits as that choice's continuation, carrying where it stands on the effect itself.

use crate::game::filter::{matches_target_filter, FilterContext};
use crate::game::players;
use crate::types::ability::{
    ChoiceType, ChoiceValue, ContinuousModification, Duration, Effect, EffectError, EffectKind,
    FilterProp, ResolvedAbility, StandingSplit, TargetFilter, TypedFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::identifiers::ObjectId;
use crate::types::keywords::Keyword;
use crate::types::player::PlayerId;
use crate::types::statics::StaticMode;

const LEFT: &str = "Left";
const RIGHT: &str = "Right";

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::SplitBlockers { standing } = &ability.effect else {
        return Err(EffectError::MissingParam("SplitBlockers".to_string()));
    };
    let mut split = match standing {
        None => opening(state, ability),
        Some(standing) => {
            let mut split = (**standing).clone();
            let right = matches!(
                state.last_named_choice.take(),
                Some(ChoiceValue::Label(side)) if side == RIGHT
            );
            answer(state, ability, &mut split, right);
            split
        }
    };
    // CR 700.3: a creature that left meanwhile is put into no pile.
    split
        .undivided
        .retain(|(_, creature)| state.battlefield.contains(creature));
    split
        .unlabelled
        .retain(|attacker| state.battlefield.contains(attacker));
    let next = split
        .undivided
        .first()
        .copied()
        .or_else(|| Some((ability.controller, *split.unlabelled.first()?)));
    if let Some((player, creature)) = next {
        ask(state, ability, split, player, creature);
        return Ok(());
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::SplitBlockers,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// The creatures to divide, in turn order of the players who divide them, and the attackers.
fn opening(state: &GameState, ability: &ResolvedAbility) -> StandingSplit {
    let Some(combat) = &state.combat else {
        return StandingSplit::default();
    };
    let mine = |id: ObjectId| {
        state
            .objects
            .get(&id)
            .is_some_and(|object| object.controller == ability.controller)
    };
    let attackers: Vec<_> = combat
        .attackers
        .iter()
        .filter(|attacker| mine(attacker.object_id))
        .collect();
    let context = FilterContext::from_ability(ability);
    let grounded =
        TargetFilter::Typed(
            TypedFilter::creature().properties(vec![FilterProp::WithoutKeyword {
                value: Keyword::Flying,
            }]),
        );
    let undivided = players::apnap_order(state)
        .into_iter()
        .filter(|player| {
            attackers
                .iter()
                .any(|attacker| attacker.defending_player == *player)
        })
        .flat_map(|player| {
            let context = &context;
            let grounded = &grounded;
            state
                .battlefield
                .iter()
                .copied()
                .filter(move |id| {
                    state
                        .objects
                        .get(id)
                        .is_some_and(|object| object.controller == player)
                        && matches_target_filter(state, *id, grounded, context)
                })
                .map(move |id| (player, id))
                .collect::<Vec<_>>()
        })
        .collect();
    StandingSplit {
        undivided,
        unlabelled: attackers
            .iter()
            .map(|attacker| attacker.object_id)
            .collect(),
        ..StandingSplit::default()
    }
}

fn answer(
    state: &mut GameState,
    ability: &ResolvedAbility,
    split: &mut StandingSplit,
    right: bool,
) {
    if !split.undivided.is_empty() {
        let (_, creature) = split.undivided.remove(0);
        let pile = if right {
            &mut split.right
        } else {
            &mut split.left
        };
        pile.push(creature);
        return;
    }
    if split.unlabelled.is_empty() {
        return;
    }
    let attacker = split.unlabelled.remove(0);
    let pile = if right { &split.right } else { &split.left };
    // CR 509.1b: flying is asked as blockers are declared; the pile is settled now, so a
    // creature that arrives later is in neither.
    let mut filters = vec![TargetFilter::Typed(TypedFilter::creature().properties(
        vec![FilterProp::WithKeyword {
            value: Keyword::Flying,
        }],
    ))];
    filters.extend(
        pile.iter()
            .map(|creature| TargetFilter::SpecificObject { id: *creature }),
    );
    state.add_transient_continuous_effect(
        ability.source_id,
        ability.controller,
        Duration::UntilEndOfCombat,
        TargetFilter::SpecificObject { id: attacker },
        vec![ContinuousModification::AddStaticMode {
            mode: StaticMode::CantBeBlockedExceptBy {
                kind: crate::types::statics::BlockExceptionKind::Quality(TargetFilter::Or {
                    filters,
                }),
            },
        }],
        None,
    );
}

fn ask(
    state: &mut GameState,
    ability: &ResolvedAbility,
    split: StandingSplit,
    player: PlayerId,
    creature: ObjectId,
) {
    let mut rest = ability.clone();
    rest.effect = Effect::SplitBlockers {
        standing: Some(Box::new(split)),
    };
    rest.sub_ability = None;
    super::append_to_pending_continuation(state, Some(Box::new(rest)));
    let options = vec![LEFT.to_string(), RIGHT.to_string()];
    let choice_type = ChoiceType::Labeled {
        options: options.clone(),
    };
    state.waiting_for = WaitingFor::NamedChoice {
        decision_subject_id: Some(creature),
        player,
        free_entry: choice_type.free_entry(),
        choice_type,
        options,
        source: None,
        persist_player: None,
    };
}
