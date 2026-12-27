use crate::game::printed_cards::{apply_card_face_to_object, install_copiable_values_as_base};
use crate::game::quantity::resolve_quantity_with_targets;
use crate::game::zones;
use crate::types::ability::{CardCopyTemplate, Effect, EffectError, EffectKind, ResolvedAbility};
use crate::types::card::CardFace;
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::{CardId, ObjectId};
use crate::types::zones::Zone;

/// What the copy takes its characteristics from (CR 707.2).
enum CopyIdentity {
    /// A registry face, for a card identified by name.
    Face(Box<CardFace>),
    /// The current copiable values of an object in the game.
    Object(Box<crate::types::ability::CopiableValues>),
}

/// CR 707.12 + CR 201.2a: create a copy of a card identified by NAME.
///
/// The named card need not be anywhere in the game, so there is no object to read
/// copiable values from (which is why `cast_copy_of_card.rs` cannot serve): the
/// copy is materialized from `state.card_face_registry`, the same registry
/// `conjure.rs` draws on for a card from outside the game.
///
/// The product is a COPY, not a conjured card. It is stamped `is_copy`, so the
/// CR 704.5e state-based action in `game::sba` removes it as soon as it is in any
/// zone but the stack or the battlefield. No SBA check runs during a resolution
/// (CR 608.2), so a following `CastFromZone { LastCreated }` in the same chain
/// still gets to cast it — and a copy nobody casts disappears on its own rather
/// than leaving a stray card in exile forever.
///
/// An unknown name creates nothing: a nameless, characteristic-less object would
/// be castable-looking and uncastable, which is worse than the effect doing
/// nothing visible.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let (name, template, destination, count) = match &ability.effect {
        Effect::CreateCardCopyByName {
            name,
            template,
            destination,
            count,
        } => (name.clone(), template.clone(), *destination, count.clone()),
        _ => {
            return Err(EffectError::MissingParam(
                "CreateCardCopyByName".to_string(),
            ))
        }
    };

    // CR 707.13: only a copy of a card defined by NAME is created outside the
    // game, in the staging zone. CR 707.12: a copy of an object is created in
    // the zone that object is in.
    let mut destination = destination;
    let mut created_outside_game = destination != Zone::Battlefield;
    let identity = match &template {
        // CR 707.12 + CR 707.2: a copy of an object in the game — "this card"
        // (Q, Stacking the Deck's exiled card), or the card "it"/"that card"
        // names (Kaervek, the Punisher; God-Eternal Kefnet) — read through its
        // current copiable values. The object is in the game, so the registry —
        // a scoped preload of statically named cards — is the wrong source.
        CardCopyTemplate::Object { of } => copied_object(state, ability, of).and_then(|object| {
            let zone = state.objects.get(&object)?.zone;
            // A copy is cast from where it is created: an object on the stack
            // or the battlefield has no zone to create a castable card copy
            // in, and a copy there would be a stack entry or a permanent the
            // instruction never made.
            if !matches!(
                zone,
                Zone::Hand | Zone::Graveyard | Zone::Exile | Zone::Library
            ) {
                return None;
            }
            destination = zone;
            created_outside_game = false;
            crate::game::layers::compute_current_copiable_values(state, object)
                .map(|values| CopyIdentity::Object(Box::new(values)))
        }),
        CardCopyTemplate::NamedCard => {
            // CR 201.4 + CR 608.2c: an absent literal name means "the card with
            // the chosen name" — the name THIS resolution's preceding
            // `Effect::Choose` named. Not the source's stored history: an
            // impossible choice (an exhausted closed domain, CR 609.3) names
            // nothing, so no earlier name may be reused, and a source that has
            // left the battlefield (CR 113.7a) stores nothing, yet its choice
            // still names a card.
            let card_name = name
                .clone()
                .or_else(|| state.named_card_name_this_resolution.clone());
            // The registry is keyed by lowercase name (see `conjure.rs`). A name
            // that is not in it is one the engine has no characteristics for.
            card_name
                .and_then(|card_name| {
                    state
                        .card_face_registry
                        .get(&card_name.to_lowercase())
                        .cloned()
                })
                .map(|face| CopyIdentity::Face(Box::new(face)))
        }
    };
    let Some(identity) = identity else {
        // Nothing was created: a following "cast the copy" must bind nothing,
        // never a referent left over from an earlier clause.
        state.last_created_token_ids = Vec::new();
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::CreateCardCopyByName,
            source_id: ability.source_id,
            subject: None,
        });
        return Ok(());
    };
    let copy_name = match &identity {
        CopyIdentity::Face(face) => face.name.clone(),
        CopyIdentity::Object(values) => values.name.clone(),
    };

    let copies = resolve_quantity_with_targets(state, &count, ability).max(0) as u32;
    let mut created_ids: Vec<ObjectId> = Vec::new();

    for _ in 0..copies {
        let obj_id = zones::create_object(
            state,
            CardId(0),
            ability.controller,
            copy_name.clone(),
            destination,
        );

        // CR 613.7d: an object receives a timestamp when it enters a zone; only a
        // battlefield entry draws one in this engine's staging. Taken before the
        // `get_mut` borrow.
        let entry_timestamp = (destination == Zone::Battlefield).then(|| state.next_timestamp());

        if let Some(obj) = state.objects.get_mut(&obj_id) {
            match &identity {
                CopyIdentity::Face(face) => apply_card_face_to_object(obj, face),
                CopyIdentity::Object(values) => install_copiable_values_as_base(obj, values),
            }
            // CR 707.12a: the copy is not represented by a card. `is_token` stays
            // false (it is a copy of a card, not a token — CR 704.5d and CR 704.5e
            // are different sweeps with different legal zones), and `is_copy` is
            // what CR 704.5e reads.
            obj.is_token = false;
            obj.is_copy = true;
            // CR 707.13 + CR 400.11: a named card's copy placed anywhere but the
            // battlefield is staged there for a following cast; it was created
            // outside the game, and the staging zone is never a cast origin. A
            // copy of an object (CR 707.12) is in its zone and cast from it.
            obj.created_outside_game = created_outside_game;

            if destination == Zone::Battlefield {
                obj.reset_for_battlefield_entry(
                    state.turn_number,
                    entry_timestamp.expect("battlefield entry draws a timestamp"),
                );
            }
        }

        if destination == Zone::Battlefield {
            crate::game::layers::mark_layers_entered(state, obj_id);
            // CR 400.7 + CR 608.2i: a copy created straight onto the battlefield is
            // a zone change from no zone, and enters-the-battlefield triggers have
            // to see it. Same authority `conjure.rs` routes through.
            crate::game::zones::record_and_emit_entry_from_no_zone(state, obj_id, events)
                .expect("copy object was just created");
        }

        created_ids.push(obj_id);
        events.push(GameEvent::CardCopyCreated {
            object_id: obj_id,
            name: copy_name.clone(),
        });
    }

    // ASSIGNS (never appends), matching every other object producer: the
    // same-chain "the copy" / "it" referent is what this resolution created, and a
    // publication left over from an earlier clause must not leak into it.
    // `CastFromZone { LastCreated }` is what reads this.
    state.last_created_token_ids = created_ids;

    events.push(GameEvent::EffectResolved {
        kind: EffectKind::CreateCardCopyByName,
        source_id: ability.source_id,
        subject: None,
    });

    Ok(())
}

