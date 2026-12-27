//! Cobertura 27/12, faixa A (jogadores e escolhas), bloco 26: cartas que
//! completam um precon. Cada teste joga a carta pelo motor com o texto Oracle
//! verbatim.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

fn hand_size(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize].hand.len()
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

/// Pin the game's random stream so the next coin flips come out as
/// `outcomes` (true = won).
fn pin_flips(runner: &mut GameRunner, outcomes: &[bool]) {
    use engine::types::game_state::{GameRng, RandomDraw};
    use rand::Rng;
    let seed = (0..1_000_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("a seed yields the requested flips");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = engine::types::game_state::GameRng::seed_from_u64(seed);
}

// --- Yusri, Fortune's Flame ----------------------------------------------------

const YUSRI: &str = "Whenever Yusri attacks, choose a number between 1 and 5. Flip that many coins. For each flip you win, draw a card. For each flip you lose, Yusri deals 2 damage to you. If you won five flips this way, you may cast spells from your hand this turn without paying their mana costs.";

struct YusriRun {
    runner: GameRunner,
    /// Flip results in the order they happened (true = won).
    flips: Vec<bool>,
    /// Who was asked to choose the number.
    asked: Vec<PlayerId>,
    /// A {4}{U} instant in P0's hand: "Draw two cards."
    spell: ObjectId,
}

/// Three-player game: P0's Yusri attacks P1. When the trigger asks, P0
/// chooses `number`; the flips come out as `outcomes`.
fn yusri_attacks(number: u32, outcomes: &[bool]) -> YusriRun {
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let yusri = sc
        .add_creature_from_oracle(P0, "Yusri, Fortune's Flame", 2, 3, YUSRI)
        .with_keyword(Keyword::Flying)
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Costly Insight", true, "Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    for i in 0..10 {
        sc.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&yusri).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(0);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(yusri, AttackTarget::Player(P1))])
        .expect("DeclareAttackers should succeed");
    let mut flips = Vec::new();
    let mut asked = Vec::new();
    let mut pinned = false;
    let mut record = |events: Vec<GameEvent>, flips: &mut Vec<bool>| {
        for event in events {
            if let GameEvent::CoinFlipped { won, .. } = event {
                flips.push(won);
            }
        }
    };
    for _ in 0..40 {
        if !pinned && !runner.state().stack.is_empty() {
            pin_flips(&mut runner, outcomes);
            pinned = true;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                asked.push(player);
                let events = act(
                    &mut runner,
                    GameAction::ChooseOption {
                        choice: number.to_string(),
                    },
                );
                record(events, &mut flips);
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() && pinned => break,
            WaitingFor::Priority { .. } => {
                let events = act(&mut runner, GameAction::PassPriority);
                record(events, &mut flips);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(pinned, "the attack trigger went on the stack");
    YusriRun {
        runner,
        flips,
        asked,
        spell,
    }
}

/// Try to cast the {4}{U} instant with no mana available.
fn cast_costly_insight(run: &mut YusriRun) -> bool {
    let card_id = run.runner.state().objects[&run.spell].card_id;
    let cast = run.runner.act(GameAction::CastSpell {
        object_id: run.spell,
        card_id,
        targets: vec![],
        payment_mode: engine::types::game_state::CastPaymentMode::Auto,
    });
    cast.is_ok() && run.runner.state().stack.iter().any(|e| e.id == run.spell)
}

#[test]
fn yusri_draws_for_each_won_flip_and_deals_two_for_each_lost_flip() {
    let mut run = yusri_attacks(3, &[true, false, false]);
    // CR 705.1: the controller chooses the number, then flips that many coins.
    assert_eq!(run.asked, vec![P0]);
    assert_eq!(run.flips, vec![true, false, false]);
    // One won flip: one card drawn (the instant stays in hand).
    assert_eq!(hand_size(&run.runner, P0), 2);
    // Two lost flips: 2 damage each to Yusri's controller, none to anyone else.
    assert_eq!(life(&run.runner, P0), 16);
    assert_eq!(life(&run.runner, P1), 20);
    assert_eq!(life(&run.runner, PlayerId(2)), 20);
    // Control: fewer than five wins grants no free casting.
    assert!(
        !cast_costly_insight(&mut run),
        "without five won flips the instant still costs {{4}}{{U}}"
    );
    assert_eq!(run.runner.state().objects[&run.spell].zone, Zone::Hand);
}

#[test]
fn yusri_two_won_flips_draw_two_and_deal_no_damage() {
    let mut run = yusri_attacks(2, &[true, true]);
    assert_eq!(run.flips, vec![true, true]);
    assert_eq!(hand_size(&run.runner, P0), 3);
    assert_eq!(life(&run.runner, P0), 20);
    assert!(!cast_costly_insight(&mut run));
}

#[test]
fn yusri_five_won_flips_let_you_cast_spells_from_hand_free_this_turn() {
    let mut run = yusri_attacks(5, &[true; 5]);
    assert_eq!(run.flips, vec![true; 5]);
    // Five cards drawn, no damage.
    assert_eq!(hand_size(&run.runner, P0), 6);
    assert_eq!(life(&run.runner, P0), 20);
    // CR 601.2b + CR 118.9: for the rest of the turn, spells from P0's hand
    // can be cast without paying their mana costs — the {4}{U} instant with
    // no mana at all, after the trigger has finished resolving.
    assert!(
        cast_costly_insight(&mut run),
        "five won flips must let the instant be cast for free"
    );
    act(&mut run.runner, GameAction::PassPriority);
    for _ in 0..4 {
        if run.runner.state().stack.is_empty() {
            break;
        }
        act(&mut run.runner, GameAction::PassPriority);
    }
    assert_eq!(run.runner.state().objects[&run.spell].zone, Zone::Graveyard);
    assert_eq!(hand_size(&run.runner, P0), 7, "the instant resolved: -1 +2");
}

#[test]
fn yusri_four_wins_out_of_five_grant_no_free_casting() {
    let mut run = yusri_attacks(5, &[true, true, true, true, false]);
    assert_eq!(hand_size(&run.runner, P0), 5);
    assert_eq!(life(&run.runner, P0), 18);
    assert!(
        !cast_costly_insight(&mut run),
        "four won flips are not five"
    );
}
