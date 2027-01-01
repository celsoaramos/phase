use crate::game::filter::{matches_target_filter, FilterContext};
use crate::game::game_object::ObjectIncarnationRefExt;
use crate::game::targeting::resolve_tracked_set_sentinel;
use crate::types::ability::{
    ChosenAttribute, Effect, EffectError, RememberRetention, RememberedAs, ResolvedAbility,
    TargetFilter,
};
use crate::types::events::GameEvent;
use crate::types::game_state::GameState;
use crate::types::identifiers::{ObjectId, ObjectIncarnationRef};

/// CR 608.2c + CR 613.1f: `Effect::RememberCard` — record the card chosen by a
/// preceding selection (typically `ChooseFromZone`) onto the resolving ability's
/// SOURCE as `ChosenAttribute::Card`. The companion Layer-6 static grant ("[this]
/// has all activated and triggered abilities of the last chosen card" — Koh, the
/// Face Stealer) then reads it via `TargetFilter::ChosenCard`.
///
/// Composable building block: `ChooseFromZone` owns the choice UI / zone search
/// and publishes its pick to the resolution chain's tracked set; this effect is
/// the persistent writer. The `target` filter names the chosen object(s) — Koh
/// passes `TrackedSet { id: TrackedSetId(0) }`, the sentinel for "the most recent
/// tracked set", bound here via [`resolve_tracked_set_sentinel`].
///
/// "The last chosen card" is singular: with `RememberRetention::Replace`
/// exactly one `ChosenAttribute::Card` is stored, replacing any prior one
/// (replace-on-rechoose), so the grant always tracks the single latest choice.
/// `RememberRetention::Accumulate` keeps every record instead, for a linked
/// reader that names each object its paired ability affected (CR 607.1 — "the
/// Borg assimilated with this Saga"). Storing it in `chosen_attributes` means it is
/// cleared automatically when the source changes zones (CR 400.7), which is
/// exactly the lifetime Koh's grant requires.
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    _events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::RememberCard {
        target,
        retention,
        remembered_as,
    } = &ability.effect
    else {
        return Ok(());
    };
    // CR 614.12 + CR 702.82a: the devour body runs as part of its source's own
    // entry, so the incarnation the replacement captured can predate that
    // entry; the record belongs to the permanent that just entered. Every other
    // record follows CR 400.7: a source that left and returned is a new object,
    // so an ability from its earlier existence must not write onto it.
    let source_holds_record = match remembered_as {
        RememberedAs::Devoured => state
            .objects
            .get(&ability.source_id)
            .is_some_and(|source| source.zone == crate::types::zones::Zone::Battlefield),
        RememberedAs::Chosen => ability.source_is_current(state),
    };
    if !source_holds_record {
        return Ok(());
    }

    if matches!(retention, RememberRetention::KeepLatest) {
        keep_latest_record(state, ability.source_id);
        return Ok(());
    }

    // CR 608.2c: bind the `TrackedSetId(0)` sentinel to the resolution chain's
    // published pick (the cards chosen by the preceding `ChooseFromZone`).
    let resolved = resolve_tracked_set_sentinel(state, target.clone());
    let mut chosen: Vec<ObjectId> = if matches!(resolved, TargetFilter::ParentTarget) {
        // CR 608.2c + CR 607.1: "it" — the object the preceding instruction of
        // this ability affected (an `assimilate`d permanent), carried as the
        // resolving ability's object target.
        super::effect_object_targets(&resolved, &ability.targets)
    } else {
        let ctx = FilterContext::from_source(state, ability.source_id);
        // CR 607.2a: a pile filter's direct `ExiledBySource` membership reads the link store once for this scan, not per object.
        let pile = crate::game::filter::scan_linked_pile(state, &resolved, &ctx);
        let ctx = ctx.scoped_to(&pile);
        state
            .objects
            .keys()
            .copied()
            .filter(|&id| matches_target_filter(state, id, &resolved, &ctx))
            .collect()
    };
    // Deterministic order so a (degenerate) multi-pick records the most recent.
    chosen.sort_unstable_by_key(|id| id.0);
    if matches!(remembered_as, RememberedAs::Devoured) {
        record_devoured(state, ability.source_id, &chosen);
        return Ok(());
    }

    let Some(&card_id) = chosen.last() else {
        // No card was chosen (e.g. an empty exile pool) — nothing to remember.
        return Ok(());
    };

    // CR 400.7: pin the chosen object's exact incarnation while it is still
    // live — a later object reusing this `ObjectId` after a zone change is a
    // new object and must not satisfy the reader. Captured before the mutable
    // source borrow below.
    let pin = ObjectIncarnationRef::from_object(&state.objects[&card_id]);

    if let Some(src) = state.objects.get_mut(&ability.source_id) {
        match retention {
            // Replace-on-rechoose (CR 608.2c "the last chosen card"): a fresh
            // choice supersedes the prior one.
            RememberRetention::Replace => src
                .chosen_attributes
                .retain(|a| !matches!(a, ChosenAttribute::Card(_))),
            // CR 607.1: the linked reader names every object recorded this way
            // (a copied chapter I assimilates two creatures; chapter III returns
            // both), so the record joins the earlier ones.
            RememberRetention::Accumulate | RememberRetention::KeepLatest => {}
        }
        // `chosen_attributes` is cleared on zone change.
        let record = ChosenAttribute::Card(pin);
        if !src.chosen_attributes.contains(&record) {
            src.chosen_attributes.push(record);
        }
    }

    // CR 613.1f: the companion static grant reads `ChosenAttribute::Card` at layer
    // evaluation, which may have already run this turn — re-run so the grant takes
    // effect immediately.
    crate::game::layers::mark_layers_full(state);
    Ok(())
}

