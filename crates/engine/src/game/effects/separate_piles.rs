//! CR 700.3 + CR 608: Pile-separation primitive — partition objects into two
//! piles, another player chooses one, sub-effect applies.
//!
//! Per CR 700.3b, a pile is not a `GameObject`; it is a transient
//! `im::Vector<ObjectId>` ledger that lives on the [`WaitingFor`] until the
//! chooser picks a side. Per CR 700.3c, partitioned objects do not leave
//! their zone during the partition/choice steps — only the final sub-effect
//! acts on them. Per CR 700.3a the partition is exhaustive and disjoint
//! (pile B is derived as `eligible \ pile_a`) and per CR 700.3d either pile
//! may be empty.
//!
//! This module follows the Vote interactive-queue pattern: build an
//! APNAP-ordered subject queue, park on a dedicated `WaitingFor` for the
//! first subject, and process advance/transition in
//! `engine_resolution_choices.rs`. The chosen-pile sub-effect is fanned out
//! from the choice handler.

use crate::game::players::apnap_order_from;
use crate::types::ability::{
    Effect, EffectError, EffectKind, PilePartitioner, PilePick, PileSource, PlayerScope,
    ResolvedAbility, VoterScope,
};
use crate::types::events::GameEvent;
use crate::types::game_state::{
    GameState, PendingPileChoices, PileChooser, PileResult, PileSide, WaitingFor,
};
use crate::types::identifiers::ObjectId;
use crate::types::player::PlayerId;

/// CR 700.3 + CR 101.4: Initiate a pile-separation effect. Dispatches on
/// `pile_source` to either the battlefield path (Make an Example) or the
/// revealed-from-library-top path (Fact or Fiction).
pub fn resolve(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let Effect::SeparateIntoPiles {
        partition_subject,
        object_filter,
        chooser,
        chosen_pile_effect,
        pile_source,
        unchosen_pile_effect,
        layout,
        partitioner,
    } = &ability.effect
    else {
        return Err(EffectError::InvalidParam(
            "separate_piles::resolve called with non-SeparateIntoPiles effect".into(),
        ));
    };

    let controller = ability.controller;
    let chooser_id = resolve_chooser(state, ability, chooser.clone()).unwrap_or(controller);
    // CR 102.2: in the chooser position `Opponent` names an opponent of the
    // SUBJECT, picked by that subject ("one of their piles is chosen by one of
    // their opponents of their choice"), so there is no single chooser here.
    let chooser_rule = match (layout.pick, chooser) {
        // "chooses one of their piles at random": no player decides.
        (PilePick::AtRandom, _) => PileChooser::AtRandom,
        (PilePick::Chosen, PlayerScope::Opponent { .. }) => PileChooser::OpponentOfSubject,
        // CR 700.3: "that player chooses one" / "the pile of their choice" —
        // the player whose objects were separated picks among them.
        (PilePick::Chosen, PlayerScope::ScopedPlayer) => PileChooser::OwnerOfPile,
        (PilePick::Chosen, _) => PileChooser::Fixed,
    };

    match pile_source {
        PileSource::Battlefield | PileSource::Graveyard => resolve_battlefield(
            state,
            ability,
            events,
            *pile_source,
            *partitioner,
            partition_subject,
            object_filter,
            chooser_id,
            chooser_rule,
            layout.count,
            chosen_pile_effect,
            unchosen_pile_effect,
        ),
        PileSource::RevealedFromLibraryTop { count } => resolve_revealed_from_library_top(
            state,
            ability,
            events,
            *count,
            partition_subject,
            chooser_id,
            chooser_rule,
            chosen_pile_effect,
            unchosen_pile_effect,
        ),
        PileSource::LookedAtLibraryTop { count } => {
            resolve_looked_at_library_top(
                state,
                ability,
                events,
                *count,
                chooser_id,
                chooser_rule,
                chosen_pile_effect,
                unchosen_pile_effect,
            );
            Ok(())
        }
        PileSource::ExiledThisWayByFacing | PileSource::ExiledThisWayInOrder { .. } => {
            resolve_piles_already_exiled(
                state,
                ability,
                events,
                *pile_source,
                chooser_id,
                chooser_rule,
                chosen_pile_effect,
                unchosen_pile_effect,
            )
        }
        PileSource::ExiledThisWay => resolve_exiled_this_way(
            state,
            ability,
            events,
            partition_subject,
            chooser_id,
            chooser_rule,
            chosen_pile_effect,
            unchosen_pile_effect,
        ),
    }
}

