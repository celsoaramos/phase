//! Regeneration shield with nothing to stop (MagicFinder report, 2026-12-14).
//!
//! In the opponent's upkeep, stack empty, no creature anywhere, the AI
//! sacrificed Welding Jar for a shield. The shield waits for the threat: a
//! destroy effect on the stack, or combat damage on a creature in combat.
//!
//! ```text
//! Welding Jar  {0}  Artifact
//!   Sacrifice Welding Jar: Regenerate target artifact.
//! ```

use std::sync::Arc;

use engine::game::combat::{AttackTarget, AttackerInfo, CombatState};
use engine::game::zones::create_object;
use engine::parser::oracle::parse_oracle_text;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

use engine::ai_support::{ActionMetadata, AiDecisionContext, CandidateAction, TacticalClass};

use crate::config::{create_config, AiConfig, AiDifficulty, Platform};
use crate::context::AiContext;
use crate::policies::context::{PolicyContext, SearchDepth};
use crate::policies::regeneration_window::RegenerationWindowPolicy;
use crate::policies::registry::{PolicyVerdict, TacticalPolicy};
use crate::score_candidates;
use crate::session::AiSession;

const AI: PlayerId = PlayerId(0);
const OPP: PlayerId = PlayerId(1);

struct Board {
    state: GameState,
    jar: ObjectId,
}

fn artifact(
    state: &mut GameState,
    card: u64,
    name: &str,
    oracle: &str,
    creature: bool,
) -> ObjectId {
    let id = create_object(state, CardId(card), AI, name.to_string(), Zone::Battlefield);
    let mut types = vec!["Artifact".to_string()];
    if creature {
        types.push("Creature".to_string());
    }
    let parsed = parse_oracle_text(oracle, name, &[], &types, &[]);
    let obj = state.objects.get_mut(&id).unwrap();
    obj.card_types.core_types.push(CoreType::Artifact);
    if creature {
        obj.card_types.core_types.push(CoreType::Creature);
        obj.power = Some(2);
        obj.toughness = Some(2);
        obj.summoning_sick = false;
    }
    *Arc::make_mut(&mut obj.abilities) = parsed.abilities;
    id
}

/// `attacking`: an AI artifact creature attacks and is blocked (DeclareBlockers).
fn build(attacking: bool) -> Board {
    let mut state = GameState::new_two_player(4242);
    let jar = artifact(
        &mut state,
        9301,
        "Welding Jar",
        "Sacrifice Welding Jar: Regenerate target artifact.",
        false,
    );
    let golem = artifact(&mut state, 9302, "Test Golem", "", true);
    if attacking {
        state.phase = Phase::DeclareBlockers;
        state.active_player = AI;
        let blocker = create_object(
            &mut state,
            CardId(9303),
            OPP,
            "Bear".to_string(),
            Zone::Battlefield,
        );
        {
            let b = state.objects.get_mut(&blocker).unwrap();
            b.card_types.core_types.push(CoreType::Creature);
            b.power = Some(3);
            b.toughness = Some(3);
        }
        let mut combat = CombatState::default();
        combat.attackers.push(AttackerInfo {
            object_id: golem,
            defending_player: OPP,
            attack_target: AttackTarget::Player(OPP),
            blocked: true,
            band_id: None,
            declaration_basis: Default::default(),
        });
        combat.blocker_assignments.insert(golem, vec![blocker]);
        combat.blocker_to_attacker.insert(blocker, vec![golem]);
        combat.blockers_declared_by.push(OPP);
        state.combat = Some(combat);
        state.objects.get_mut(&golem).unwrap().tapped = true;
    } else {
        // The report: the opponent's upkeep, nothing on the stack.
        state.phase = Phase::Upkeep;
        state.active_player = OPP;
    }
    state.priority_player = AI;
    state.waiting_for = WaitingFor::Priority { player: AI };
    Board { state, jar }
}

fn verdict(board: &Board) -> PolicyVerdict {
    let config = AiConfig::default();
    let mut session = AiSession::empty();
    session.features.insert(AI, Default::default());
    let mut context = AiContext::empty(&config.weights);
    context.session = Arc::new(session);
    context.player = AI;
    let candidate = CandidateAction {
        action: GameAction::ActivateAbility {
            source_id: board.jar,
            ability_index: 0,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
        metadata: ActionMetadata::for_actor(Some(AI), TacticalClass::Ability),
    };
    let decision = AiDecisionContext {
        waiting_for: WaitingFor::Priority { player: AI },
        candidates: Vec::new(),
    };
    let ctx = PolicyContext {
        state: &board.state,
        decision: &decision,
        candidate: &candidate,
        ai_player: AI,
        config: &config,
        context: &context,
        cast_facts: None,
        search_depth: SearchDepth::Root,
    };
    RegenerationWindowPolicy.verdict(&ctx)
}

fn reject_kind(v: &PolicyVerdict) -> Option<&'static str> {
    match v {
        PolicyVerdict::Reject { reason } => Some(reason.kind),
        PolicyVerdict::Score { .. } => None,
    }
}

