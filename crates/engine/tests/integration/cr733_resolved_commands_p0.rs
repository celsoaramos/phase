use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

// Fixtures are gzipped to keep the repo small; regenerating via
// scripts/cr733_mutation_census.py requires re-gzipping (`gzip -9 -n`).
fn gunzip(gz: &[u8]) -> String {
    let mut json = String::new();
    flate2::read::GzDecoder::new(gz)
        .read_to_string(&mut json)
        .expect("fixture .json.gz must inflate to UTF-8 JSON");
    json
}

fn authority_matrix() -> Value {
    let mut matrix: Value = serde_json::from_str(&gunzip(include_bytes!(
        "../fixtures/cr733/authority_matrix.json.gz"
    )))
    .expect("CR733 authority matrix fixture must be valid JSON");
    // The compressed P0 snapshot predates the dealt-life receipt. Classify the
    // setup-only field in the expected matrix, not as a census exclusion.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "fixed_team_seed_remainder",
            "classification": "out_of_reachable_closure",
            "reason": "Bound by GameState::new and cleared only by historical replay reconstruction; no ability-cost, mana-ability or replacement-resolution writer."
        }));
    // The compressed P0 snapshot also predates the AutoPass interruption latch.
    // A record written under the previous reading journals the actors it latched
    // (`interrupted_actors`; new pushes journal none) and replay only extends the
    // set; the other writers are a player's own action, a mode change and
    // elimination, none of which is a rules-resolution effect.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "priority_passing_interrupted",
            "classification": "proposed_authority",
            "final_authority": "crate::game::stack::apply_resolved_stack_push",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "exact actor insertion by a recorded stack push; removal only by that actor's own action, a changed preference or elimination."
            }],
            "composition_policy": "replay extends the set with the journaled actors and never recomputes it from later preferences."
        }));
    // The compressed P0 snapshot also predates the runtime-only priority-window counter. Its
    // writers are the action boundary (`advance_priority_window`), the concession departure, the
    // takeback, the between-games carry and the payment-recovery shadow hydration: presentation
    // identity, not a rules-resolution effect.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "priority_windows_opened",
            "classification": "out_of_reachable_closure",
            "reason": "Serde-skipped presentation counter written only by the action boundary (advance_priority_window), the concession departure, takeback, the between-games carry and the payment-recovery shadow hydration; no ability-cost, mana-ability or replacement-resolution writer."
        }));
    // The compressed P0 snapshot also predates the queue of commanders whose
    // pre-game color choice (CR 903.4b) the deck left open. It is written only by
    // the deck load that puts the commanders into the command zone, the pre-game
    // color prompt's answer and a departure during that prompt: setup, never a
    // rules-resolution effect.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "pending_pregame_color_choices",
            "classification": "out_of_reachable_closure",
            "reason": "Pre-game setup queue written only by the deck load that places commanders, the pre-game color prompt's answer and a departure during that prompt; no ability-cost, mana-ability or replacement-resolution writer."
        }));
    // The compressed P0 snapshot also predates the per-grant card-type budget of
    // a "one spell of each card type" exile-cast grant (Aminatou's Augury). Like
    // its sibling `exile_play_single_use_consumed`, it is keyed by the grant's
    // single-use group: the grant's resolution registers the group, a cast
    // through it records that spell's card types, and the end-of-turn prune
    // retires the group with its permissions.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "exile_cast_card_type_budgets",
            "classification": "proposed_authority",
            "authority_status": "proposed_p2_seam",
            "owning_module": "crates/engine/src/game/continuous_effects.rs (P2, new)",
            "final_authority": "crate::game::continuous_effects::apply_resolved_modifier_edit (P2, new)",
            "command_family": "Continuous/replacement/delayed effect",
            "command_scopes": [{
                "family": "Continuous/replacement/delayed effect",
                "scope": "exact modifier/restriction registration or retirement by its reserved identity."
            }],
            "composition_policy": "keyed registry edit; preserve independent modifiers and never replace a registry container."
        }));
    // The compressed P0 snapshot also predates the per-player record of the
    // creatures that attacked during that player's last turn. Like its sibling
    // `attacked_defenders_last_turn`, it is written only by the cleanup snapshot
    // and the departed-player expiry: a turn transition.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "creatures_attacked_last_turn",
            "classification": "proposed_authority",
            "authority_status": "proposed_p2_seam",
            "owning_module": "crates/engine/src/game/turns.rs",
            "final_authority": "crate::game::turns::apply_resolved_turn_transition (P2, new)",
            "command_family": "Turn/combat/game outcome",
            "command_scopes": [{
                "family": "Turn/combat/game outcome",
                "scope": "named turn/combat transition edits only the stated cursor, phase, participant, or scoped reset."
            }],
            "composition_policy": "semantic transition; never replace GameState or a whole player/object container."
        }));
    // CR 706.2: which "once each turn" sources have already changed a die roll.
    // Written when the adjustment is paid for, and cleared by the turn reset.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "die_adjusters_used",
            "classification": "proposed_authority",
            "authority_status": "proposed_p2_seam",
            "owning_module": "crates/engine/src/game/ledger.rs",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "exact once-each-turn die-adjusting source recorded, re-keyed, or reset at the turn boundary."
            }],
            "composition_policy": "keyed ledger edit; append the one source that was used and never replace the ledger."
        }));
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "settled_discards_this_way",
            "classification": "proposed_authority",
            "reason": "Later clauses read the settled discard receipt across continuations. Settlement, chain reset, and replacement dispatch and retirement all write authoritative resolution state.",
            "authority_status": "proposed_p2_seam",
            "owning_module": "crates/engine/src/game/ledger.rs",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "exact settled discard receipt for the current instruction, scoped to the owning resolution chain."
            }],
            "composition_policy": "Apply settlement and reset in resolution order, preserving the distinction between an empty receipt and an unset one. A paused post-replacement drain owns the receipt to restore when the child retires.",
            "census_site_count": 11,
            "reachable_site_count": 9,
            "reroute_site_ids": [
                "crates/engine/src/game/effects/mod.rs:25633:settle_discard_result:assign",
                "crates/engine/src/game/effects/mod.rs:29459:reset_top_level_resolution_state:assign",
                "crates/engine/src/game/effects/scoped_discard.rs:203:deliver_scoped_discards:assign",
                "crates/engine/src/game/engine_replacement.rs:8555:resolve_post_replacement_chain:mut_method:take",
                "crates/engine/src/game/engine_replacement.rs:8557:resolve_post_replacement_chain:assign",
                "crates/engine/src/game/engine_replacement.rs:8724:dispatch_pending_post_replacement_effect:mut_method:take",
                "crates/engine/src/game/engine_replacement.rs:8810:dispatch_pending_post_replacement_effect:assign",
                "crates/engine/src/types/game_state.rs:43046:finish_active_paused_post_replacement_dispatch:assign"
            ],
            "excluded_clone_site_ids": [
                "crates/engine/src/game/visibility.rs:1770:filter_state_for_scope:assign"
            ],
            "excluded_non_gamestate_site_ids": [
                "crates/engine/src/types/game_state.rs:49942:_loop_incarnation_carriers_are_classified:destructure",
                "crates/engine/src/types/game_state.rs:51621:_gamestate_partition_is_total:destructure"
            ]
        }));
    // The compressed P0 snapshot also predates the reaction-aware Pass turn
    // record. Its writers are the direct auto-pass install (a player's own
    // action) and the scrubs that end the request with it (cancel, finish, turn
    // start, elimination, a deliberate action, a probe clear); the step and stop
    // edits clear a consumed-stop marker. A player's pass, a new step and a
    // land play maintain the kept window and the passed triggers. None is a
    // rules-resolution effect.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "pass_turn_shortcuts",
            "classification": "out_of_reachable_closure",
            "reason": "Written by a player's own SetAutoPass install or CancelAutoPass (which keeps the record for a held window, surviving deliberate actions) and otherwise cleared with the request it rides on (cancel, finish, turn start, elimination, a deliberate action, probe clear) or by a step or stop-list change, and the action boundary marks the held entry when the seat starts a mana ability, which the seat's pass clears; a pass records the opposing trigger it passed, which a deliberate action from a priority window, a pass over a spell or ability, a land play or a new step forgets, and a cancel at a held window keeps the record for that window; no writer inside ability-cost, mana-ability or replacement resolution."
        }));
    // The compressed P0 snapshot also predates the previous turn's entry ledger.
    // Its one reachable writer is the turn boundary that latches this turn's
    // ledger (`begin_next_turn`); the redaction pass rewrites only hidden
    // identities, as it does for this turn's ledger.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "battlefield_entries_last_turn",
            "classification": "proposed_authority",
            "final_authority": "crate::game::turns::apply_resolved_turn_transition (P2, new)",
            "command_family": "Turn/combat/game outcome",
            "command_scopes": [{
                "family": "Turn/combat/game outcome",
                "scope": "the turn boundary latches the ending turn's entry ledger as the previous turn's, replacing it whole."
            }],
            "composition_policy": "semantic transition at the turn boundary; never edited row by row."
        }));
    // The compressed P0 snapshot also predates the aggregate budget of an open
    // resolution-time ChangeZone choice. Like its sibling
    // `list_slot_choice_joins_chain_set`, it is set when the ChangeZone prompt is
    // raised and cleared once that prompt's answer is accepted.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "zone_choice_selection_constraints",
            "classification": "proposed_authority",
            "authority_status": "proposed_p2_seam",
            "owning_module": "crates/engine/src/game/effects/mod.rs",
            "final_authority": "crate::game::effects::apply_resolution_prompt_transition (P2, new)",
            "command_family": "Continuation/prompt state",
            "command_scopes": [{
                "family": "Continuation/prompt state",
                "scope": "a ChangeZone prompt records the aggregate budget its selection must keep; the accepted answer clears it."
            }],
            "composition_policy": "top-frame semantic transition only; set when the ChangeZone prompt is raised and cleared by that prompt's accepted answer, never carried to another prompt."
        }));
    // The compressed P0 snapshot also predates the "dealt damage this way"
    // watermark: the top-level resolution reset stamps where this resolution's
    // damage begins in the turn's damage history, and only that resolution reads it.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "damage_this_way_from",
            "classification": "proposed_authority",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit (P2, new)",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "a top-level resolution start records where its damage begins."
            }],
            "composition_policy": "assigned at a resolution start; never carried over."
        }));
    // The compressed P0 snapshot also predates the "exiled this way" watermark:
    // the top-level resolution reset stamps the first tracked-set id this
    // resolution can allocate, and only that resolution reads it.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "tracked_sets_this_way_from",
            "classification": "proposed_authority",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit (P2, new)",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "a top-level resolution start records the first tracked set it can publish."
            }],
            "composition_policy": "assigned at a resolution start; never carried over."
        }));
    // The compressed P0 snapshot also predates the repeated-process passes: a
    // process with instructions after its directive records each pass's
    // population and hands their union to those instructions when it ends.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "repeated_process",
            "classification": "proposed_authority",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit (P2, new)",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "a repeated process records each pass's population until it ends."
            }],
            "composition_policy": "set when the process starts, taken when it ends."
        }));
    // The compressed P0 snapshot also predates the resources spent "this way"
    // during one top-level resolution: the life each player paid over a repeated
    // process (Plague of Vermin), where each pass's payment adds to the payer's
    // total, and the unspent mana an effect made each player lose (Drain Power),
    // which a later instruction adds. The record resets with the resolution.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "resources_this_way",
            "classification": "proposed_authority",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit (P2, new)",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "the life each player paid and the unspent mana each player lost during the current top-level resolution."
            }],
            "composition_policy": "keyed per player; each payment adds to its payer's total and each loss appends the mana lost, reset per top-level resolution."
        }));
    // The compressed P0 snapshot also predates the restart of a game (CR 727).
    // The restarting effect records the restart as it ends the game, and the
    // match flow takes the record when it builds the new game; the new game
    // keeps the effect's remaining instructions until its pregame procedure is
    // over (CR 727.4).
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "pending_game_restart",
            "classification": "proposed_authority",
            "final_authority": "crate::game::effects::restart_game::resolve",
            "command_family": "Turn/combat/game outcome",
            "command_scopes": [{
                "family": "Turn/combat/game outcome",
                "scope": "a restarting effect records the restart once, as it ends the game; the match flow takes it."
            }],
            "composition_policy": "set once at the game's end, taken by the next game's build; never carried into the new game."
        }));
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "restart_continuation",
            "classification": "proposed_authority",
            "final_authority": "crate::game::match_flow::apply_resolved_match_transition (P2, new)",
            "command_family": "Turn/combat/game outcome",
            "command_scopes": [{
                "family": "Turn/combat/game outcome",
                "scope": "the restarted game's build records the instructions left; the end of its pregame procedure takes them."
            }],
            "composition_policy": "set by the restarted game's build, taken once just before the first untap step."
        }));
    // The crew ledger's payment-time snapshots (CR 702.122b) postdate the P0
    // snapshot too. They are written beside `crew_history_this_turn` by the
    // same crew-payment authority and cleared with it at turn start.
    matrix["fields"]
        .as_array_mut()
        .expect("CR733 authority matrix must contain a fields array")
        .push(serde_json::json!({
            "field": "crew_payment_snapshots_this_turn",
            "classification": "proposed_authority",
            "final_authority": "crate::game::ledger::apply_resolved_ledger_edit (P2, new)",
            "command_family": "Ledgers and once-per-* facts",
            "command_scopes": [{
                "family": "Ledgers and once-per-* facts",
                "scope": "appended beside the crew ledger at crew payment; a turn reset clears only this period ledger."
            }],
            "composition_policy": "append in payment order with its crew-ledger pair; cleared with the crew ledger at turn start."
        }));
    matrix
}

