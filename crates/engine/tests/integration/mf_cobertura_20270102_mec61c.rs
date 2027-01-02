//! Cobertura (faixa C, mec61c): Thran Turbine — the upkeep mana that can't be
//! spent to cast spells.

use engine::ai_support::legal_actions;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaRestriction, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const THRAN_TURBINE: &str =
    "At the beginning of your upkeep, you may add {C}{C}. This mana can't be spent to cast spells.";

const PUMPER: &str = "{2}: This creature gets +1/+0 until end of turn.";

/// Plays on, without attacking or blocking, until P0's upkeep is quiet;
/// Thran Turbine's "you may" is answered with `accept`.
fn play_to_p0_upkeep(runner: &mut GameRunner, accept: bool) {
    for _ in 0..400 {
        let state = runner.state();
        if matches!(state.waiting_for, WaitingFor::Priority { .. })
            && state.stack.is_empty()
            && state.active_player == P0
            && state.phase == Phase::Upkeep
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect { accept },
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("never reached P0's upkeep");
}

/// Three players; P0 controls Thran Turbine and a creature with "{2}: +1/+0",
/// and holds a {2} instant. The game starts in P0's postcombat main phase and
/// plays around the table to P0's next upkeep. Returns the runner, the
/// creature and the instant.
fn turbine_upkeep(accept: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut s = GameScenario::new_n_player(3, 61);
    s.at_phase(Phase::PostCombatMain);
    for player in [P0, P1, P2] {
        for index in 0..6 {
            s.add_card_to_library_top(player, &format!("Quiet Card {index}"));
        }
    }
    s.add_artifact_from_oracle(P0, "Thran Turbine", THRAN_TURBINE);
    let pumper = s
        .add_creature_from_oracle(P0, "Forge Hand", 1, 1, PUMPER)
        .id();
    let instant = s
        .add_spell_to_hand_from_oracle(P0, "Quick Study", true, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: Vec::new(),
            generic: 2,
        })
        .id();
    let mut runner = s.build();
    play_to_p0_upkeep(&mut runner, accept);
    (runner, pumper, instant)
}

fn colorless(runner: &GameRunner) -> usize {
    runner.state().players[0]
        .mana_pool
        .count_color(ManaType::Colorless)
}

fn offers_cast(runner: &GameRunner, card: ObjectId) -> bool {
    legal_actions(runner.state()).iter().any(
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == card),
    )
}

fn activate(runner: &mut GameRunner, source: ObjectId) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// CR 503.1 + CR 603.3: the upkeep trigger adds {C}{C} carrying the
/// restriction. CR 106.6: that mana can't pay for the {2} instant, but it pays
/// the creature's {2} activated ability.
#[test]
fn thran_turbine_mana_pays_an_ability_but_not_a_spell() {
    let (mut runner, pumper, instant) = turbine_upkeep(true);
    assert_eq!(colorless(&runner), 2);
    assert!(runner.state().players[0].mana_pool.units().all(|unit| unit
        .restrictions
        .contains(&ManaRestriction::CannotCastSpellFromZone(None))));
    assert!(!offers_cast(&runner, instant), "the mana can't cast spells");
    let card_id = runner.state().objects[&instant].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: instant,
        card_id,
        targets: Vec::new(),
        payment_mode: CastPaymentMode::Auto,
    });
    assert!(
        cast.is_err() || !runner.state().stack.iter().any(|entry| entry.id == instant),
        "the instant is not cast with the Turbine's mana"
    );

    let (mut runner, pumper_again, _) = turbine_upkeep(true);
    assert_eq!(pumper, pumper_again);
    assert!(activate(&mut runner, pumper), "the ability takes the mana");
    runner.resolve_top();
    assert_eq!(colorless(&runner), 0);
    assert_eq!(runner.state().objects[&pumper].power, Some(2));
}

/// Control: declining the "you may" adds nothing, so neither the ability nor
/// the instant can be paid.
#[test]
fn thran_turbine_declined_adds_nothing() {
    let (mut runner, pumper, instant) = turbine_upkeep(false);
    assert_eq!(colorless(&runner), 0);
    assert!(!offers_cast(&runner, instant));
    assert!(!activate(&mut runner, pumper));
}
