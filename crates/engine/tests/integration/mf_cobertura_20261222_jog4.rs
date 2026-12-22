//! Cobertura (faixa A, bloco jog4): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::events::GameEvent;
use engine::types::game_state::GameRng;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

// ---------------------------------------------------------------------------
// Each player's own coin (CR 705.1 + CR 705.2): Goblin Assassin
// ---------------------------------------------------------------------------

const GOBLIN_ASSASSIN: &str = "Whenever this creature or another Goblin enters, each player flips a coin. Each player whose coin comes up tails sacrifices a creature of their choice.";

/// Outcome of casting Goblin Assassin with the RNG reset to one seed: the
/// players whose coin came up tails (in the engine's flip vocabulary, a lost
/// flip), whether each player still has their creature, and how many coins
/// were flipped.
struct Flips {
    tails: Vec<PlayerId>,
    assassin_kept: bool,
    bear_kept: bool,
    coins: usize,
}

/// P0 casts Goblin Assassin; P1 controls a Bear. Each player controls exactly
/// one creature when the trigger resolves, so the sacrifice needs no choice.
fn assassin_enters(seed: u64) -> Flips {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Top A", "Top B"]);
    scenario.with_library_top(P1, &["Other A", "Other B"]);
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let assassin = scenario
        .add_creature_to_hand_from_oracle(P0, "Goblin Assassin", 2, 2, GOBLIN_ASSASSIN)
        .with_subtypes(vec!["Goblin", "Assassin"])
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let mut committed = runner.cast(assassin).commit();
    let state = committed.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
    let outcome = committed.resolve();
    let flips: Vec<(PlayerId, bool)> = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, won } => Some((*player_id, *won)),
            _ => None,
        })
        .collect();
    assert!(runner.state().stack.is_empty(), "the trigger resolved");
    let state = runner.state();
    Flips {
        tails: flips
            .iter()
            .filter(|(_, won)| !won)
            .map(|(player, _)| *player)
            .collect(),
        assassin_kept: state.objects[&assassin].zone == Zone::Battlefield,
        bear_kept: state.objects[&bear].zone == Zone::Battlefield,
        coins: flips.len(),
    }
}

/// CR 705.1 + CR 608.2c: every player flips, and only the players whose coin
/// came up tails sacrifice; a player whose coin came up heads keeps their
/// creature. Across seeds the four outcomes all occur.
#[test]
fn goblin_assassin_sacrifices_only_for_the_players_whose_coin_came_up_tails() {
    let mut seen = [[false; 2]; 2];
    for seed in 0..48 {
        let flips = assassin_enters(seed);
        assert_eq!(flips.coins, 2, "each player flips one coin (seed {seed})");
        let p0_tails = flips.tails.contains(&P0);
        let p1_tails = flips.tails.contains(&P1);
        assert_eq!(
            flips.assassin_kept, !p0_tails,
            "P0 sacrifices only on tails (seed {seed})"
        );
        assert_eq!(
            flips.bear_kept, !p1_tails,
            "P1 sacrifices only on tails (seed {seed})"
        );
        seen[usize::from(p0_tails)][usize::from(p1_tails)] = true;
    }
    assert!(
        seen.iter().flatten().all(|outcome| *outcome),
        "heads/heads, heads/tails, tails/heads and tails/tails all occur: {seen:?}"
    );
}