fn write_site_classifications_json() -> String {
    gunzip(include_bytes!(
        "../fixtures/cr733/blocked_write_sites.json.gz"
    ))
}

fn rng_allocator_map_json() -> String {
    gunzip(include_bytes!(
        "../fixtures/cr733/rng_allocator_map.json.gz"
    ))
}

fn side_effect_map_json() -> String {
    gunzip(include_bytes!("../fixtures/cr733/side_effect_map.json.gz"))
}

fn write_site_identity(site: &Value) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}",
        site["field"]
            .as_str()
            .expect("CR733 write site must name its field"),
        site["file"]
            .as_str()
            .expect("CR733 write site must name its file"),
        site["fn"]
            .as_str()
            .expect("CR733 write site must name its enclosing function"),
        site["line"]
            .as_u64()
            .expect("CR733 write site must name its line"),
        site["pattern"]
            .as_str()
            .expect("CR733 write site must name its pattern"),
        site["receiver"]
            .as_str()
            .expect("CR733 write site must name its receiver"),
        site["reachable"]
            .as_bool()
            .expect("CR733 write site must name its reachability"),
    )
}

fn non_write_site_identity(site: &Value) -> String {
    format!(
        "{}:{}:{}:{}:{}:{}:{}",
        site["family"]
            .as_str()
            .expect("CR733 side-effect site must name its family"),
        site["file"]
            .as_str()
            .expect("CR733 side-effect site must name its file"),
        site["fn"]
            .as_str()
            .expect("CR733 side-effect site must name its enclosing function"),
        site["line"]
            .as_u64()
            .expect("CR733 side-effect site must name its line"),
        site["pattern"]
            .as_str()
            .expect("CR733 side-effect site must name its pattern"),
        site["variant"].as_str().unwrap_or(""),
        site["reachable"]
            .as_bool()
            .expect("CR733 side-effect site must name its reachability"),
    )
}

