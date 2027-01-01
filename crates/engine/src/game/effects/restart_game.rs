use crate::types::ability::{Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::events::GameEvent;
use crate::types::game_state::{GameState, PendingGameRestart};
use crate::types::identifiers::ObjectId;
use crate::types::zones::Zone;

/// CR 727.1: Restart the game (Karn Liberated).
///
/// A restarted game immediately ends and no player wins, loses or draws it
/// (CR 727.1). The effect records the restart and ends the game with no winner,
/// so the resolution stops here; the match transition builds the new game from
/// the record (`match_flow::handle_game_over_transition`). The cards the effect
/// exempts (CR 727.5) are read now, as the game ends, and the instructions after
/// this effect are carried to the new game, where they are followed just before
/// its first untap step (CR 727.4).
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::RestartGame { exempt } = &ability.effect else {
        return Err(EffectError::MissingParam("RestartGame".to_string()));
    };
    let exempt = exempt
        .as_ref()
        .map(|filter| exempt_cards(state, ability, filter))
        .unwrap_or_default();
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::RestartGame,
        source_id: ability.source_id,
        subject: None,
    });
    state.pending_game_restart = Some(Box::new(PendingGameRestart {
        controller: ability.controller,
        exempt,
        continuation: ability.sub_ability.clone(),
    }));
    // CR 727.1: the game ends now, with no winner and no loser.
    crate::game::elimination::end_game_for_restart(state, events);
    Ok(())
}

/// CR 727.5: the exiled cards the restart leaves where they are ("leaving in
/// exile all non-Aura permanent cards exiled with ~"). Only cards are exempt: a
/// card leaves the game with its owner's deck otherwise (CR 727.2).
fn exempt_cards(
    state: &GameState,
    ability: &ResolvedAbility,
    filter: &crate::types::ability::TargetFilter,
) -> Vec<ObjectId> {
    let ctx = crate::game::filter::FilterContext::from_ability(ability);
    // CR 607.2a: a pile filter reads the link store once for the scan.
    let pile = crate::game::filter::scan_linked_pile(state, filter, &ctx);
    let ctx = ctx.scoped_to(&pile);
    state
        .exile
        .iter()
        .copied()
        .filter(|&id| {
            state.objects.get(&id).is_some_and(|obj| {
                obj.is_card_population_member() && obj.is_represented_by_a_card()
            }) && crate::game::filter::matches_target_filter_for_zone(
                state,
                id,
                Zone::Exile,
                filter,
                &ctx,
            )
        })
        .collect()
}