/// CR 700.3 + CR 700.3c: Battlefield pile source — the Make an Example path —
/// and its graveyard sibling (Death or Glory): each subject's objects are the
/// permanents that player controls, or the cards in that player's graveyard.
#[allow(clippy::too_many_arguments)]
fn resolve_battlefield(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
    pile_source: PileSource,
    partitioner: PilePartitioner,
    partition_subject: &VoterScope,
    object_filter: &crate::types::ability::TargetFilter,
    chooser_id: PlayerId,
    chooser_rule: PileChooser,
    pile_count: u8,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: &Option<Box<crate::types::ability::AbilityDefinition>>,
) -> Result<(), EffectError> {
    let controller = ability.controller;

    // CR 700.3 + CR 115.1: each entry is (partitioner, whose permanents). The
    // subject normally partitions their own objects; under
    // `TargetPlayerByController` (Liliana of the Veil −6) or a `Controller`
    // partitioner (Fight or Flight, Stand or Fall) the controller partitions
    // the subject's.
    let partitioner_of = |owner: PlayerId| match (partition_subject, partitioner) {
        (VoterScope::TargetPlayerByController, _) | (_, PilePartitioner::Controller) => controller,
        _ => owner,
    };
    let in_game = |pid: &PlayerId| {
        state
            .players
            .iter()
            .any(|p| p.id == *pid && !p.is_eliminated)
    };
    let subjects: Vec<(PlayerId, PlayerId)> = match partition_subject {
        VoterScope::TargetPlayerByController => ability
            .targets
            .iter()
            .find_map(|t| match t {
                crate::types::ability::TargetRef::Player(pid) => Some(*pid),
                _ => None,
            })
            .filter(in_game)
            .map(|owner| vec![(partitioner_of(owner), owner)])
            .unwrap_or_default(),
        // CR 700.3: "that player" — the one player the enclosing scope names.
        VoterScope::ScopedPlayer => crate::game::filter::controller_ref_player(
            state,
            ability.source_id,
            Some(controller),
            Some(ability),
            &crate::types::ability::ControllerRef::ScopedPlayer,
        )
        .filter(in_game)
        .map(|owner| vec![(partitioner_of(owner), owner)])
        .unwrap_or_default(),
        // CR 101.4: APNAP order starting at the active player; CR 800.4f drops
        // eliminated players.
        _ => apnap_order_from(state, None, controller)
            .into_iter()
            .filter(|pid| match partition_subject {
                // CR 800.4g: `EachOpponent` excludes the controller.
                VoterScope::EachOpponent | VoterScope::AnOpponent => *pid != controller,
                VoterScope::AllPlayers => true,
                // CR 700.3: the controller separates their own permanents.
                VoterScope::Controller => *pid == controller,
                // Choice scopes, never a pile-separation subject; the
                // single-player subjects are read above.
                VoterScope::ControllerLabels
                | VoterScope::TargetPlayerByController
                | VoterScope::ScopedPlayer
                | VoterScope::ControllerAndTargetPlayer => false,
            })
            .map(|pid| (partitioner_of(pid), pid))
            .collect(),
    };

    // CR 700.3 + CR 700.3c: Compute each subject's eligible objects.
    let ctx = crate::game::filter::FilterContext::from_ability(ability);
    let mut subject_pools: Vec<(PlayerId, crate::im::Vector<ObjectId>)> = subjects
        .into_iter()
        .map(|(pid, owner)| {
            // CR 404.1 + CR 700.3c: graveyard cards are grouped where they are,
            // in graveyard order; battlefield objects are the ones `owner`
            // controls.
            let candidates: Vec<ObjectId> = match pile_source {
                PileSource::Graveyard => state
                    .players
                    .iter()
                    .find(|p| p.id == owner)
                    .map(|p| p.graveyard.iter().copied().collect())
                    .unwrap_or_default(),
                _ => state.battlefield.iter().copied().collect(),
            };
            let pool: crate::im::Vector<ObjectId> = candidates
                .into_iter()
                .filter(|id| {
                    state.objects.get(id).is_some_and(|obj| {
                        let in_scope = match pile_source {
                            PileSource::Graveyard => {
                                obj.zone == crate::types::zones::Zone::Graveyard
                            }
                            _ => obj.controller == owner,
                        };
                        in_scope
                            && !obj.is_emblem
                            && crate::game::filter::matches_target_filter(
                                state,
                                *id,
                                object_filter,
                                &ctx,
                            )
                    })
                })
                .collect();
            (pid, pool)
        })
        .collect();

    // CR 700.3d: Subjects with zero eligible objects are recorded as empty
    // partitions and skipped.
    let mut completed: crate::im::Vector<PileResult> = crate::im::Vector::new();
    while let Some((pid, pool)) = subject_pools.first() {
        if pool.is_empty() {
            completed.push_back(empty_partition(*pid, pile_count));
            subject_pools.remove(0);
        } else {
            break;
        }
    }

    if subject_pools.is_empty() {
        // CR 700.3d: every pile is empty, so the picked piles hold nothing.
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::SeparateIntoPiles,
            source_id: ability.source_id,
            subject: None,
        });
        return Ok(());
    }

    let (first_subject, first_pool) = subject_pools.remove(0);
    let remaining_subjects: crate::im::Vector<(PlayerId, crate::im::Vector<ObjectId>)> =
        subject_pools.into_iter().collect();

    state.waiting_for = WaitingFor::SeparatePilesPartition {
        player: first_subject,
        eligible: first_pool,
        remaining_subjects,
        completed,
        chooser: chooser_id,
        chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
        unchosen_pile_effect: unchosen_pile_effect.clone(),
        source_id: ability.source_id,
        pile_source,
        chooser_rule,
        pile_count,
        set_aside: crate::im::Vector::new(),
    };

    Ok(())
}

/// CR 700.3d: the partition of a subject with nothing to separate — every one
/// of its `pile_count` piles is empty.
fn empty_partition(subject: PlayerId, pile_count: u8) -> PileResult {
    let mut result = PileResult::two(subject, crate::im::Vector::new(), crate::im::Vector::new());
    result.further_piles = (2..pile_count).map(|_| crate::im::Vector::new()).collect();
    result
}

/// CR 700.3a: record one pile the subject set aside from `eligible`. Returns
/// the finished partition once the last pile (what remains) is formed, or the
/// still-open state — the piles set aside so far and what is left to separate.
pub(crate) fn set_aside_pile(
    subject: PlayerId,
    pile_count: u8,
    mut set_aside: crate::im::Vector<crate::im::Vector<ObjectId>>,
    pile: crate::im::Vector<ObjectId>,
    remaining: crate::im::Vector<ObjectId>,
) -> Result<PileResult, PartitionInProgress> {
    set_aside.push_back(pile);
    // CR 700.3a: the last pile is everything not set aside.
    if set_aside.len() + 1 < usize::from(pile_count.max(2)) {
        return Err(PartitionInProgress {
            set_aside,
            remaining,
        });
    }
    set_aside.push_back(remaining);
    let pile_a = set_aside.pop_front().unwrap_or_default();
    let pile_b = set_aside.pop_front().unwrap_or_default();
    let mut result = PileResult::two(subject, pile_a, pile_b);
    result.further_piles = set_aside;
    Ok(result)
}

/// A subject's partition with more piles still to set aside.
pub(crate) struct PartitionInProgress {
    pub set_aside: crate::im::Vector<crate::im::Vector<ObjectId>>,
    pub remaining: crate::im::Vector<ObjectId>,
}

/// CR 700.3: "each player chooses one of their piles at random" — pick one
/// pile of each completed partition uniformly at random with the game's seeded
/// RNG (replay-deterministic). Returns the picked pile's index per partition.
fn pick_piles_at_random(
    state: &mut GameState,
    completed: &crate::im::Vector<PileResult>,
) -> Vec<usize> {
    use rand::Rng;
    completed
        .iter()
        .map(|result| {
            let pile_count = result.piles().count();
            state
                .rng
                .draw(crate::types::game_state::RandomDraw::Outcome)
                .random_range(0..pile_count)
        })
        .collect()
}

