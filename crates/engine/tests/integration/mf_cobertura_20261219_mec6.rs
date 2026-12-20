//! Cobertura do motor, bloco mec6 (sessão manual de 19/12/2026): cartas
//! pesadas que ficaram bloqueadas. Cada correção tem um teste que joga a carta
//! e um caso de controle. Os lances de moeda usam o RNG semeado do jogo, fixado
//! depois que a mágica está na pilha.
#![allow(dead_code, unused_imports)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::{GameRng, RandomDraw, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use rand::Rng;

// ── Fiery Gambit ────────────────────────────────────────────────────────────

const FIERY_GAMBIT: &str = "Flip a coin until you lose a flip or choose to stop flipping. If you lose a flip, Fiery Gambit has no effect. If you win one or more flips, Fiery Gambit deals 3 damage to target creature. If you win two or more flips, Fiery Gambit deals 6 damage to each opponent. If you win three or more flips, draw nine cards and untap all lands you control.";

const W: bool = true;
const L: bool = false;

/// Fixa os próximos `outcomes.len()` lances de moeda.
fn pin(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000u64)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("uma semente com a sequência pedida");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

struct GambitResult {
    flips: Vec<bool>,
    continue_prompts: usize,
    creature_in_play: bool,
    p1_life: i32,
    p0_hand: usize,
    lands_tapped: usize,
}

/// Conjura Fiery Gambit mirando a criatura de P1, fixa `outcomes` e responde a
/// cada "continuar lançando?" com sim até `stop_after_wins` vitórias.
fn play_gambit(outcomes: &[bool], stop_after_wins: usize) -> GambitResult {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let library: Vec<&str> = vec!["Island"; 12];
    s.with_library_top(P0, &library);
    s.with_library_top(P1, &library);
    let gambit = s
        .add_spell_to_hand_from_oracle(P0, "Fiery Gambit", false, FIERY_GAMBIT)
        .id();
    let creature = s.add_creature(P1, "Hill Giant", 3, 3).id();
    let lands = [
        s.add_basic_land(P0, ManaColor::Red),
        s.add_basic_land(P0, ManaColor::Red),
    ];
    let mut runner = s.build();
    for land in lands {
        runner.state_mut().objects.get_mut(&land).unwrap().tapped = true;
    }
    let card_id = runner.state().objects[&gambit].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: gambit,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("Fiery Gambit é conjurada");
    let hand_after_cast = runner.state().players[0].hand.len();
    let mut pinned = false;
    let mut flips = Vec::new();
    let mut continue_prompts = 0;
    for _ in 0..80 {
        let state = runner.state();
        let waiting = state.waiting_for.clone();
        if !pinned && !state.stack.is_empty() {
            pin(&mut runner, outcomes);
            pinned = true;
            continue;
        }
        let action = match waiting {
            WaitingFor::GameOver { .. } => break,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::CoinFlipContinueChoice {
                player,
                wins_so_far,
                ..
            } => {
                assert_eq!(player, P0, "quem lança escolhe se continua");
                continue_prompts += 1;
                GameAction::DecideOptionalEffect {
                    accept: (wins_so_far as usize) < stop_after_wins,
                }
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::ChooseTarget { target: Some(TargetRef::Object(o)) } if *o == creature)
                            || matches!(a, GameAction::SelectTargets { targets } if targets == &vec![TargetRef::Object(creature)])
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação legal em {waiting:?}"))
            }
        };
        let result = runner.act(action).expect("a ação é aceita");
        for event in result.events {
            if let GameEvent::CoinFlipped { won, .. } = event {
                flips.push(won);
            }
        }
    }
    assert!(pinned, "a mágica chegou à pilha");
    let state = runner.state();
    GambitResult {
        flips,
        continue_prompts,
        creature_in_play: state
            .objects
            .get(&creature)
            .is_some_and(|o| o.zone == Zone::Battlefield),
        p1_life: state.players[1].life,
        p0_hand: state.players[0].hand.len() - hand_after_cast,
        lands_tapped: lands
            .iter()
            .filter(|land| state.objects[land].tapped)
            .count(),
    }
}

#[test]
fn fiery_gambit_stopping_after_one_win_deals_three_to_the_creature() {
    let r = play_gambit(&[W, W, W], 1);
    assert_eq!(r.flips, vec![W], "parou depois do primeiro lance");
    assert_eq!(r.continue_prompts, 1);
    assert!(!r.creature_in_play, "3 de dano na criatura 3/3");
    assert_eq!(r.p1_life, 20, "uma vitória não causa dano ao oponente");
    assert_eq!(r.p0_hand, 0);
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_three_wins_deals_damage_draws_nine_and_untaps_lands() {
    let r = play_gambit(&[W, W, W, W], 3);
    assert_eq!(r.flips, vec![W, W, W]);
    assert_eq!(r.continue_prompts, 3, "uma escolha depois de cada vitória");
    assert!(!r.creature_in_play);
    assert_eq!(r.p1_life, 14, "6 de dano em cada oponente");
    assert_eq!(r.p0_hand, 9, "compra nove cards");
    assert_eq!(r.lands_tapped, 0, "desvira todos os terrenos");
}

#[test]
fn fiery_gambit_two_wins_hits_the_creature_and_the_opponent_only() {
    let r = play_gambit(&[W, W, W], 2);
    assert_eq!(r.flips, vec![W, W]);
    assert!(!r.creature_in_play);
    assert_eq!(r.p1_life, 14);
    assert_eq!(r.p0_hand, 0, "duas vitórias não compram");
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_losing_a_flip_after_wins_has_no_effect() {
    let r = play_gambit(&[W, W, L], 5);
    assert_eq!(
        r.flips,
        vec![W, W, L],
        "o lance perdido encerra a sequência"
    );
    assert_eq!(r.continue_prompts, 2);
    assert!(r.creature_in_play, "perder um lance anula a mágica");
    assert_eq!(r.p1_life, 20);
    assert_eq!(r.p0_hand, 0);
    assert_eq!(r.lands_tapped, 2);
}

#[test]
fn fiery_gambit_losing_the_first_flip_offers_no_choice_and_does_nothing() {
    let r = play_gambit(&[L], 5);
    assert_eq!(r.flips, vec![L]);
    assert_eq!(r.continue_prompts, 0);
    assert!(r.creature_in_play);
    assert_eq!(r.p1_life, 20);
}