/// CR 707.12 + CR 608.2c: the object a `CardCopyTemplate::Object` copy is made
/// of. `SelfRef` is the ability's source. `ParentTarget` is the object the
/// ability's own targets name; an ability with no object target reads the
/// object its trigger event names (`targeting::resolve_event_context_target`,
/// e.g. the revealed card of a first-draw reveal).
fn copied_object(
    state: &GameState,
    ability: &ResolvedAbility,
    of: &crate::types::ability::TargetFilter,
) -> Option<ObjectId> {
    use crate::types::ability::{TargetFilter, TargetRef};
    let object_of = |target: &TargetRef| match target {
        TargetRef::Object(id) => Some(*id),
        TargetRef::Player(_) => None,
    };
    if matches!(of, TargetFilter::SelfRef) {
        return state
            .objects
            .contains_key(&ability.source_id)
            .then_some(ability.source_id);
    }
    if matches!(of, TargetFilter::ParentTarget)
        && ability.targets.iter().any(|t| object_of(t).is_some())
    {
        if let Some(id) = ability
            .live_object_targets(state)
            .iter()
            .find_map(object_of)
        {
            return Some(id);
        }
        // CR 608.2b + CR 400.7j: an ability whose only target became illegal
        // does not resolve, so when the ability has ONE object target and it
        // is no longer the same object here, an earlier part of this same
        // effect moved it ("exile target card from your graveyard and copy
        // it" — Kaervek, the Punisher). Moved to a public zone, that part of
        // the effect can still find it; anywhere else it is a new object this
        // effect cannot name. With several targets a stale one may simply have
        // become illegal, which CR 608.2b leaves unaffected.
        let mut objects = ability.targets.iter().filter_map(object_of);
        return match (objects.next(), objects.next()) {
            (Some(id), None) => state
                .objects
                .get(&id)
                .is_some_and(|obj| matches!(obj.zone, Zone::Graveyard | Zone::Exile))
                .then_some(id),
            _ => None,
        };
    }
    match crate::game::targeting::resolve_event_context_target(state, of, ability.source_id)? {
        TargetRef::Object(id) if state.objects.contains_key(&id) => Some(id),
        _ => None,
    }
}