/// CR 700.3 + CR 608.2d: RevealedFromLibraryTop pile source — the Fact or Fiction
/// path. Reveal top N cards, an opponent separates them into two piles, controller
/// chooses one pile. Under a `Controller` partition subject the controller
/// separates them and an opponent chooses (Steam Augury).
#[allow(clippy::too_many_arguments)]
fn resolve_revealed_from_library_top(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
    count: u32,
    partition_subject: &VoterScope,
    chooser_id: PlayerId,
    chooser_rule: PileChooser,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: &Option<Box<crate::types::ability::AbilityDefinition>>,
) -> Result<(), EffectError> {
    let controller = ability.controller;

    // CR 609.3: If an effect attempts to do something impossible, it does only as much as possible.
    let player = state
        .players
        .iter()
        .find(|p| p.id == controller)
        .ok_or(EffectError::PlayerNotFound)?;
    let reveal_count = (count as usize).min(state.library_of(player.id).len());

    if reveal_count == 0 {
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::SeparateIntoPiles,
            source_id: ability.source_id,
            subject: None,
        });
        return Ok(());
    }

    let revealed_ids: Vec<ObjectId> = state
        .library_of(player.id)
        .iter()
        .take(reveal_count)
        .copied()
        .collect();

    // CR 701.20a: Mark cards as revealed and emit CardsRevealed event.
    for &card_id in &revealed_ids {
        state.revealed_cards.insert(card_id);
    }
    state.last_revealed_ids = revealed_ids.clone();
    let card_names: Vec<String> = revealed_ids
        .iter()
        .filter_map(|id| state.objects.get(id).map(|o| o.name.clone()))
        .collect();
    events.push(GameEvent::CardsRevealed {
        player: controller,
        occurrences: state.disclosed_occurrences(&revealed_ids),
        card_ids: revealed_ids.clone(),
        card_names,
    });

    // CR 608.2d + CR 700.3: "An opponent" — the controller chooses which opponent
    // performs the partition. With a single opponent the choice is trivial. A CHOICE,
    // not a target (CR 115.10a): existence authority only, no targeting exclusions.
    // `p.id != controller` stays — opponent SCOPE, not legality.
    let candidates: Vec<PlayerId> = state
        .players
        .iter()
        .filter(|p| {
            p.id != controller && crate::game::players::player_exists_for_choice(state, p.id)
        })
        .map(|p| p.id)
        .collect();

    let eligible: crate::im::Vector<ObjectId> = revealed_ids.into_iter().collect();

    let ps = PileSource::RevealedFromLibraryTop { count };
    // CR 700.3 + CR 608.2d: "separate them into two piles. An opponent chooses
    // one of those piles" (Steam Augury, Intrude on the Mind) — the controller
    // partitions; under `OpponentOfSubject` the controller then picks which
    // opponent chooses.
    if matches!(partition_subject, VoterScope::Controller) {
        state.waiting_for = WaitingFor::SeparatePilesPartition {
            player: controller,
            eligible,
            remaining_subjects: crate::im::Vector::new(),
            completed: crate::im::Vector::new(),
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: ps,
            chooser_rule,
            pile_count: 2,
            set_aside: Default::default(),
        };
        return Ok(());
    }
    if candidates.len() >= 2 {
        // Multiplayer: surface a choice prompt for the controller.
        state.waiting_for = WaitingFor::SeparatePilesChooseOpponent {
            player: controller,
            candidates,
            eligible,
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: ps,
            pending_choices: None,
        };
    } else {
        // Two-player game: single opponent, no decision needed.
        let partitioner = candidates.into_iter().next().unwrap_or(controller);
        state.waiting_for = WaitingFor::SeparatePilesPartition {
            player: partitioner,
            eligible,
            remaining_subjects: crate::im::Vector::new(),
            completed: crate::im::Vector::new(),
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: ps,
            chooser_rule: PileChooser::Fixed,
            pile_count: 2,
            set_aside: Default::default(),
        };
    }

    Ok(())
}

/// CR 700.3 + CR 607.2a: ExiledThisWay pile source — the Boneyard Parley
/// path. The eligible set is derived from `exile_links` keyed on the
/// ability's source, which were populated by the preceding exile instruction
/// in the same resolution chain.
#[allow(clippy::too_many_arguments)]
fn resolve_exiled_this_way(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
    partition_subject: &VoterScope,
    chooser_id: PlayerId,
    chooser_rule: PileChooser,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: &Option<Box<crate::types::ability::AbilityDefinition>>,
) -> Result<(), EffectError> {
    let controller = ability.controller;

    // CR 607.2a: Collect cards exiled by this source during the current
    // resolution chain. The preceding exile instruction populates
    // `exile_links` before the pile step runs.
    let eligible: crate::im::Vector<ObjectId> =
        crate::game::players::linked_exile_cards_for_source(state, ability.source_id)
            .iter()
            .map(|entry| entry.exiled_id)
            .collect();

    if eligible.is_empty() {
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::SeparateIntoPiles,
            source_id: ability.source_id,
            subject: None,
        });
        return Ok(());
    }

    // CR 700.3 + CR 608.2d: "separate them into two piles. An opponent chooses
    // one of those piles" (Split the Spoils) — the controller partitions; under
    // `OpponentOfSubject` the controller then picks which opponent chooses.
    if matches!(partition_subject, VoterScope::Controller) {
        state.waiting_for = WaitingFor::SeparatePilesPartition {
            player: controller,
            eligible,
            remaining_subjects: crate::im::Vector::new(),
            completed: crate::im::Vector::new(),
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: PileSource::ExiledThisWay,
            chooser_rule,
            pile_count: 2,
            set_aside: Default::default(),
        };
        return Ok(());
    }

    // CR 608.2d + CR 700.3: "An opponent" — the controller chooses which
    // opponent performs the partition (trivial in two-player). A CHOICE, not a target
    // (CR 115.10a): existence authority only. The SECOND pile-source mint of this
    // variant; it must narrow identically to the `RevealedFromLibraryTop` mint above.
    let candidates: Vec<PlayerId> = state
        .players
        .iter()
        .filter(|p| {
            p.id != controller && crate::game::players::player_exists_for_choice(state, p.id)
        })
        .map(|p| p.id)
        .collect();

    if candidates.len() >= 2 {
        state.waiting_for = WaitingFor::SeparatePilesChooseOpponent {
            player: controller,
            candidates,
            eligible,
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: PileSource::ExiledThisWay,
            pending_choices: None,
        };
    } else {
        let partitioner = candidates.into_iter().next().unwrap_or(controller);
        state.waiting_for = WaitingFor::SeparatePilesPartition {
            player: partitioner,
            eligible,
            remaining_subjects: crate::im::Vector::new(),
            completed: crate::im::Vector::new(),
            chooser: chooser_id,
            chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
            unchosen_pile_effect: unchosen_pile_effect.clone(),
            source_id: ability.source_id,
            pile_source: PileSource::ExiledThisWay,
            chooser_rule: PileChooser::Fixed,
            pile_count: 2,
            set_aside: Default::default(),
        };
    }

    Ok(())
}

/// CR 700.3 + CR 701.20e: LookedAtLibraryTop pile source — the Riddles in the
/// Dark path. Only the controller sees the cards while separating them; the
/// face-up pile (pile B) is shown to everyone by [`show_face_up_pile`] once the
/// partition is submitted.
#[allow(clippy::too_many_arguments)]
fn resolve_looked_at_library_top(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
    count: u32,
    chooser_id: PlayerId,
    chooser_rule: PileChooser,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: &Option<Box<crate::types::ability::AbilityDefinition>>,
) {
    let controller = ability.controller;
    // CR 609.3: a library with fewer cards is looked at whole.
    let cards: Vec<ObjectId> = state
        .library_of(controller)
        .iter()
        .take(count as usize)
        .copied()
        .collect();
    if cards.is_empty() {
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::SeparateIntoPiles,
            source_id: ability.source_id,
            subject: None,
        });
        return;
    }
    state.remember_card_identities(
        crate::game::turn_control::decision_audience_for_player(state, controller),
        &cards,
    );
    state.private_look_ids = cards.clone();
    state.private_look_player = Some(controller);
    state.waiting_for = WaitingFor::SeparatePilesPartition {
        pile_count: 2,
        set_aside: crate::im::Vector::new(),
        player: controller,
        eligible: cards.into_iter().collect(),
        remaining_subjects: crate::im::Vector::new(),
        completed: crate::im::Vector::new(),
        chooser: chooser_id,
        chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
        unchosen_pile_effect: unchosen_pile_effect.clone(),
        source_id: ability.source_id,
        pile_source: PileSource::LookedAtLibraryTop { count },
        chooser_rule,
    };
}

