//! Relatos da mesa, rodada de 24/12/2026 16h (19h UTC).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{parse_protection_target, Keyword, ProtectionTarget};
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const REBBEC: &str =
    "Artifacts you control have protection from each mana value among artifacts you control.";

/// P0's board from the reports: Rebbec, a mana-value-0 Construct and a mana-value-4 Clock.
struct Board {
    runner: GameRunner,
    construct: ObjectId,
    clock: ObjectId,
    spell: ObjectId,
    zombie: ObjectId,
}

/// `spell_value`: mana value of P1's destroy spell; `zombie_value`: of P1's 5/5 attacker.
fn rebbec_board(spell_value: u32, zombie_value: u32) -> Board {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Rebbec, Architect of Ascension", 3, 4, REBBEC)
        .with_mana_cost(ManaCost::generic(4));
    let construct = scenario
        .add_creature(P0, "Construct", 3, 3)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::NoCost)
        .id();
    let clock = scenario
        .add_artifact_from_oracle(P0, "Clock", "")
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let zombie = scenario
        .add_creature(P1, "Zombie", 5, 5)
        .with_mana_cost(ManaCost::generic(zombie_value))
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P1, "Fell", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(spell_value))
        .id();
    scenario.with_mana_pool(
        P1,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]); spell_value as usize],
    );
    let mut runner = scenario.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    runner.state_mut().layers_dirty.mark_full();
    Board {
        runner,
        construct,
        clock,
        spell,
        zombie,
    }
}

/// Whether P1's "Destroy target creature." may target the Construct. Rebbec and the Zombie
/// are always legal, so the engine asks.
fn construct_is_a_legal_target(mut board: Board) -> bool {
    let card_id = board.runner.state().objects[&board.spell].card_id;
    board
        .runner
        .act(GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P1 casts the spell");
    let WaitingFor::TargetSelection { selection, .. } = &board.runner.state().waiting_for else {
        panic!("reach: {:?}", board.runner.state().waiting_for);
    };
    selection
        .current_legal_targets
        .contains(&TargetRef::Object(board.construct))
}

/// Relato f9f27ce5: Fell the Profane (mana value 4) destroyed a Construct while Unwinding
/// Clock (mana value 4) was on the board. CR 702.16b.
#[test]
fn rebbec_stops_a_spell_whose_mana_value_is_among_your_artifacts() {
    assert!(!construct_is_a_legal_target(rebbec_board(4, 0)));
    assert!(
        construct_is_a_legal_target(rebbec_board(3, 0)),
        "no artifact has mana value 3"
    );
}

/// CR 611.3a: the set of mana values follows the board.
#[test]
fn rebbec_protection_follows_the_artifacts_on_the_board() {
    let mut board = rebbec_board(4, 0);
    let clock = board.clock;
    engine::game::zones::move_to_zone(
        board.runner.state_mut(),
        clock,
        Zone::Graveyard,
        &mut Vec::new(),
    );
    assert!(construct_is_a_legal_target(board));
}

/// An artifact that enters later protects the ones already there, and the entrant itself.
#[test]
fn an_entering_artifact_extends_rebbec_to_the_ones_already_there() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario
        .add_creature_from_oracle(P0, "Rebbec, Architect of Ascension", 3, 4, REBBEC)
        .with_mana_cost(ManaCost::generic(4));
    let construct = scenario
        .add_creature(P0, "Construct", 3, 3)
        .as_artifact_creature()
        .with_mana_cost(ManaCost::NoCost)
        .id();
    let ring = scenario
        .add_artifact_to_hand_from_oracle(P0, "Ring", "")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]); 2],
    );
    let mut runner = scenario.build();
    let count = |runner: &GameRunner, id| {
        runner.state().objects[&id]
            .keywords
            .iter()
            .filter(|k| matches!(k, Keyword::Protection(_)))
            .count()
    };
    runner.state_mut().layers_dirty.mark_full();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(count(&runner, construct), 1, "mana value 0 only");
    runner.cast(ring).resolve();
    assert_eq!(count(&runner, construct), 2, "mana values 0 and 2");
    assert_eq!(count(&runner, ring), 2);
}

/// Relato b15f68cb: a Zombie token (mana value 0) killed a Construct token (mana value 0) that
/// blocked it. CR 702.16e.
fn construct_survives_blocking(zombie_value: u32) -> bool {
    let mut board = rebbec_board(4, zombie_value);
    let (construct, zombie) = (board.construct, board.zombie);
    board.runner.advance_to_combat();
    board
        .runner
        .declare_attackers(&[(zombie, AttackTarget::Player(P0))])
        .expect("P1 attacks");
    board.runner.pass_both_players();
    board
        .runner
        .declare_blockers(&[(construct, zombie)])
        .expect("P0 blocks");
    board.runner.combat_damage();
    board.runner.state().objects[&construct].zone == Zone::Battlefield
}

#[test]
fn rebbec_prevents_damage_from_a_mana_value_among_your_artifacts() {
    assert!(construct_survives_blocking(0));
    assert!(
        !construct_survives_blocking(3),
        "no artifact has mana value 3"
    );
}

#[test]
fn the_mana_value_population_is_typed_and_round_trips() {
    let quality = parse_protection_target("each mana value among artifacts you control");
    assert!(matches!(quality, ProtectionTarget::EachManaValueAmong(_)));
    let wire = serde_json::to_value(&quality).unwrap();
    assert_eq!(
        serde_json::from_value::<ProtectionTarget>(wire).unwrap(),
        quality
    );
}
