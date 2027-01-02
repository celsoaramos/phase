//! CR 603.2 + CR 115.1 + CR 601.2c: Oath of Scholars, Oath of Mages and Oath of
//! Ghouls — the Exodus Oath cycle's "target player who has more cards in hand /
//! more life than they do" and "whose graveyard has fewer creature cards in it
//! than their graveyard does", each "and is their opponent". "They" is the
//! upkeep player, the player the triggering event names, so the comparison is
//! anchored on that player's own value, not on the enchantment's controller.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use engine::types::TargetRef;

const OATH_OF_SCHOLARS: &str = "At the beginning of each player's upkeep, that player chooses target player who has more cards in hand than they do and is their opponent. The first player may discard their hand and draw three cards.";

const OATH_OF_MAGES: &str = "At the beginning of each player's upkeep, that player chooses target player who has more life than they do and is their opponent. The first player may have this enchantment deal 1 damage to the second player.";

const OATH_OF_GHOULS: &str = "At the beginning of each player's upkeep, that player chooses target player whose graveyard has fewer creature cards in it than their graveyard does and is their opponent. The first player may return a creature card from their graveyard to their hand.";

const P2: PlayerId = PlayerId(2);

/// Continue inside the current upkeep step, returning the next prompt other
/// than priority, or `None` once the step ends (CR 603.3d: an ability with no
/// legal target is removed from the stack and raises no prompt).
fn prompt_in_current_upkeep(runner: &mut GameRunner) -> Option<WaitingFor> {
    let upkeep_player = runner.state().active_player;
    for _ in 0..200 {
        if runner.state().phase != Phase::Upkeep || runner.state().active_player != upkeep_player {
            return None;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).ok();
            }
            other => return Some(other),
        }
    }
    panic!("upkeep step never ended");
}

/// Advance to the next upkeep step and report whose it is, plus its first prompt.
fn next_upkeep_prompt(runner: &mut GameRunner) -> (PlayerId, Option<WaitingFor>) {
    let mut left_current_step = runner.state().phase != Phase::Upkeep;
    for _ in 0..600 {
        let in_upkeep = runner.state().phase == Phase::Upkeep;
        if !left_current_step {
            left_current_step = !in_upkeep;
        } else if in_upkeep {
            let upkeep_player = runner.state().active_player;
            return (upkeep_player, prompt_in_current_upkeep(runner));
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).ok();
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner
                    .act(GameAction::DeclareAttackers {
                        attacks: vec![],
                        bands: vec![],
                    })
                    .ok();
            }
            other => panic!("unexpected prompt outside an upkeep step: {other:?}"),
        }
    }
    panic!("game did not reach an upkeep step");
}

/// Assert the prompt is the Oath's target announcement by `announcer` over
/// exactly the players in `legal` (any order), and answer it with `choice`.
fn announce_target(
    runner: &mut GameRunner,
    prompt: Option<WaitingFor>,
    announcer: PlayerId,
    legal: &[PlayerId],
    choice: PlayerId,
) {
    let Some(WaitingFor::TriggerTargetSelection {
        player, selection, ..
    }) = prompt
    else {
        panic!("expected the Oath's target announcement, got {prompt:?}");
    };
    assert_eq!(player, announcer, "the upkeep player announces the target");
    let mut offered: Vec<PlayerId> = selection
        .current_legal_targets
        .iter()
        .map(|target| match target {
            TargetRef::Player(pid) => *pid,
            other => panic!("a player target was expected, got {other:?}"),
        })
        .collect();
    offered.sort_by_key(|pid| pid.0);
    let mut expected = legal.to_vec();
    expected.sort_by_key(|pid| pid.0);
    assert_eq!(offered, expected, "legal targets");
    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Player(choice)],
        })
        .expect("announcing a legal target must be accepted");
}

/// Answer the Oath's "may" for `player`.
fn decide_optional(runner: &mut GameRunner, player: PlayerId, accept: bool) {
    match prompt_in_current_upkeep(runner) {
        Some(WaitingFor::OptionalEffectChoice {
            player: chooser, ..
        }) => {
            assert_eq!(chooser, player, "the first player makes the Oath's choice");
        }
        other => panic!("expected the Oath's optional effect, got {other:?}"),
    }
    runner
        .act(GameAction::DecideOptionalEffect { accept })
        .expect("the Oath's effect is a 'may'");
}