#[test]
fn cr733_authority_matrix_covers_the_fresh_write_census() {
    let matrix = authority_matrix();
    let matrix_fields = matrix["fields"]
        .as_array()
        .expect("CR733 authority matrix must contain a fields array");

    let site_classifications: Value = serde_json::from_str(&write_site_classifications_json())
        .expect("CR733 write-site classification fixture must be valid JSON");
    let classified_sites = site_classifications["sites"]
        .as_array()
        .expect("CR733 write-site classification fixture must contain a sites array");
    let clone_provenance = site_classifications["clone_provenance"]
        .as_array()
        .expect("CR733 write-site classification fixture must contain clone provenance");
    let clone_site_ids: BTreeSet<_> = clone_provenance
        .iter()
        .flat_map(|entry| {
            entry["site_ids"]
                .as_array()
                .expect("each clone-provenance entry must contain site IDs")
        })
        .map(|site_id| {
            site_id
                .as_str()
                .expect("each clone-provenance site ID must be a string")
                .to_owned()
        })
        .collect();
    let rng_allocator_map: Value = serde_json::from_str(&rng_allocator_map_json())
        .expect("CR733 RNG/allocator map fixture must be valid JSON");
    let rng_allocator_sites = rng_allocator_map["sites"]
        .as_array()
        .expect("CR733 RNG/allocator map must contain a sites array");
    let side_effect_map: Value = serde_json::from_str(&side_effect_map_json())
        .expect("CR733 side-effect map fixture must be valid JSON");
    let side_effect_sites = side_effect_map["sites"]
        .as_array()
        .expect("CR733 side-effect map must contain a sites array");

    let mut matrix_field_counts = BTreeMap::new();
    for entry in matrix_fields {
        let field = entry["field"]
            .as_str()
            .expect("each CR733 authority-matrix entry must name a field");
        *matrix_field_counts
            .entry(field.to_owned())
            .or_insert(0_usize) += 1;

        match entry["classification"]
            .as_str()
            .expect("each CR733 authority-matrix entry must have a classification")
        {
            "proposed_authority" => {
                assert!(
                    entry["final_authority"].as_str().is_some(),
                    "proposed authority {field:?} must name its final P2 seam"
                );
                assert!(
                    entry["command_family"].as_str().is_some(),
                    "proposed authority {field:?} must name its command family"
                );
                assert!(
                    entry["command_scopes"]
                        .as_array()
                        .is_some_and(|scopes| !scopes.is_empty()),
                    "proposed authority {field:?} must name at least one semantic scope"
                );
                assert!(
                    entry["composition_policy"].as_str().is_some(),
                    "proposed authority {field:?} must state its composition policy"
                );
            }
            "out_of_closure_clone" => {
                assert!(
                    entry["clone_site_ids"]
                        .as_array()
                        .is_some_and(|sites| !sites.is_empty()),
                    "out-of-closure field {field:?} must name its discarded clone sites"
                );
                assert!(
                    entry["provenance_ref"].as_str().is_some(),
                    "out-of-closure field {field:?} must point to clone provenance evidence"
                );
            }
            "derived" => {
                assert!(
                    entry["rebuild_entry"].as_str().is_some(),
                    "derived field {field:?} must name its rebuild entry"
                );
            }
            "blocked" => {
                assert!(
                    entry["blocker_reason"].as_str().is_some(),
                    "blocked field {field:?} must state its narrowed hard-stop reason"
                );
            }
            "out_of_reachable_closure" => {
                assert!(
                    entry["reason"].as_str().is_some(),
                    "out-of-reachable field {field:?} must state why it is outside the P0 closure"
                );
            }
            // The provenance journal (P1) is the recording sink itself: its
            // writes are the recording mechanism and must never receive a
            // command family (self-referential).
            "provenance_sink" => {
                assert!(
                    entry["reason"].as_str().is_some(),
                    "provenance-sink field {field:?} must state why it is never journaled"
                );
            }
            unexpected => panic!(
                "CR733 authority matrix field {field:?} has unsupported classification {unexpected:?}"
            ),
        }
    }

    for site in classified_sites {
        let field = site["field"]
            .as_str()
            .expect("each CR733 write-site record must name its field");
        match site["classification"]
            .as_str()
            .expect("each CR733 write-site record must have a classification")
        {
            "proposed_authority" => {
                assert!(
                    matrix_field_counts.contains_key(field),
                    "proposed write site for {field:?} must have a matrix field"
                );
            }
            "out_of_closure_clone" => {
                assert_eq!(
                    site["reroute_required"].as_bool(),
                    Some(false),
                    "discarded clone site for {field:?} must not be rerouted by P2"
                );
                let site_id = format!(
                    "{}:{}:{}:{}",
                    site["file"]
                        .as_str()
                        .expect("discarded clone site must name its file"),
                    site["line"]
                        .as_u64()
                        .expect("discarded clone site must name its line"),
                    site["fn"]
                        .as_str()
                        .expect("discarded clone site must name its enclosing function"),
                    site["pattern"]
                        .as_str()
                        .expect("discarded clone site must name its write pattern"),
                );
                assert!(
                    clone_site_ids.contains(&site_id),
                    "discarded clone site {site_id:?} must have source-read provenance"
                );
            }
            "derived" | "blocked" | "out_of_reachable_closure" | "provenance_sink" => {
                assert_eq!(
                    site["reroute_required"].as_bool(),
                    Some(false),
                    "non-rerouted write site for {field:?} must not be sent through P2"
                );
            }
            unexpected => panic!(
                "CR733 write-site record for {field:?} has unsupported classification {unexpected:?}"
            ),
        }
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(|path| path.parent())
        .expect("engine crate must be nested below the repository root");
    let output_path =
        std::env::temp_dir().join(format!("cr733-mutation-census-{}.json", std::process::id()));
    let _ = fs::remove_file(&output_path);

    let output = Command::new("python3")
        .arg(repo_root.join("scripts/cr733_mutation_census.py"))
        .arg("--json")
        .arg(&output_path)
        .current_dir(repo_root)
        .output()
        .expect("python3 must start the CR733 census generator");
    assert!(
        output.status.success(),
        "CR733 census generation failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );

    let census_text = fs::read_to_string(&output_path)
        .expect("successful CR733 census generation must produce its JSON output");
    fs::remove_file(&output_path).expect("remove temporary CR733 census output");
    let census: Value =
        serde_json::from_str(&census_text).expect("fresh CR733 census must be valid JSON");

    let mut census_fields = BTreeSet::new();
    let mut reachable_fields = BTreeSet::new();
    for site in census["sites"]
        .as_array()
        .expect("fresh CR733 census must contain a sites array")
    {
        if site["family"].as_str() != Some("write") {
            continue;
        }
        let Some(field) = site["field"].as_str() else {
            continue;
        };
        census_fields.insert(field.to_owned());
        if site["reachable"].as_bool() == Some(true) {
            reachable_fields.insert(field.to_owned());
        }
    }

    let matrix_fields: BTreeSet<_> = matrix_field_counts.keys().cloned().collect();
    let missing: Vec<_> = census_fields.difference(&matrix_fields).cloned().collect();
    let nonexistent: Vec<_> = matrix_fields.difference(&census_fields).cloned().collect();
    assert!(
        missing.is_empty(),
        "fresh CR733 write-family fields missing from the authority matrix: {missing:?}"
    );
    assert!(
        nonexistent.is_empty(),
        "CR733 authority matrix references fields absent from the fresh census: {nonexistent:?}"
    );

    for field in &census_fields {
        assert_eq!(
            matrix_field_counts.get(field),
            Some(&1),
            "CR733 authority matrix must map write-family field {field:?} exactly once"
        );
    }
    for field in &reachable_fields {
        assert!(
            matrix_field_counts.contains_key(field),
            "new reachable CR733 write-family field {field:?} is unmapped"
        );
    }

    // Everything below pins exact census counts and site identities (including
    // line numbers) for every scanned engine file. Running those pins
    // unconditionally would fail this test on any unrelated engine edit until
    // the fixtures are regenerated, red-locking shared CI. They are therefore
    // opt-in: the CR733 pipeline (and any future dedicated CI gate) sets
    // CR733_CENSUS_STRICT. The field-set ratchet above stays always-on — a new
    // reachable write-family field without a matrix row still fails everywhere.
    if std::env::var_os("CR733_CENSUS_STRICT").is_none() {
        return;
    }

    let summary = &census["summary"];
    assert_eq!(
        matrix["census"]["site_count"].as_u64(),
        Some(
            census["sites"]
                .as_array()
                .expect("fresh CR733 census must contain a sites array")
                .len() as u64
        ),
        "authority-matrix census site-count pin must match a fresh census"
    );
    for family in ["write", "rng", "allocator", "event_emission", "information"] {
        assert_eq!(
            matrix["census"]["family_counts"][family].as_u64(),
            summary["per_family_counts"][family].as_u64(),
            "authority-matrix census pin for {family:?} must match a fresh census"
        );
    }

    let mut expected_write_site_counts = BTreeMap::new();
    let mut classified_write_site_counts = BTreeMap::new();
    for site in census["sites"]
        .as_array()
        .expect("fresh CR733 census must contain a sites array")
        .iter()
        .filter(|site| site["family"].as_str() == Some("write"))
    {
        *expected_write_site_counts
            .entry(write_site_identity(site))
            .or_insert(0_usize) += 1;
    }
    for site in classified_sites {
        *classified_write_site_counts
            .entry(write_site_identity(site))
            .or_insert(0_usize) += 1;
    }
    assert_eq!(
        classified_write_site_counts, expected_write_site_counts,
        "CR733 write-site classifications must mirror every fresh write-family census site exactly"
    );

    let mut expected_rng_allocator_counts = BTreeMap::new();
    let mut mapped_rng_allocator_counts = BTreeMap::new();
    let mut expected_side_effect_counts = BTreeMap::new();
    let mut mapped_side_effect_counts = BTreeMap::new();
    for site in census["sites"]
        .as_array()
        .expect("fresh CR733 census must contain a sites array")
    {
        match site["family"].as_str() {
            Some("rng" | "allocator") => {
                *expected_rng_allocator_counts
                    .entry(non_write_site_identity(site))
                    .or_insert(0_usize) += 1;
            }
            Some("event_emission" | "information") => {
                *expected_side_effect_counts
                    .entry(non_write_site_identity(site))
                    .or_insert(0_usize) += 1;
            }
            Some("write") => {}
            other => panic!("unexpected CR733 census family {other:?}"),
        }
    }
    for entry in rng_allocator_sites {
        *mapped_rng_allocator_counts
            .entry(non_write_site_identity(&entry["site"]))
            .or_insert(0_usize) += 1;
    }
    for entry in side_effect_sites {
        *mapped_side_effect_counts
            .entry(non_write_site_identity(&entry["site"]))
            .or_insert(0_usize) += 1;
    }
    assert_eq!(
        mapped_rng_allocator_counts, expected_rng_allocator_counts,
        "CR733 RNG/allocator receipts must mirror every fresh census site exactly"
    );
    assert_eq!(
        mapped_side_effect_counts, expected_side_effect_counts,
        "CR733 event/information map must mirror every fresh census site exactly"
    );
}