fn jar_score(board: &Board, search: bool) -> (usize, Option<f64>) {
    let offered = engine::ai_support::legal_actions(&board.state)
        .iter()
        .filter(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == board.jar))
        .count();
    let mut config = create_config(AiDifficulty::VeryHard, Platform::Native);
    config.search.enabled = search;
    let score = score_candidates(&board.state, AI, &config)
        .into_iter()
        .find(|(a, _)| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == board.jar))
        .map(|(_, s)| s);
    (offered, score)
}

#[test]
fn welding_jar_is_not_spent_with_nothing_to_stop() {
    let board = build(false);
    assert_eq!(
        reject_kind(&verdict(&board)),
        Some("regeneration_window_no_threat")
    );
    for search in [false, true] {
        let (offered, score) = jar_score(&board, search);
        assert!(offered > 0, "fixture must offer the Welding Jar activation");
        if let Some(score) = score {
            assert!(
                score.is_infinite() && score.is_sign_negative(),
                "search={search}: empty-stack regeneration must be rejected, got {score}"
            );
        }
    }
}

#[test]
fn welding_jar_shields_a_blocked_artifact_creature_before_combat_damage() {
    let board = build(true);
    assert_eq!(reject_kind(&verdict(&board)), None);
}

// ---------------------------------------------------------------------------
// Report 2026-12-20: Stroke of Midnight on the AI's commander (a creature, not
// an artifact). The AI answered by sacrificing Welding Jar to regenerate
// Springleaf Drum, which nothing on the stack could destroy.
// ---------------------------------------------------------------------------

/// Puts a destroy spell controlled by OPP on the stack, aimed at `target`
/// (`mass`: "Destroy all artifacts" instead, with no target).
fn push_destroy(board: &mut Board, target: Option<ObjectId>) {
    use engine::types::ability::{
        Effect, ResolvedAbility, TargetFilter, TargetRef, TypeFilter, TypedFilter,
    };
    use engine::types::game_state::{StackEntry, StackEntryKind};
    let state = &mut board.state;
    let source = create_object(
        state,
        CardId(9310),
        OPP,
        "Destroy Spell".to_string(),
        Zone::Stack,
    );
    let (effect, targets) = match target {
        Some(id) => (
            Effect::Destroy {
                target: TargetFilter::Typed(TypedFilter::permanent()),
                cant_regenerate: false,
            },
            vec![TargetRef::Object(id)],
        ),
        None => (
            Effect::DestroyAll {
                target: TargetFilter::Typed(TypedFilter::new(TypeFilter::Artifact)),
                cant_regenerate: false,
            },
            vec![],
        ),
    };
    state.stack.push_back(StackEntry {
        id: source,
        source_id: source,
        controller: OPP,
        kind: StackEntryKind::Spell {
            card_id: CardId(9310),
            ability: Some(Box::new(ResolvedAbility::new(effect, targets, source, OPP))),
            casting_variant: Default::default(),
            actual_mana_spent: 0,
        },
    });
}

fn add_ai_creature(board: &mut Board) -> ObjectId {
    let id = create_object(
        &mut board.state,
        CardId(9311),
        AI,
        "Magda".to_string(),
        Zone::Battlefield,
    );
    let obj = board.state.objects.get_mut(&id).unwrap();
    obj.card_types.core_types.push(CoreType::Creature);
    obj.power = Some(2);
    obj.toughness = Some(2);
    id
}

#[test]
fn welding_jar_is_not_spent_when_the_destroy_aims_at_a_non_artifact() {
    let mut board = build(false);
    let commander = add_ai_creature(&mut board);
    push_destroy(&mut board, Some(commander));
    assert_eq!(
        reject_kind(&verdict(&board)),
        Some("regeneration_window_threat_elsewhere")
    );
}

#[test]
fn welding_jar_answers_a_destroy_aimed_at_an_artifact() {
    let mut board = build(false);
    let golem = board
        .state
        .battlefield
        .iter()
        .copied()
        .find(|id| board.state.objects[id].name == "Test Golem")
        .unwrap();
    push_destroy(&mut board, Some(golem));
    assert_eq!(reject_kind(&verdict(&board)), None);
}

#[test]
fn welding_jar_answers_a_sweeper() {
    let mut board = build(false);
    push_destroy(&mut board, None);
    assert_eq!(reject_kind(&verdict(&board)), None);
}