fn zone_count(runner: &GameRunner, player: PlayerId, zone: Zone) -> usize {
    let state = runner.state();
    let p = state
        .players
        .iter()
        .find(|p| p.id == player)
        .expect("player");
    match zone {
        Zone::Hand => p.hand.len(),
        Zone::Graveyard => p.graveyard.len(),
        other => panic!("unexpected zone {other:?}"),
    }
}

fn scholars_scenario() -> GameRunner {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    for &pid in &[P0, P1, P2] {
        scenario.with_library_top(pid, &["Lib A", "Lib B", "Lib C", "Lib D", "Lib E", "Lib F"]);
    }
    scenario.add_enchantment_from_oracle(P0, "Oath of Scholars", OATH_OF_SCHOLARS);
    scenario.with_cards_in_hand(P0, &["H0a", "H0b", "H0c", "H0d", "H0e"]);
    scenario.with_cards_in_hand(P1, &["H1a"]);
    scenario.with_cards_in_hand(P2, &["H2a", "H2b"]);
    scenario.build()
}

/// CR 603.2 + CR 115.1: on P1's upkeep (one card in hand) both opponents with
/// more cards are legal; P1 discards their hand and draws three (CR 701.9a +
/// CR 121.1). On P2's upkeep (two cards) P1, now ahead with three, joins P0.
#[test]
fn oath_of_scholars_targets_players_with_more_cards_than_the_upkeep_player() {
    let mut runner = scholars_scenario();

    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P1);
    announce_target(&mut runner, prompt, P1, &[P0, P2], P2);
    decide_optional(&mut runner, P1, true);
    let _ = prompt_in_current_upkeep(&mut runner);
    assert_eq!(
        zone_count(&runner, P1, Zone::Graveyard),
        1,
        "P1 discarded their one card"
    );
    assert!(
        zone_count(&runner, P1, Zone::Hand) >= 3,
        "P1 drew three cards after discarding"
    );
    assert_eq!(
        zone_count(&runner, P0, Zone::Hand),
        5,
        "P0's hand is untouched"
    );
    assert_eq!(
        zone_count(&runner, P2, Zone::Hand),
        2,
        "the target's hand is untouched"
    );

    // P2's upkeep: P2 has two cards; P0 (five) and P1 (three plus the draw-step
    // card) both have more.
    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P2);
    announce_target(&mut runner, prompt, P2, &[P0, P1], P0);
    decide_optional(&mut runner, P2, false);
    let _ = prompt_in_current_upkeep(&mut runner);
    // The step ends as the stack empties, and the draw step's card joins the
    // two P2 kept.
    assert_eq!(
        zone_count(&runner, P2, Zone::Hand),
        3,
        "declining keeps P2's hand"
    );
    assert_eq!(zone_count(&runner, P2, Zone::Graveyard), 0);
}

/// Control: on the enchantment controller's own upkeep nobody has more cards in
/// hand than P0, so the trigger has no legal target (CR 603.3d) — the
/// comparison is anchored on the upkeep player, not on "you".
#[test]
fn oath_of_scholars_without_a_player_ahead_is_removed_from_the_stack() {
    let mut runner = scholars_scenario();
    let (_, prompt) = next_upkeep_prompt(&mut runner);
    announce_target(&mut runner, prompt, P1, &[P0, P2], P0);
    decide_optional(&mut runner, P1, false);
    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P2);
    announce_target(&mut runner, prompt, P2, &[P0], P0);
    decide_optional(&mut runner, P2, false);

    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P0);
    assert!(
        prompt.is_none(),
        "P0 has the most cards in hand, so no player is a legal target: {prompt:?}"
    );
    assert_eq!(zone_count(&runner, P0, Zone::Graveyard), 0);
}