/// CR 608.2c: "the last chosen card" — records are filed in the order the choices
/// were made, so the last one is the latest choice.
fn keep_latest_record(state: &mut GameState, source_id: ObjectId) {
    let Some(source) = state.objects.get_mut(&source_id) else {
        return;
    };
    let latest = source
        .chosen_attributes
        .iter()
        .rposition(|attribute| matches!(attribute, ChosenAttribute::Card(_)));
    let mut index = 0;
    source.chosen_attributes.retain(|attribute| {
        let keep = !matches!(attribute, ChosenAttribute::Card(_)) || Some(index) == latest;
        index += 1;
        keep
    });
    crate::game::layers::mark_layers_full(state);
}

/// CR 702.82b + CR 400.7: file every permanent the devour sacrifice took as one
/// `ChosenAttribute::Devoured` record on the devouring permanent. Each record is
/// that permanent's sacrifice-time snapshot (the latest sacrifice record for its
/// id this turn), so "<quality> it devoured" reads what it was on the
/// battlefield — a devoured token included, which no longer exists to be read.
/// Each devoured permanent is one record, so all of them are kept.
fn record_devoured(state: &mut GameState, devourer: ObjectId, devoured: &[ObjectId]) {
    let records: Vec<ChosenAttribute> = devoured
        .iter()
        .filter_map(|&id| {
            state
                .sacrificed_permanents_this_turn
                .iter()
                .rev()
                .find(|record| record.object_id == id)
                .map(|record| ChosenAttribute::Devoured(Box::new(record.clone())))
        })
        .collect();
    if records.is_empty() {
        return;
    }
    if let Some(source) = state.objects.get_mut(&devourer) {
        for record in records {
            if !source.chosen_attributes.contains(&record) {
                source.chosen_attributes.push(record);
            }
        }
    }
    // CR 613.1f: a static reading the records ("has flying and trample if it
    // devoured a creature", Hellkite Hatchling) is evaluated in the layers.
    crate::game::layers::mark_layers_full(state);
}
