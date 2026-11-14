//! Field reports of 2026-12-08 19h (MagicFinder table, solo vs. AI).
//!
//! - Jhoira's Timebug: "{T}: Choose target permanent you control or suspended
//!   card you own" only offered permanents. The cards Jhoira of the Ghitu
//!   suspended (in exile, with time counters) could not be chosen.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::keywords::Keyword;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const TIMEBUG: &str = "{T}: Choose target permanent you control or suspended card you own. \
If that permanent or card has a time counter on it, you may remove a time counter from it \
or put another time counter on it.";

fn suspend() -> Keyword {
    Keyword::Suspend {
        count: 4,
        cost: ManaCost::Cost {
            generic: 0,
            shards: vec![],
        },
    }
}

/// CR 702.62b + CR 108.3: a suspended card the controller owns is a legal
/// target of the Timebug; a suspended card the opponent owns is not.
#[test]
fn jhoiras_timebug_targets_a_suspended_card_you_own() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let timebug = scenario
        .add_artifact_from_oracle(P0, "Jhoira's Timebug", TIMEBUG)
        .id();
    let mine = scenario
        .add_spell_to_exile(P0, "Aminatou's Augury", false)
        .with_keyword(suspend())
        .id();
    scenario.with_counter(mine, CounterType::Time, 3);
    let theirs = scenario
        .add_spell_to_exile(P1, "Their Suspended Card", false)
        .with_keyword(suspend())
        .id();
    scenario.with_counter(theirs, CounterType::Time, 3);
    let mut runner = scenario.build();

    let ability_index = runner.state().objects[&timebug]
        .abilities
        .iter()
        .position(|a| {
            a.description
                .as_deref()
                .is_some_and(|d| d.contains("suspended"))
        })
        .expect("the Timebug's activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: timebug,
            ability_index,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("activate the Timebug");

    let legal = engine::ai_support::legal_actions(runner.state());
    let offered = |id| {
        legal
            .iter()
            .any(|a| format!("{a:?}").contains(&format!("Object(ObjectId({}))", id)))
    };
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ),
        "the Timebug asks for its target: {:?}",
        runner.state().waiting_for
    );
    assert!(
        offered(mine.0),
        "the suspended card the controller owns must be offered: {legal:?}"
    );
    assert!(
        !offered(theirs.0),
        "a suspended card the opponent owns is not \"you own\": {legal:?}"
    );
    assert_eq!(runner.state().objects[&mine].zone, Zone::Exile);
}
