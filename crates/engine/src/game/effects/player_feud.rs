//! CR 508.1d: two chosen players whose creatures must attack one another (The Brothers'
//! War).

use crate::types::ability::{
    ChosenGroupId, ContinuousModification, ControllerRef, Duration, EffectError, EffectKind,
    PlayerScope, ResolvedAbility, TargetFilter, TypedFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::statics::{RequiredDefender, StaticMode};

/// CR 611.2c: the requirement changes no characteristic, so it also covers the creatures
/// either player comes to control before it ends. CR 608.2b: with only one of the two
/// players still a legal target there is no other chosen player to attack.
pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let players = crate::game::targeting::live_declared_group_players(
        state,
        ability,
        ChosenGroupId::declared_player(0),
    );
    if let [one, other] = players.as_slice() {
        for (attacks, defends) in [(*one, *other), (*other, *one)] {
            state.add_transient_continuous_effect(
                ability.source_id,
                ability.controller,
                Duration::UntilNextTurnOf {
                    player: PlayerScope::Controller,
                },
                TargetFilter::Typed(
                    TypedFilter::creature()
                        .controller(ControllerRef::SpecificPlayer { id: attacks }),
                ),
                vec![ContinuousModification::AddStaticMode {
                    mode: StaticMode::MustAttackDefender {
                        defender: RequiredDefender::Fixed { player: defends },
                    },
                }],
                None,
            );
        }
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::from(&ability.effect),
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