/// CR 700.3 + CR 701.20a: a face-up pile (pile B of
/// [`PileSource::LookedAtLibraryTop`]) is open to every player as soon as it is
/// separated, so the player choosing a pile sees it.
pub(crate) fn show_face_up_pile(
    state: &mut GameState,
    partitioner: PlayerId,
    pile_source: PileSource,
    pile_b: &crate::im::Vector<ObjectId>,
    events: &mut Vec<GameEvent>,
) {
    if !matches!(pile_source, PileSource::LookedAtLibraryTop { .. }) || pile_b.is_empty() {
        return;
    }
    let shown: Vec<ObjectId> = pile_b.iter().copied().collect();
    state.revealed_cards.extend(shown.iter().copied());
    state.last_revealed_ids = shown.clone();
    let card_names = shown
        .iter()
        .filter_map(|id| state.objects.get(id).map(|object| object.name.clone()))
        .collect();
    events.push(GameEvent::CardsRevealed {
        player: partitioner,
        occurrences: state.disclosed_occurrences(&shown),
        card_ids: shown,
        card_names,
    });
}

/// CR 700.3 + CR 406.3: the pile sources whose piles earlier instructions
/// already exiled. Under `ExiledThisWayByFacing` (Abstract Performance) pile A is
/// the face-down cards and pile B the face-up ones; under `ExiledThisWayInOrder`
/// (Hostile Negotiations) pile A is the cards exiled first. The piles already
/// exist (CR 700.3d: either may be empty), so the effect goes straight to the
/// pile choice.
#[allow(clippy::too_many_arguments)]
fn resolve_piles_already_exiled(
    state: &mut GameState,
    ability: &ResolvedAbility,
    events: &mut Vec<GameEvent>,
    pile_source: PileSource,
    chooser_id: PlayerId,
    chooser_rule: PileChooser,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: &Option<Box<crate::types::ability::AbilityDefinition>>,
) -> Result<(), EffectError> {
    let exiled: Vec<ObjectId> =
        crate::game::players::linked_exile_cards_for_source(state, ability.source_id)
            .iter()
            .map(|entry| entry.exiled_id)
            .filter(|id| {
                state
                    .objects
                    .get(id)
                    .is_some_and(|obj| obj.zone == crate::types::zones::Zone::Exile)
            })
            .collect();
    let (pile_a, pile_b): (crate::im::Vector<ObjectId>, crate::im::Vector<ObjectId>) =
        match pile_source {
            PileSource::ExiledThisWayInOrder { first_pile } => {
                super::reveal::look_at(state, ability.controller, ability.source_id, &exiled);
                let split = (first_pile as usize).min(exiled.len());
                let (first, second) = exiled.split_at(split);
                (
                    first.iter().copied().collect(),
                    second.iter().copied().collect(),
                )
            }
            _ => exiled
                .into_iter()
                .partition(|id| state.objects.get(id).is_some_and(|obj| obj.face_down)),
        };
    let piles = PileResult::two(ability.controller, pile_a, pile_b);
    let resolved = |events: &mut Vec<GameEvent>| {
        events.push(GameEvent::EffectResolved {
            kind: EffectKind::SeparateIntoPiles,
            source_id: ability.source_id,
            subject: None,
        });
    };
    match chooser_rule {
        // CR 608.2d: "An opponent chooses one of those piles" — the controller
        // picks which opponent (trivial with one opponent).
        rule @ (PileChooser::OpponentOfSubject | PileChooser::OwnerOfPile) => {
            match open_next_pile_choice(
                state,
                rule,
                std::iter::once(piles).collect(),
                crate::im::Vector::new(),
                PileChoiceTail {
                    chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
                    unchosen_pile_effect: unchosen_pile_effect.clone(),
                    source_id: ability.source_id,
                    pile_source,
                },
            ) {
                Ok(next) => state.waiting_for = next,
                // CR 700.3d: both piles empty — nothing to choose.
                Err(_) => resolved(events),
            }
        }
        PileChooser::AtRandom => resolve_random_piles(
            state,
            ability.source_id,
            chosen_pile_effect,
            unchosen_pile_effect.as_deref(),
            &std::iter::once(piles).collect(),
            events,
        )?,
        PileChooser::Fixed => {
            if piles.pile_a.is_empty() && piles.pile_b.is_empty() {
                resolved(events);
                return Ok(());
            }
            state.waiting_for = WaitingFor::SeparatePilesChoice {
                player: chooser_id,
                pending: crate::im::Vector::new(),
                current: piles,
                chosen_pile_effect: Box::new(chosen_pile_effect.clone()),
                unchosen_pile_effect: unchosen_pile_effect.clone(),
                source_id: ability.source_id,
                pile_source,
                chooser_rule,
                decided: crate::im::Vector::new(),
            };
        }
    }
    Ok(())
}

/// CR 700.3 + CR 109.4: Apply the chosen-pile sub-effect across every
/// completed subject.
pub fn apply_pile_effect(
    state: &mut GameState,
    source_id: ObjectId,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    results: &[(PileResult, crate::types::game_state::PileSide)],
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    // CR 608.2c + CR 110.2a: The sub-effect controller must be the source's
    // controller (the spell caster), NOT `result.subject` (the partitioner).
    // `ControllerRef::You` on an `enters_under` field resolves against
    // `ability.controller`; using the partitioner would put cards onto the
    // battlefield under the opponent's control instead of the caster's.
    // If the source left the battlefield/stack, fall back to the chooser
    // stored in `WaitingFor::SeparatePilesChoice` (guaranteed to be the
    // spell controller during this resolution window).
    let source_controller = state
        .objects
        .get(&source_id)
        .map(|o| o.controller)
        .or_else(|| {
            if let WaitingFor::SeparatePilesChoice { player, .. } = state.waiting_for {
                Some(player)
            } else {
                results.first().map(|(r, _)| r.subject)
            }
        })
        .ok_or(EffectError::PlayerNotFound)?;
    let chosen = results.iter().map(|(result, side)| match side {
        crate::types::game_state::PileSide::A => &result.pile_a,
        crate::types::game_state::PileSide::B => &result.pile_b,
    });
    let chosen_members: Vec<ObjectId> = chosen
        .clone()
        .flat_map(|pile| pile.iter().copied())
        .collect();
    apply_to_pile_members(
        state,
        source_id,
        source_controller,
        chosen_pile_effect,
        chosen,
        events,
    )?;
    // CR 608.2c: a later instruction of this resolution that names "the
    // chosen pile(s)" ("Only creatures in the chosen piles can block this
    // turn" — Stand or Fall) reads these objects.
    super::publish_tracked_set(state, chosen_members);
    Ok(())
}

