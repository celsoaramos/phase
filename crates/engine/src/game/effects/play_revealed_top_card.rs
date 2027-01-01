//! CR 401.5 + CR 118.9: the card just revealed may be played for free while it stays on top of
//! its library (Temporal Aperture).

use crate::types::ability::{
    AbilityCost, CardPlayMode, Comparator, ContinuousModification, ControllerRef, Duration,
    EffectError, EffectKind, FilterProp, QuantityExpr, QuantityRef, ResolvedAbility,
    StaticCondition, StaticDefinition, TargetFilter, TypedFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::mana::ManaCost;
use crate::types::statics::{CastCostMode, CastExtraCost, CastFrequency, StaticMode};
use crate::types::zones::Zone;

/// Both statics name the revealed card itself, so a card that covers it is neither revealed
/// nor playable. They sit on the source: the effect ends early if the source leaves play.
pub(super) fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    if let Some(card) = state.last_revealed_ids.first().copied() {
        let that_card = TargetFilter::SpecificObject { id: card };
        let play = StaticDefinition::new(StaticMode::TopOfLibraryCastPermission {
            library: ControllerRef::You,
            mana_spend_permission: None,
            play_mode: CardPlayMode::Play,
            frequency: CastFrequency::Unlimited,
            extra_cost: Some(CastExtraCost {
                cost: AbilityCost::Mana {
                    cost: ManaCost::zero(),
                },
                mode: CastCostMode::Alternative,
            }),
            enters_modifications: Default::default(),
            enters_with_counter: None,
            when_used: None,
            timing_permission: None,
        })
        .affected(that_card.clone());
        let on_top = TargetFilter::And {
            filters: vec![
                that_card,
                TargetFilter::Typed(TypedFilter::card().properties(vec![
                    FilterProp::InZone {
                        zone: Zone::Library,
                    },
                    FilterProp::TopOfLibrary,
                ])),
            ],
        };
        let reveal = StaticDefinition::new(StaticMode::RevealTopOfLibrary { all_players: false })
            .condition(StaticCondition::QuantityComparison {
                lhs: QuantityExpr::Ref {
                    qty: QuantityRef::ObjectCount { filter: on_top },
                },
                comparator: Comparator::GE,
                rhs: QuantityExpr::Fixed { value: 1 },
            });
        state.add_transient_continuous_effect(
            ability.source_id,
            ability.controller,
            Duration::UntilEndOfTurn,
            TargetFilter::SpecificObject {
                id: ability.source_id,
            },
            [play, reveal]
                .into_iter()
                .map(|definition| ContinuousModification::GrantStaticAbility {
                    definition: Box::new(definition),
                })
                .collect(),
            None,
        );
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::from(&ability.effect),
        source_id: ability.source_id,
        subject: None,
    });
    Ok(())
}
