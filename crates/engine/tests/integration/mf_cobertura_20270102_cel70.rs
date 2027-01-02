//! MagicFinder coverage block cel70: "As [this permanent] transforms into …"
//! abilities applied while the permanent transforms (CR 712.20).

use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::scenario_db::GameScenarioDbExt;
use engine::types::ability::ChoiceType;
use engine::types::actions::GameAction;
use engine::types::game_state::{DayNight, SpellCastRecord, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::replacements::ReplacementEvent;
use engine::types::zones::Zone;

use crate::support::shared_card_db;

const P2: PlayerId = PlayerId(2);

const CURSE_OF_LEECHES: &str = "Curse of Leeches";
const LEECHING_LURKER: &str = "Leeching Lurker";
const CURSE_OF_LEECHES_ORACLE: &str = "Enchant player\nAs this permanent transforms into Curse of Leeches, attach it to a player.\nAt the beginning of enchanted player's upkeep, they lose 1 life and you gain 1 life.\nDaybound (If a player casts no spells during their own turn, it becomes night next turn.)";
const LEYLINE_OF_SANCTITY: &str = "If this card is in your opening hand, you may begin the game with it on the battlefield.\nYou have hexproof. (You can't be the target of spells or abilities your opponents control.)";

/// Three players in P0's end step at night. P0 controls Curse of Leeches showing its
/// nightbound face, Leeching Lurker; P2 has hexproof (Leyline of Sanctity). P0 cast two
/// spells this turn, so CR 731.2b makes it day in P1's untap step.
struct Board {
    runner: GameRunner,
    curse: ObjectId,
}

fn board() -> Option<Board> {
    let db = shared_card_db()?;
    assert_eq!(
        db.get_face_by_name(CURSE_OF_LEECHES)
            .expect("Curse of Leeches is in the card database")
            .oracle_text
            .as_deref(),
        Some(CURSE_OF_LEECHES_ORACLE),
        "the verbatim printed Oracle text"
    );
    let mut scenario = GameScenario::new_n_player(3, 70);
    scenario.at_phase(Phase::End);
    // Staged in exile, and put onto the battlefield at night below.
    let curse = scenario.add_real_card(P0, CURSE_OF_LEECHES, Zone::Exile, db);
    scenario.add_enchantment_from_oracle(P2, "Leyline of Sanctity", LEYLINE_OF_SANCTITY);
    for seat in 0..3 {
        scenario.with_library_top(PlayerId(seat), &["Top 1", "Top 2", "Top 3", "Top 4"]);
    }
    let mut runner = scenario.build();
    engine::game::rehydrate_game_from_card_db(runner.state_mut(), db);

    let front = &runner.state().objects[&curse];
    assert_eq!(front.name, CURSE_OF_LEECHES);
    // CR 712.20: the ability is applied while the permanent transforms, so the real
    // card carries it as a `Transform` replacement, not a trigger.
    assert!(
        front
            .replacement_definitions
            .iter_unchecked()
            .any(|replacement| replacement.event == ReplacementEvent::Transform),
        "stale fixture: regenerate crates/engine/tests/fixtures/integration_cards/"
    );

    runner.state_mut().day_night = Some(DayNight::Night);
    // CR 702.145b: a daybound permanent put onto the battlefield at night enters
    // transformed, as Leeching Lurker, so it is not an Aura entering.
    engine::game::zones::move_to_zone(
        runner.state_mut(),
        curse,
        Zone::Battlefield,
        &mut Vec::new(),
    );
    assert_eq!(runner.state().objects[&curse].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&curse].name, LEECHING_LURKER);
    assert_eq!(runner.state().objects[&curse].attached_to, None);
    // CR 731.2b: the previous turn's active player cast two spells.
    runner
        .state_mut()
        .spells_cast_this_turn_by_player
        .insert(P0, (0..2).map(|_| SpellCastRecord::default()).collect());
    Some(Board { runner, curse })
}

/// CR 117.3a + CR 502.4: after the answer the turn goes on from the untap step; every
/// player passes priority (resolving what is on the stack) until P1's draw step.
fn pass_until_draw(runner: &mut GameRunner) {
    for _ in 0..40 {
        if runner.state().phase == Phase::Draw {
            return;
        }
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt before the draw step: {other:?}"),
        }
    }
    panic!("the turn never reached the draw step");
}

/// Passes priority until `P1`'s untap step asks P0 for the player, and returns the
/// offered players.
fn reach_the_player_choice(runner: &mut GameRunner) -> Vec<String> {
    for _ in 0..40 {
        match &runner.state().waiting_for {
            WaitingFor::NamedChoice {
                choice_type,
                options,
                player,
                ..
            } => {
                assert!(
                    matches!(choice_type, ChoiceType::Player { .. }),
                    "got {choice_type:?}"
                );
                assert_eq!(*player, P0, "the Curse's controller chooses");
                return options.clone();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt before the player choice: {other:?}"),
        }
    }
    panic!("the transform never asked for a player");
}

/// CR 712.20 + CR 303.4b + CR 115.10a: as it becomes day in P1's untap step, Leeching
/// Lurker transforms into Curse of Leeches and its controller chooses a player to attach
/// it to while it transforms. The player is not targeted, so P2's hexproof does not stop
/// it. Attached as it turns face up, the Aura is never unattached, so CR 704.5m does not
/// put it into the graveyard.
#[test]
fn curse_of_leeches_attaches_to_a_chosen_player_even_with_hexproof() {
    let Some(Board { mut runner, curse }) = board() else {
        return;
    };
    let offered = reach_the_player_choice(&mut runner);
    assert_eq!(
        (runner.state().active_player, runner.state().phase),
        (P1, Phase::Untap),
        "reach: the choice is asked in P1's untap step"
    );
    assert_eq!(runner.state().day_night, Some(DayNight::Day));
    assert_eq!(runner.state().objects[&curse].name, CURSE_OF_LEECHES);
    for seat in ["0", "1", "2"] {
        assert!(offered.iter().any(|o| o == seat), "{seat} in {offered:?}");
    }
    runner
        .act(GameAction::ChooseOption {
            choice: P2.0.to_string(),
        })
        .expect("choose P2");
    pass_until_draw(&mut runner);

    let object = &runner.state().objects[&curse];
    assert_eq!(
        (object.zone, object.name.as_str(), object.attached_to),
        (
            Zone::Battlefield,
            CURSE_OF_LEECHES,
            Some(AttachTarget::Player(P2))
        )
    );
    // CR 502.3: the untap step went on after the answer.
    assert_eq!(
        (runner.state().active_player, runner.state().phase),
        (P1, Phase::Draw)
    );
    // P1 is not the enchanted player: no drain in P1's upkeep.
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 20, 20]);
}

/// CR 712.20 + CR 303.4b: chosen as the Curse transforms, P1 is the enchanted player, and
/// its upkeep in that same turn drains it: P1 loses 1 life and P0 gains 1.
#[test]
fn curse_of_leeches_drains_the_chosen_player_at_its_upkeep() {
    let Some(Board { mut runner, curse }) = board() else {
        return;
    };
    reach_the_player_choice(&mut runner);
    runner
        .act(GameAction::ChooseOption {
            choice: P1.0.to_string(),
        })
        .expect("choose P1");
    pass_until_draw(&mut runner);

    assert_eq!(
        runner.state().objects[&curse].attached_to,
        Some(AttachTarget::Player(P1))
    );
    assert_eq!(
        (runner.state().active_player, runner.state().phase),
        (P1, Phase::Draw)
    );
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![21, 19, 20]);
}