/// CR 700.3 + CR 608.2c: resolve `pile_effect` once for each member of each
/// given pile, under `source_controller`.
fn apply_to_pile_members<'a>(
    state: &mut GameState,
    source_id: ObjectId,
    source_controller: PlayerId,
    pile_effect: &crate::types::ability::AbilityDefinition,
    piles: impl Iterator<Item = &'a crate::im::Vector<ObjectId>>,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let members: Vec<ObjectId> = piles.flat_map(|pile| pile.iter().copied()).collect();
    for object_id in members {
        let mut chain = sub_effect_as_resolved(pile_effect, source_id, source_controller);
        chain.set_unpinned_targets(vec![crate::types::ability::TargetRef::Object(object_id)]);
        super::resolve_ability_chain(state, &chain, events, 1)?;
    }
    events.push(GameEvent::EffectResolved {
        kind: EffectKind::SeparateIntoPiles,
        source_id,
        subject: None,
    });
    Ok(())
}

/// CR 700.3: "Then each player chooses one of their piles at random and
/// sacrifices those permanents" — once every subject has separated, pick each
/// subject's pile at random and act on every picked pile.
pub(crate) fn resolve_random_piles(
    state: &mut GameState,
    source_id: ObjectId,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: Option<&crate::types::ability::AbilityDefinition>,
    completed: &crate::im::Vector<PileResult>,
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    let source_controller = state
        .objects
        .get(&source_id)
        .map(|o| o.controller)
        .unwrap_or(state.active_player);
    let picks = pick_piles_at_random(state, completed);
    apply_to_pile_members(
        state,
        source_id,
        source_controller,
        chosen_pile_effect,
        completed
            .iter()
            .zip(&picks)
            .filter_map(|(result, pick)| result.piles().nth(*pick)),
        events,
    )?;
    if let Some(unchosen) = unchosen_pile_effect {
        apply_to_pile_members(
            state,
            source_id,
            source_controller,
            unchosen,
            completed.iter().zip(&picks).flat_map(|(result, pick)| {
                result
                    .piles()
                    .enumerate()
                    .filter(move |(index, _)| index != pick)
                    .map(|(_, pile)| pile)
            }),
            events,
        )?;
    }
    Ok(())
}

/// CR 700.3 + CR 608.2c: Apply the unchosen-pile sub-effect across the
/// unchosen pile objects.
pub fn apply_unchosen_pile_effect(
    state: &mut GameState,
    source_id: ObjectId,
    unchosen_pile_effect: &crate::types::ability::AbilityDefinition,
    results: &[(PileResult, crate::types::game_state::PileSide)],
    events: &mut Vec<GameEvent>,
) -> Result<(), EffectError> {
    // CR 608.2c: Same source-controller reasoning as `apply_pile_effect`.
    let source_controller = state
        .objects
        .get(&source_id)
        .map(|o| o.controller)
        .or_else(|| {
            if let WaitingFor::SeparatePilesChoice { player, .. } = state.waiting_for {
                Some(player)
            } else {
                results.first().map(|(r, _)| r.subject)
            }
        })
        .ok_or(EffectError::PlayerNotFound)?;
    for (result, chosen_side) in results {
        let unchosen: &crate::im::Vector<ObjectId> = match chosen_side {
            crate::types::game_state::PileSide::A => &result.pile_b,
            crate::types::game_state::PileSide::B => &result.pile_a,
        };
        if unchosen.is_empty() {
            continue;
        }
        for &object_id in unchosen.iter() {
            let mut chain =
                sub_effect_as_resolved(unchosen_pile_effect, source_id, source_controller);
            chain.set_unpinned_targets(vec![crate::types::ability::TargetRef::Object(object_id)]);
            super::resolve_ability_chain(state, &chain, events, 1)?;
        }
    }
    Ok(())
}

/// CR 608.2c + CR 700.3: a faced-pile choice whose other pile has no
/// disposition of its own leaves that pile to the instructions that follow
/// ("Look at the cards in the other pile. You may cast a spell from among them
/// … Put the rest into your hand."). Those anaphors name the other pile, so it
/// becomes the resolution's current population — replacing the batch of the
/// last exile, which may have been the chosen pile.
///
/// CR 608.2c: likewise a revealed pile chosen without a disposition of its own
/// ("Put a card from the chosen pile into your hand", Truth or Tale) is what the
/// next instruction reads, so the CHOSEN pile becomes the population.
pub fn publish_pile_for_following_instructions(
    state: &mut GameState,
    source_id: ObjectId,
    pile_source: PileSource,
    chosen_pile_effect: &crate::types::ability::AbilityDefinition,
    unchosen_pile_effect: Option<&crate::types::ability::AbilityDefinition>,
    results: &[(PileResult, crate::types::game_state::PileSide)],
) {
    use crate::types::game_state::PileSide;
    let undisposed_choice =
        matches!(*chosen_pile_effect.effect, Effect::NoOp) && unchosen_pile_effect.is_none();
    let pile = |wants_chosen: bool| -> Vec<ObjectId> {
        results
            .iter()
            .flat_map(|(result, side)| {
                if (*side == PileSide::A) == wants_chosen {
                    result.pile_a.iter().copied()
                } else {
                    result.pile_b.iter().copied()
                }
            })
            .collect()
    };
    let population = match pile_source {
        PileSource::RevealedFromLibraryTop { .. } if undisposed_choice => {
            super::publish_fresh_tracked_set(state, pile(true));
            return;
        }
        // "You may play lands and cast spells from one of those piles" (Brilliant
        // Ultimatum): the chosen pile is what is played from.
        PileSource::ExiledThisWay if undisposed_choice => pile(true),
        PileSource::ExiledThisWayByFacing if unchosen_pile_effect.is_none() => pile(false),
        _ => return,
    };
    // The instructions after the choice inherited the last exile's batch as
    // their referent; that batch may be the pile just put away. Rebind every
    // parked instruction of this source that names the piled cards to that
    // population, pinned to each card's current incarnation (CR 400.7).
    let occurrences: Vec<_> = population
        .iter()
        .filter_map(|id| {
            state.objects.get(id).map(|object| {
                (
                    crate::types::ability::TargetRef::Object(*id),
                    Some(crate::types::identifiers::ObjectIncarnationRef::of(
                        *id,
                        object.incarnation,
                    )),
                )
            })
        })
        .collect();
    let piled: std::collections::HashSet<ObjectId> = results
        .iter()
        .flat_map(|(result, _)| result.pile_a.iter().chain(result.pile_b.iter()).copied())
        .collect();
    if let Some(frame) = state.ability_continuation_at_top_or_parent_mut() {
        let mut node: Option<&mut crate::types::ability::ResolvedAbility> =
            Some(&mut frame.pending.chain);
        while let Some(current) = node {
            let inherited_piles = current.source_id == source_id
                && current
                    .targets
                    .iter()
                    .any(|target| matches!(target, crate::types::ability::TargetRef::Object(_)))
                && current.targets.iter().all(|target| match target {
                    crate::types::ability::TargetRef::Object(id) => piled.contains(id),
                    crate::types::ability::TargetRef::Player(_) => false,
                });
            if inherited_piles {
                current.replace_target_occurrences(occurrences.clone());
            }
            node = current.sub_ability.as_deref_mut();
        }
    }
    super::publish_fresh_tracked_set_with_causes(
        state,
        population,
        Some(crate::types::ability::ThisWayCause::Exiled),
    );
}