/// CR 603.2 + CR 115.1 + CR 120.3: Oath of Mages — the upkeep player targets an
/// opponent with more life than they have, and may have the enchantment deal 1
/// damage to that player. On P0's own upkeep, with the most life, nothing
/// happens.
#[test]
fn oath_of_mages_damages_an_opponent_with_more_life_than_the_upkeep_player() {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    for &pid in &[P0, P1, P2] {
        scenario.with_library_top(pid, &["Lib A", "Lib B", "Lib C", "Lib D"]);
    }
    scenario.add_enchantment_from_oracle(P0, "Oath of Mages", OATH_OF_MAGES);
    scenario
        .with_life(P0, 20)
        .with_life(P1, 10)
        .with_life(P2, 15);
    let mut runner = scenario.build();

    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P1);
    announce_target(&mut runner, prompt, P1, &[P0, P2], P2);
    decide_optional(&mut runner, P1, true);
    let _ = prompt_in_current_upkeep(&mut runner);
    assert_eq!(
        runner.life(P2),
        14,
        "the enchantment dealt 1 damage to the second player"
    );
    assert_eq!(runner.life(P0), 20);
    assert_eq!(runner.life(P1), 10);

    // P2 (14) now has less life than P0 only: P1 (10) is not a legal target.
    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P2);
    announce_target(&mut runner, prompt, P2, &[P0], P0);
    decide_optional(&mut runner, P2, true);
    let _ = prompt_in_current_upkeep(&mut runner);
    assert_eq!(runner.life(P0), 19);

    // P0 (19) has the most life: the trigger has no legal target (CR 603.3d).
    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P0);
    assert!(
        prompt.is_none(),
        "no opponent has more life than P0: {prompt:?}"
    );
    assert_eq!(runner.life(P1), 10);
    assert_eq!(runner.life(P2), 14);
}

/// CR 603.2 + CR 404.1: Oath of Ghouls — on P1's upkeep (three creature cards
/// in the graveyard) both opponents with fewer are legal; P1 returns a creature
/// card from their graveyard to their hand. P2 (one creature card, plus a
/// noncreature card that does not count) still has fewer than P1's two. On
/// P0's upkeep (none) nobody has fewer, so the trigger has no legal target.
#[test]
fn oath_of_ghouls_targets_players_with_fewer_creature_cards_in_their_graveyard() {
    let mut scenario = GameScenario::new_n_player(3, 13);
    scenario.at_phase(Phase::PreCombatMain);
    for &pid in &[P0, P1, P2] {
        scenario.with_library_top(pid, &["Lib A", "Lib B", "Lib C", "Lib D"]);
    }
    scenario.add_enchantment_from_oracle(P0, "Oath of Ghouls", OATH_OF_GHOULS);
    for name in ["Ghoul A", "Ghoul B", "Ghoul C"] {
        scenario.add_creature_to_graveyard(P1, name, 2, 2);
    }
    scenario.add_creature_to_graveyard(P2, "Ghoul D", 2, 2);
    scenario.with_graveyard(P2, &["Plain Card"]);
    let mut runner = scenario.build();

    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P1);
    announce_target(&mut runner, prompt, P1, &[P0, P2], P2);
    decide_optional(&mut runner, P1, true);
    while let Some(prompt) = prompt_in_current_upkeep(&mut runner) {
        let action = engine::ai_support::legal_actions(runner.state())
            .into_iter()
            .next()
            .unwrap_or_else(|| panic!("no legal answer to {prompt:?}"));
        runner.act(action).expect("a legal answer");
    }
    assert_eq!(
        zone_count(&runner, P1, Zone::Graveyard),
        2,
        "one creature card left P1's graveyard"
    );
    assert_eq!(
        zone_count(&runner, P2, Zone::Graveyard),
        2,
        "the target's graveyard is untouched"
    );
    let returned = runner.state().players[1]
        .hand
        .iter()
        .filter_map(|id| runner.state().objects.get(id))
        .filter(|obj| obj.name.starts_with("Ghoul"))
        .count();
    assert_eq!(returned, 1, "the returned creature card is in P1's hand");

    // P2's upkeep: one creature card; P0 (none) has fewer, P1 (two) does not.
    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P2);
    announce_target(&mut runner, prompt, P2, &[P0], P0);
    decide_optional(&mut runner, P2, false);

    let (player, prompt) = next_upkeep_prompt(&mut runner);
    assert_eq!(player, P0);
    assert!(
        prompt.is_none(),
        "no opponent has fewer creature cards than P0: {prompt:?}"
    );
}
