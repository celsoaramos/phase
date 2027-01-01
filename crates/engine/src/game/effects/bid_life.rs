//! CR 608.2d + CR 101.4: Resolver for `Effect::BidLife` — "You start the bidding with a
//! bid of 1. In turn order, each player may top the high bid. The bidding ends if the high
//! bid stands. The high bidder loses life equal to the high bid." (Mages' Contest, Illicit
//! Auction, Pain's Reward).
//!
//! Each bid is one labelled choice of the resolving ability. The rest of the bidding waits
//! as that choice's continuation, carrying where it stands on the effect itself.

use crate::game::ability_utils::build_resolved_from_def_with_chain_root;
use crate::game::players;
use crate::types::ability::{
    BidPrize, BidRivals, ChoiceType, ChoiceValue, Effect, EffectError, EffectKind, ResolvedAbility,
    StandingBid, TargetFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, WaitingFor};
use crate::types::player::PlayerId;

const PASS: &str = "Pass";

pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::BidLife {
        rivals,
        opening,
        standing,
        ..
    } = &ability.effect
    else {
        return Err(EffectError::MissingParam("BidLife".to_string()));
    };
    let bidders = bidders(state, ability, *rivals);
    let you = ability.controller;
    let (high, last) = match standing {
        None => match opening {
            Some(bid) => ((you, *bid), you),
            None => {
                let bids = (0..=highest_sensible_bid(state, &bidders)).map(|bid| bid.to_string());
                ask(state, ability, you, None, bids.collect());
                return Ok(());
            }
        },
        Some(StandingBid { high, asked }) => {
            let bid = match state.last_named_choice.take() {
                Some(ChoiceValue::Label(answer)) => answer.parse::<u32>().ok(),
                _ => None,
            };
            let high = match (*high, bid) {
                (Some((bidder, high)), Some(bid)) if bid <= high => (bidder, high),
                (_, Some(bid)) => (*asked, bid),
                (Some(high), None) => high,
                (None, None) => (*asked, 0),
            };
            (high, *asked)
        }
    };

    // CR 800.4a: a player who left bids no more; the turn passes them by.
    let mut next = players::next_player_in_turn_order(state, last);
    for _ in 0..state.players.len() {
        if bidders.contains(&next) {
            break;
        }
        next = players::next_player_in_turn_order(state, next);
    }
    if next != high.0 && bidders.contains(&next) {
        // CR 119.3: life lost this way isn't paid, so a bidder may bid more than they have.
        let least = high.1.saturating_add(1);
        let most = highest_sensible_bid(state, &bidders).max(least);
        let options = std::iter::once(PASS.to_string())
            .chain((least..=most).map(|bid| bid.to_string()))
            .collect();
        ask(state, ability, next, Some(high), options);
        return Ok(());
    }
    finish(state, ability, high, events)
}

/// One more than the highest life total among the bidders. Nobody could afford it, so a
/// list that ends there leaves out no bid that could make a difference; when the high bid
/// has already passed it, the next bid up is still offered.
fn highest_sensible_bid(state: &GameState, bidders: &[PlayerId]) -> u32 {
    state
        .players
        .iter()
        .filter(|seat| bidders.contains(&seat.id))
        .map(|seat| u32::try_from(seat.life).unwrap_or(0))
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

/// The players still in the game who take part, the ability's controller among them.
fn bidders(state: &GameState, ability: &ResolvedAbility, rivals: BidRivals) -> Vec<PlayerId> {
    let mut bidders = players::apnap_order(state);
    if rivals == BidRivals::TargetController {
        let rival = super::resolve_player_for_context_ref(
            state,
            ability,
            &TargetFilter::ParentTargetController,
        );
        bidders.retain(|player| *player == ability.controller || Some(*player) == rival);
    }
    bidders
}

fn ask(
    state: &mut GameState,
    ability: &ResolvedAbility,
    asked: PlayerId,
    high: Option<(PlayerId, u32)>,
    options: Vec<String>,
) {
    let mut rest = ability.clone();
    if let Effect::BidLife { standing, .. } = &mut rest.effect {
        *standing = Some(StandingBid { high, asked });
    }
    rest.sub_ability = None;
    super::append_to_pending_continuation(state, Some(Box::new(rest)));
    let choice_type = ChoiceType::Labeled {
        options: options.clone(),
    };
    state.waiting_for = WaitingFor::NamedChoice {
        decision_subject_id: None,
        player: asked,
        free_entry: choice_type.free_entry(),
        choice_type,
        options,
        source: None,
        persist_player: None,
    };
}

/// CR 608.2c: the high bidder loses the life, then follows the last instruction.
fn finish(
    state: &mut GameState,
    ability: &ResolvedAbility,
    (winner, bid): (PlayerId, u32),
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::BidLife {
        winner_effect,
        prize_for,
        ..
    } = &ability.effect
    else {
        return Ok(());
    };
    let mut loss = ability.clone();
    loss.effect = Effect::LoseLife {
        amount: crate::types::ability::QuantityExpr::Fixed {
            value: i32::try_from(bid).unwrap_or(i32::MAX),
        },
        target: None,
    };
    loss.sub_ability = None;
    if *prize_for == BidPrize::HighBidder || winner == ability.controller {
        let mut prize = build_resolved_from_def_with_chain_root(
            winner_effect,
            ability.source_id,
            ability.controller,
            ability.context.chain_root_targets.clone(),
        );
        prize.sub_link = crate::types::ability::SubAbilityLink::SequentialSibling;
        loss.sub_ability = Some(Box::new(prize));
    }
    // The high bidder is who the last instruction speaks of, as if it were their own.
    loss.set_original_controller_recursive(winner);
    loss.set_controller_recursive(winner);
    loss.set_scoped_player_recursive(winner);
    super::resolve_ability_chain(state, &loss, events, 1)?;
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::BidLife,
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