/// The parts of a pile effect that every choice prompt carries unchanged.
pub(crate) struct PileChoiceTail {
    pub chosen_pile_effect: Box<crate::types::ability::AbilityDefinition>,
    pub unchosen_pile_effect: Option<Box<crate::types::ability::AbilityDefinition>>,
    pub source_id: ObjectId,
    pub pile_source: PileSource,
}

/// CR 102.2 + CR 608.2c: open the next pile choice when each subject's piles are
/// chosen by an opponent of that subject. With one opponent there is nothing to
/// ask the subject; with more, the subject first says who chooses. Returns the
/// decided choices when no subject is left.
///
/// CR 700.3d: a subject whose piles are both empty has nothing to act on, so no
/// choice is offered for them.
pub(crate) fn open_opponent_pile_choice(
    state: &GameState,
    pending: crate::im::Vector<PileResult>,
    decided: crate::im::Vector<(PileResult, PileSide)>,
    tail: PileChoiceTail,
) -> Result<WaitingFor, crate::im::Vector<(PileResult, PileSide)>> {
    open_next_pile_choice(
        state,
        PileChooser::OpponentOfSubject,
        pending,
        decided,
        tail,
    )
}

/// CR 608.2c + CR 700.3: open the choice of the next undecided pile under a
/// rule that chooses every pile before any is acted on
/// ([`PileChooser::chooses_every_pile_first`]); `Err` returns the decided
/// piles once none is left. A partition whose piles are both empty offers no
/// choice (CR 700.3d).
pub(crate) fn open_next_pile_choice(
    state: &GameState,
    rule: PileChooser,
    mut pending: crate::im::Vector<PileResult>,
    decided: crate::im::Vector<(PileResult, PileSide)>,
    tail: PileChoiceTail,
) -> Result<WaitingFor, crate::im::Vector<(PileResult, PileSide)>> {
    while let Some(current) = pending.pop_front() {
        if current.pile_a.is_empty() && current.pile_b.is_empty() {
            continue;
        }
        if rule == PileChooser::OwnerOfPile {
            // CR 700.3: every object of one subject's piles is controlled by
            // the player they were taken from — that player chooses.
            let owner = current
                .pile_a
                .iter()
                .chain(current.pile_b.iter())
                .find_map(|id| state.objects.get(id).map(|obj| obj.controller))
                .unwrap_or(current.subject);
            let PileChoiceTail {
                chosen_pile_effect,
                unchosen_pile_effect,
                source_id,
                pile_source,
            } = tail;
            return Ok(WaitingFor::SeparatePilesChoice {
                player: owner,
                pending,
                current,
                chosen_pile_effect,
                unchosen_pile_effect,
                source_id,
                pile_source,
                chooser_rule: rule,
                decided,
            });
        }
        let candidates: Vec<PlayerId> = crate::game::players::opponents(state, current.subject)
            .into_iter()
            .filter(|pid| crate::game::players::player_exists_for_choice(state, *pid))
            .collect();
        let PileChoiceTail {
            chosen_pile_effect,
            unchosen_pile_effect,
            source_id,
            pile_source,
        } = tail;
        return Ok(match candidates.as_slice() {
            [] | [_] => WaitingFor::SeparatePilesChoice {
                player: candidates.first().copied().unwrap_or(current.subject),
                pending,
                current,
                chosen_pile_effect,
                unchosen_pile_effect,
                source_id,
                pile_source,
                chooser_rule: PileChooser::OpponentOfSubject,
                decided,
            },
            _ => WaitingFor::SeparatePilesChooseOpponent {
                player: current.subject,
                eligible: current
                    .pile_a
                    .iter()
                    .chain(current.pile_b.iter())
                    .copied()
                    .collect(),
                chooser: candidates[0],
                candidates,
                chosen_pile_effect,
                unchosen_pile_effect,
                source_id,
                pile_source,
                pending_choices: Some(Box::new(PendingPileChoices {
                    current,
                    pending,
                    decided,
                })),
            },
        });
    }
    Err(decided)
}

/// Convert a parsed `AbilityDefinition` into a `ResolvedAbility`.
fn sub_effect_as_resolved(
    def: &crate::types::ability::AbilityDefinition,
    source_id: ObjectId,
    controller: PlayerId,
) -> ResolvedAbility {
    let mut resolved =
        ResolvedAbility::new((*def.effect).clone(), Vec::new(), source_id, controller);
    crate::game::ability_utils::materialize_coin_branches(&mut resolved);
    resolved.kind = def.kind;
    resolved.sub_ability = def
        .sub_ability
        .as_ref()
        .map(|sub| Box::new(sub_effect_as_resolved(sub, source_id, controller)));
    resolved.duration = def.duration.clone();
    resolved.condition = def.condition.clone();
    resolved.optional_targeting = def.optional_targeting;
    resolved.optional = def.optional;
    resolved.target_choice_timing = def.target_choice_timing;
    resolved.description = def.description.clone();
    resolved.min_x_value = def.min_x_value;
    resolved.cant_be_copied = def.cant_be_copied;
    resolved.illegal_targets_disposition = def.illegal_targets_disposition;
    resolved.forward_result = def.forward_result;
    // CR 700.3: The per-object loop in `apply_pile_effect` already iterates
    // over each pile member — the parsed `player_scope` (e.g. "Each opponent")
    // is the pile-separation iteration, NOT a per-effect fan-out. Carrying it
    // through would cause `resolve_chain_body` to re-enter the player_scope
    // sacrifice-collection path, ignoring the explicit `TargetRef::Object` we
    // set. Clear it so the sub-effect resolves as a direct targeted sacrifice.
    resolved.player_scope = None;
    resolved.starting_with = def.starting_with.clone();
    resolved.target_selection_mode = def.target_selection_mode;
    resolved.sub_link = def.sub_link;
    // CR 611.2e: carry the parser-stamped onset like every other def → resolved copy.
    resolved.entry_onset = def.entry_onset;
    // CR 608.2c: carry the parser-stamped list-slot identity like `sub_link`.
    resolved.instruction_join = Some(def.instruction_join);
    resolved
}

