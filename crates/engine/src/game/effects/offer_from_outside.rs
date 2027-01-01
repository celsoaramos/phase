//! CR 400.11b + CR 608.2d: Resolver for `Effect::OfferFromOutside` — you pick two cards you
//! own with different names from outside the game, an opponent chooses one of them, and that
//! one goes to your hand (Extrapolate the Impossible).
//!
//! The cards are told apart by name, so every pick is a labelled choice. The rest waits as
//! that choice's continuation, carrying where it stands on the effect itself. The card not
//! chosen never came into the game.

use super::search_outside_game;
use crate::game::players;
use crate::types::ability::{
    ChoiceType, ChoiceValue, Effect, EffectError, EffectKind, ResolvedAbility, StandingOffer,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::player::PlayerId;
use crate::types::zones::Zone;

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::OfferFromOutside { standing } = &ability.effect else {
        return Err(EffectError::MissingParam("OfferFromOutside".to_string()));
    };
    let you = ability.controller;
    let mut offer = standing.as_deref().cloned().unwrap_or_default();
    if standing.is_some() {
        match state.last_named_choice.take() {
            Some(ChoiceValue::Player(opponent)) => offer.opponent = Some(opponent),
            Some(ChoiceValue::Label(name)) if offer.names.len() < 2 => offer.names.push(name),
            Some(ChoiceValue::Label(name)) => {
                if offer.names.contains(&name) {
                    put_into_hand(state, you, &name)?;
                }
                return finished(ability, events);
            }
            _ => return finished(ability, events),
        }
    }

    if offer.names.len() < 2 {
        let mut names: Vec<String> = outside_cards(state, you)
            .into_iter()
            .map(|(_, name)| name)
            .collect();
        names.sort();
        names.dedup();
        // "Exactly two": with only one name out there, nothing is revealed.
        if names.len() < 2 {
            return finished(ability, events);
        }
        names.retain(|name| !offer.names.contains(name));
        ask(
            state,
            ability,
            offer,
            you,
            ChoiceType::Labeled { options: names },
        );
        return Ok(());
    }

    let opponents = players::opponents(state, you);
    let opponent = match (offer.opponent, opponents.as_slice()) {
        (Some(opponent), _) => opponent,
        (None, []) => return finished(ability, events),
        (None, [only]) => *only,
        // CR 608.2d: which opponent chooses is up to you.
        (None, _) => {
            ask(
                state,
                ability,
                offer,
                you,
                ChoiceType::Opponent {
                    restriction: None,
                    distinctness: Default::default(),
                },
            );
            return Ok(());
        }
    };
    let options = offer.names.clone();
    offer.opponent = Some(opponent);
    ask(
        state,
        ability,
        offer,
        opponent,
        ChoiceType::Labeled { options },
    );
    Ok(())
}

fn finished(ability: &ResolvedAbility, events: &mut Vec<GameEvent>) -> Result<(), EffectError> {
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::OfferFromOutside,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}

/// The cards `player` could still bring in, each with its place in the sideboard.
fn outside_cards(state: &GameState, player: PlayerId) -> Vec<(usize, String)> {
    let Some(pool) = state.deck_pools.iter().find(|pool| pool.player == player) else {
        return Vec::new();
    };
    pool.current_sideboard
        .iter()
        .enumerate()
        .filter(|(index, entry)| {
            search_outside_game::available_sideboard_count(state, player, *index, entry.count) > 0
                && crate::game::ante::admits_face_from_outside_game(state, &entry.card)
        })
        .map(|(index, entry)| (index, entry.card.name.clone()))
        .collect()
}

fn put_into_hand(state: &mut GameState, player: PlayerId, name: &str) -> Result<(), EffectError> {
    let index = outside_cards(state, player)
        .into_iter()
        .find_map(|(index, card)| (card == name).then_some(index));
    if let Some(index) = index {
        search_outside_game::put_sideboard_entry_into_game(state, player, index, Zone::Hand)?;
    }
    Ok(())
}

fn ask(
    state: &mut GameState,
    ability: &ResolvedAbility,
    offer: StandingOffer,
    player: PlayerId,
    choice_type: ChoiceType,
) {
    let options = super::choose::compute_options(
        state,
        &choice_type,
        player,
        ability.source_id,
        None,
        None,
        &[],
    );
    let mut rest = ability.clone();
    rest.effect = Effect::OfferFromOutside {
        standing: Some(Box::new(offer)),
    };
    rest.sub_ability = None;
    super::append_to_pending_continuation(state, Some(Box::new(rest)));
    state.waiting_for = WaitingFor::NamedChoice {
        decision_subject_id: None,
        player,
        free_entry: choice_type.free_entry(),
        choice_type,
        options,
        source: None,
        persist_player: None,
    };
}