/// CR 109.4 + CR 608.2c: Resolve a `PlayerScope` to the concrete chooser.
fn resolve_chooser(
    _state: &GameState,
    ability: &ResolvedAbility,
    chooser: PlayerScope,
) -> Option<PlayerId> {
    match chooser {
        PlayerScope::Controller => Some(ability.controller),
        // CR 115.1: "That player … the pile of their choice" (Liliana of the
        // Veil −6) — the announced player target chooses.
        PlayerScope::Target => ability.targets.iter().find_map(|t| match t {
            crate::types::ability::TargetRef::Player(pid) => Some(*pid),
            _ => None,
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ability::{AbilityDefinition, AbilityKind, QuantityExpr, TargetFilter};
    use crate::types::identifiers::CardId;
    use crate::types::zones::Zone;

    fn sacrifice_sub() -> Box<AbilityDefinition> {
        Box::new(AbilityDefinition::new(
            AbilityKind::Spell,
            Effect::Sacrifice {
                target: TargetFilter::ParentTarget,
                count: QuantityExpr::Fixed { value: 1 }.into(),
                min_count: 0,
            },
        ))
    }

    fn make_an_example_ability(source_id: ObjectId, controller: PlayerId) -> ResolvedAbility {
        ResolvedAbility::new(
            Effect::SeparateIntoPiles {
                partition_subject: VoterScope::EachOpponent,
                object_filter: TargetFilter::Typed(crate::types::ability::TypedFilter::creature()),
                chooser: PlayerScope::Controller,
                chosen_pile_effect: sacrifice_sub(),
                pile_source: PileSource::Battlefield,
                unchosen_pile_effect: None,
                layout: Default::default(),
                partitioner: crate::types::ability::PilePartitioner::Subject,
            },
            Vec::new(),
            source_id,
            controller,
        )
    }

    fn place_creature(state: &mut GameState, owner: PlayerId, card_id: u64) -> ObjectId {
        let id = crate::game::zones::create_object(
            state,
            CardId(card_id),
            owner,
            format!("C{card_id}"),
            Zone::Battlefield,
        );
        state
            .objects
            .get_mut(&id)
            .unwrap()
            .card_types
            .core_types
            .push(crate::types::card_type::CoreType::Creature);
        id
    }

    /// CR 700.3 + CR 800.4g: Initiating Make an Example with an opponent who
    /// controls creatures parks on `SeparatePilesPartition` for that opponent.
    #[test]
    fn make_an_example_parks_on_opponent_partition() {
        let mut state = GameState::new_two_player(42);
        let caster = state.players[0].id;
        let opp = state.players[1].id;
        let c1 = place_creature(&mut state, opp, 1);
        let c2 = place_creature(&mut state, opp, 2);
        let c3 = place_creature(&mut state, opp, 3);

        let ability = make_an_example_ability(ObjectId(100), caster);
        let mut events = Vec::new();
        resolve(&mut state, &ability, &mut events).expect("resolves");
        match &state.waiting_for {
            WaitingFor::SeparatePilesPartition {
                player,
                eligible,
                chooser,
                ..
            } => {
                assert_eq!(*player, opp);
                assert_eq!(*chooser, caster);
                assert!(eligible.contains(&c1));
                assert!(eligible.contains(&c2));
                assert!(eligible.contains(&c3));
                assert_eq!(eligible.len(), 3);
            }
            other => panic!("expected SeparatePilesPartition, got {other:?}"),
        }
    }

    /// R4k — CR 608.2d + CR 700.3: *"an opponent"* separates the piles, and WHICH opponent
    /// is the controller's CHOICE (CR 115.10a), not a target. Both pile-source mints of
    /// `SeparatePilesChooseOpponent` must narrow identically: a phased-out seat (the
    /// CR 702.26b MIRROR) and a departed seat (CR 800.4 + CR 102.1) are not choosable.
    ///
    /// TWO ARMS, ONE PER MINT, because the two are separate code paths that were changed
    /// separately — restoring either inline filter alone must flip its own arm. Neither is
    /// reachable from the file's existing row: `make_an_example_ability` uses
    /// `PileSource::Battlefield`, which dispatches to `resolve_battlefield` and reaches
    /// neither site.
    ///
    /// FIVE SEATS: both mints publish only when `candidates.len() >= 2`, so with fewer
    /// surviving opponents the resolver takes the single-opponent auto-partition branch and
    /// publishes `SeparatePilesPartition` instead — an exclusion-only assertion would then
    /// pass without the routed code ever running. Asserting the published variant IS the
    /// reach-guard. Pre-fix value measured, not assumed: `[P1, P3, P4]`.
    ///
    /// REVERT-PROBE: restore either `.filter(|p| p.id != controller && !p.is_eliminated)`
    /// ⇒ P1 reappears in that arm ⇒ that arm's total equality FAILS.
    #[test]
    fn separate_piles_offer_excludes_a_phased_out_opponent_at_both_pile_sources() {
        use crate::types::format::FormatConfig;

        fn board() -> GameState {
            let mut state = GameState::new(FormatConfig::standard(), 5, 42);
            let mut setup_events = Vec::new();
            // Setup anti-vacuity, asserted before anything is measured.
            let transitioned =
                crate::game::phasing::phase_out_player(&mut state, PlayerId(1), &mut setup_events);
            assert_eq!(
                transitioned,
                vec![PlayerId(1)],
                "phase_out_player must actually transition P1"
            );
            assert!(
                state.players[1].is_phased_out(),
                "P1 must read as phased out"
            );
            crate::game::elimination::eliminate_player(
                &mut state,
                PlayerId(2),
                crate::types::events::LossReason::Conceded,
                &mut setup_events,
            );
            assert!(state.players[2].is_eliminated, "P2 must read as eliminated");
            state
        }

        fn pile_ability(
            source_id: ObjectId,
            controller: PlayerId,
            ps: PileSource,
        ) -> ResolvedAbility {
            ResolvedAbility::new(
                Effect::SeparateIntoPiles {
                    partition_subject: VoterScope::EachOpponent,
                    object_filter: TargetFilter::Typed(
                        crate::types::ability::TypedFilter::creature(),
                    ),
                    chooser: PlayerScope::Controller,
                    chosen_pile_effect: sacrifice_sub(),
                    pile_source: ps,
                    unchosen_pile_effect: None,
                    layout: Default::default(),
                    partitioner: crate::types::ability::PilePartitioner::Subject,
                },
                Vec::new(),
                source_id,
                controller,
            )
        }

        // ARM 1 — site 12, `RevealedFromLibraryTop`. At least one library card is staged, or
        // `reveal_count == 0` short-circuits before the candidate derivation runs.
        {
            let mut state = board();
            let caster = state.players[0].id;
            let card = crate::game::zones::create_object(
                &mut state,
                CardId(11),
                caster,
                "Top Card".to_string(),
                Zone::Library,
            );
            assert!(
                state.players[0].library.contains(&card),
                "reach-guard: the reveal needs a library card, or the resolver returns \
                 before it ever derives candidates"
            );

            let ability = pile_ability(
                ObjectId(100),
                caster,
                PileSource::RevealedFromLibraryTop { count: 1 },
            );
            let mut events = Vec::new();
            resolve(&mut state, &ability, &mut events).expect("resolves");
            match &state.waiting_for {
                WaitingFor::SeparatePilesChooseOpponent {
                    player, candidates, ..
                } => {
                    assert_eq!(*player, caster);
                    assert_eq!(
                        *candidates,
                        vec![PlayerId(3), PlayerId(4)],
                        "RevealedFromLibraryTop mint: phased-out P1 and eliminated P2 out, \
                         both valid opponents in"
                    );
                }
                other => panic!("expected SeparatePilesChooseOpponent, got {other:?}"),
            }
        }

        // ARM 2 — site 13, `ExiledThisWay`. The eligible set comes from the source's exile
        // links, so one linked exiled card is staged or the resolver returns early.
        {
            let mut state = board();
            let caster = state.players[0].id;
            let source_id = ObjectId(101);
            let exiled = crate::game::zones::create_object(
                &mut state,
                CardId(12),
                caster,
                "Exiled Card".to_string(),
                Zone::Exile,
            );
            state.exile_links.push(crate::types::game_state::ExileLink {
                exiled_id: exiled,
                source_id,
                kind: crate::types::game_state::ExileLinkKind::TrackedBySource,
                supplier: None,
            });
            assert!(
                !crate::game::players::linked_exile_cards_for_source(&state, source_id).is_empty(),
                "reach-guard: the ExiledThisWay eligible set must be non-empty, or the \
                 resolver returns before it ever derives candidates"
            );

            let ability = pile_ability(source_id, caster, PileSource::ExiledThisWay);
            let mut events = Vec::new();
            resolve(&mut state, &ability, &mut events).expect("resolves");
            match &state.waiting_for {
                WaitingFor::SeparatePilesChooseOpponent {
                    player, candidates, ..
                } => {
                    assert_eq!(*player, caster);
                    assert_eq!(
                        *candidates,
                        vec![PlayerId(3), PlayerId(4)],
                        "ExiledThisWay mint: phased-out P1 and eliminated P2 out, both \
                         valid opponents in"
                    );
                }
                other => panic!("expected SeparatePilesChooseOpponent, got {other:?}"),
            }
        }
    }

    /// CR 700.3d: An opponent with no creatures is recorded as an empty
    /// `PileResult` and skipped.
    #[test]
    fn empty_opponent_pools_skip_to_completion() {
        let mut state = GameState::new_two_player(42);
        let caster = state.players[0].id;
        let ability = make_an_example_ability(ObjectId(100), caster);
        let mut events = Vec::new();
        let initial = state.waiting_for.clone();
        resolve(&mut state, &ability, &mut events).expect("resolves");
        assert!(matches!(state.waiting_for, ref w if *w == initial));
        assert!(events.iter().any(|e| matches!(
            e,
            GameEvent::EffectResolved {
                kind: EffectKind::SeparateIntoPiles,
                ..
            }
        )));
    }

    /// CR 700.3 / CR 701.21: End-to-end runtime test driving Make an Example.
    #[test]
    fn discriminator_make_an_example_sacrifices_chosen_pile() {
        use crate::game::engine::apply;
        use crate::types::actions::GameAction;
        use crate::types::game_state::PileSide;

        let mut state = GameState::new_two_player(42);
        state.turn_number = 2;
        state.phase = crate::types::phase::Phase::PreCombatMain;
        state.active_player = state.players[0].id;
        state.priority_player = state.players[0].id;
        state.waiting_for = WaitingFor::Priority {
            player: state.players[0].id,
        };

        let caster = state.players[0].id;
        let opp = state.players[1].id;
        let c1 = place_creature(&mut state, opp, 10);
        let c2 = place_creature(&mut state, opp, 11);
        let c3 = place_creature(&mut state, opp, 12);

        let ability = make_an_example_ability(ObjectId(500), caster);
        let mut events = Vec::new();
        super::super::resolve_ability_chain(&mut state, &ability, &mut events, 0)
            .expect("resolves the chain");
        assert!(matches!(
            state.waiting_for,
            WaitingFor::SeparatePilesPartition { player, .. } if player == opp
        ));

        apply(
            &mut state,
            opp,
            GameAction::SubmitPilePartition {
                pile_a: vec![c1, c2],
            },
        )
        .expect("partition accepted");

        assert!(matches!(
            state.waiting_for,
            WaitingFor::SeparatePilesChoice { player, .. } if player == caster
        ));
        apply(
            &mut state,
            caster,
            GameAction::ChoosePile { pile: PileSide::A },
        )
        .expect("pile choice accepted");

        assert!(!state.battlefield.contains(&c1), "c1 must be sacrificed");
        assert!(!state.battlefield.contains(&c2), "c2 must be sacrificed");
        assert!(
            state.battlefield.contains(&c3),
            "c3 (in unchosen pile) must remain on battlefield"
        );
        assert!(state.players[1].graveyard.contains(&c1));
        assert!(state.players[1].graveyard.contains(&c2));
    }

    /// CR 700.3d: When the chooser picks the empty pile, zero creatures are
    /// sacrificed and no panic occurs.
    #[test]
    fn empty_pile_choice_sacrifices_nothing() {
        use crate::game::engine::apply;
        use crate::types::actions::GameAction;
        use crate::types::game_state::PileSide;

        let mut state = GameState::new_two_player(42);
        state.turn_number = 2;
        state.phase = crate::types::phase::Phase::PreCombatMain;
        state.active_player = state.players[0].id;
        state.priority_player = state.players[0].id;
        state.waiting_for = WaitingFor::Priority {
            player: state.players[0].id,
        };
        let caster = state.players[0].id;
        let opp = state.players[1].id;
        let c1 = place_creature(&mut state, opp, 20);
        let c2 = place_creature(&mut state, opp, 21);

        let ability = make_an_example_ability(ObjectId(600), caster);
        let mut events = Vec::new();
        super::super::resolve_ability_chain(&mut state, &ability, &mut events, 0)
            .expect("resolves the chain");
        apply(
            &mut state,
            opp,
            GameAction::SubmitPilePartition {
                pile_a: vec![c1, c2],
            },
        )
        .expect("partition accepted");
        apply(
            &mut state,
            caster,
            GameAction::ChoosePile { pile: PileSide::B },
        )
        .expect("empty-pile choice accepted");
        assert!(state.battlefield.contains(&c1));
        assert!(state.battlefield.contains(&c2));
        assert!(state.players[1].graveyard.is_empty());
    }
}
