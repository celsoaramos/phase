//! Cobertura (faixa A, bloco jog2): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

/// Passes priority and answers every optional prompt with `accept(player)`
/// until the stack is empty. Returns the players that were offered a choice,
/// in order.
fn drive(runner: &mut GameRunner, accept: &dyn Fn(PlayerId) -> bool) -> Vec<PlayerId> {
    let mut offered = Vec::new();
    for _ in 0..200 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                runner
                    .act(GameAction::PassPriority)
                    .expect("passar prioridade");
            }
            WaitingFor::OptionalEffectChoice { player, .. }
            | WaitingFor::OpponentMayChoice { player, .. } => {
                offered.push(player);
                runner
                    .act(GameAction::DecideOptionalEffect {
                        accept: accept(player),
                    })
                    .expect("responder à oferta");
            }
            other => panic!("prompt inesperado: {other:?}"),
        }
    }
    panic!("a pilha não esvaziou");
}

// ---------------------------------------------------------------------------
// Tempt with Mayhem
// ---------------------------------------------------------------------------

const TEMPT_WITH_MAYHEM: &str = "Tempting offer — Choose target instant or sorcery spell. Each opponent may copy that spell and may choose new targets for the copy they control. You copy that spell once plus an additional time for each opponent who copied the spell this way. You may choose new targets for the copies you control.";

/// Constructed untargeted instant: whoever controls a copy gains the life, so
/// each player's total counts the copies that player controlled.
const TONIC: &str = "You gain 3 life.";

/// Three players. P0 casts the tonic, then Tempt with Mayhem targeting it.
/// Returns the life totals of P0, P1 and P2 once everything resolved, after
/// checking that each opponent was offered the copy exactly once.
fn tempt_with_mayhem(accept: &dyn Fn(PlayerId) -> bool) -> [i32; 3] {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let tonic = scenario
        .add_spell_to_hand_from_oracle(P0, "Test Tonic", true, TONIC)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let tempt = scenario
        .add_spell_to_hand_from_oracle(P0, "Tempt with Mayhem", true, TEMPT_WITH_MAYHEM)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(tonic).commit();
    runner.cast(tempt).target_objects(&[tonic]).commit();
    let offered = drive(&mut runner, accept);
    assert_eq!(offered, vec![P1, P2], "cada oponente recebe a oferta");
    let state = runner.state();
    [P0, P1, P2].map(|player| state.players[player.0 as usize].life)
}

/// CR 707.10 + CR 608.2c: both opponents copy, so P0 copies 1 + 2 = 3 times.
/// P0: original + 3 copies = 12 life; each opponent: their own copy = 3 life.
#[test]
fn tempt_with_mayhem_both_opponents_copy() {
    assert_eq!(tempt_with_mayhem(&|_| true), [32, 23, 23]);
}

/// Only P1 copies: P0 copies 1 + 1 = 2 times (original + 2 copies = 9 life).
#[test]
fn tempt_with_mayhem_one_opponent_copies() {
    assert_eq!(tempt_with_mayhem(&|player| player == P1), [29, 23, 20]);
}

/// Control: no opponent copies, so P0 still copies the spell once
/// (original + 1 copy = 6 life) and nobody else gains life.
#[test]
fn tempt_with_mayhem_no_opponent_copies_still_copies_once() {
    assert_eq!(tempt_with_mayhem(&|_| false), [26, 20, 20]);
}

const SHOCK: &str = "Shock deals 2 damage to any target.";

/// CR 707.10c: "may choose new targets for the copy they control" — the
/// opponent who copies Shock (aimed at that opponent) answers its own retarget
/// prompt and sends the copy at P0; P0 keeps the targets of its two copies.
#[test]
fn tempt_with_mayhem_opponent_retargets_its_copy() {
    use engine::types::ability::TargetRef;

    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let tempt = scenario
        .add_spell_to_hand_from_oracle(P0, "Tempt with Mayhem", true, TEMPT_WITH_MAYHEM)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(shock).target_players(&[P1]).commit();
    runner.cast(tempt).target_objects(&[shock]).commit();

    let mut retarget_prompts = Vec::new();
    for _ in 0..200 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. }
            | WaitingFor::OpponentMayChoice { player, .. } => GameAction::DecideOptionalEffect {
                accept: player == P1,
            },
            WaitingFor::CopyRetarget { player, .. } => {
                retarget_prompts.push(player);
                if player == P1 {
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(P0)),
                    }
                } else {
                    GameAction::KeepAllCopyTargets
                }
            }
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert!(runner.state().stack.is_empty(), "a pilha esvaziou");
    assert_eq!(
        retarget_prompts,
        vec![P1, P0, P0],
        "P1 redireciona a cópia dela; P0 decide nas duas cópias dele"
    );
    let life = |player: PlayerId| runner.state().players[player.0 as usize].life;
    assert_eq!(life(P0), 18, "a cópia de P1 foi redirecionada para P0");
    assert_eq!(life(P1), 14, "o Shock original e as duas cópias de P0");
    assert_eq!(life(P2), 20);
}

// ---------------------------------------------------------------------------
// Starving Revenant
// ---------------------------------------------------------------------------

const STARVING_REVENANT: &str = "When this creature enters, surveil 2. Then for each card you put on top of your library, you draw a card and you lose 3 life.\nDescend 8 — Whenever you draw a card, if there are eight or more permanent cards in your graveyard, target opponent loses 1 life and you gain 1 life.";

/// Casts Starving Revenant with `library` (top first) and keeps on top the
/// looked-at cards named in `keep` when the surveil asks. Returns the names of
/// the cards drawn by the ability, P0's life and P0's graveyard size.
fn starving_revenant(library: &[&str], keep: &[&str]) -> (Vec<String>, i32, usize) {
    use engine::types::identifiers::ObjectId;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, library);
    scenario.with_library_top(P1, &["Fundo C", "Fundo D"]);
    let revenant = scenario
        .add_creature_to_hand_from_oracle(P0, "Starving Revenant", 4, 4, STARVING_REVENANT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    let hand_before: Vec<ObjectId> = runner.state().players[0].hand.iter().copied().collect();
    runner.cast(revenant).commit();
    let mut surveilled = false;
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::SurveilChoice { cards, .. } => {
                surveilled = true;
                let kept: Vec<ObjectId> = cards
                    .iter()
                    .copied()
                    .filter(|id| keep.contains(&runner.state().objects[id].name.as_str()))
                    .collect();
                GameAction::SelectCards { cards: kept }
            }
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert!(surveilled, "a vidência pediu a escolha");
    let state = runner.state();
    let drawn = state.players[0]
        .hand
        .iter()
        .filter(|id| !hand_before.contains(id) && **id != revenant)
        .map(|id| state.objects[id].name.clone())
        .collect();
    (
        drawn,
        state.players[0].life,
        state.players[0].graveyard.len(),
    )
}

/// CR 701.25a + CR 608.2c: both looked-at cards stay on top, so P0 draws
/// both and loses 3 life twice.
#[test]
fn starving_revenant_keeps_both_on_top_draws_two() {
    let (drawn, life, graveyard) = starving_revenant(&["A", "B", "C", "D"], &["A", "B"]);
    assert_eq!(drawn.len(), 2, "{drawn:?}");
    assert!(drawn.contains(&"A".to_string()) && drawn.contains(&"B".to_string()));
    assert_eq!(life, 14);
    assert_eq!(graveyard, 0);
}

/// One card to the graveyard, one on top: one draw (the kept card), 3 life.
#[test]
fn starving_revenant_keeps_one_on_top_draws_one() {
    let (drawn, life, graveyard) = starving_revenant(&["A", "B", "C", "D"], &["B"]);
    assert_eq!(drawn, vec!["B".to_string()]);
    assert_eq!(life, 17);
    assert_eq!(graveyard, 1);
}

/// Control: both cards to the graveyard — nothing was put on top, so no draw
/// and no life loss.
#[test]
fn starving_revenant_keeps_none_draws_nothing() {
    let (drawn, life, graveyard) = starving_revenant(&["A", "B", "C", "D"], &[]);
    assert!(drawn.is_empty(), "{drawn:?}");
    assert_eq!(life, 20);
    assert_eq!(graveyard, 2);
}

/// CR 701.25a: with one card in the library only one is looked at; keeping it
/// is one card put on top (not the instructed 2).
#[test]
fn starving_revenant_short_library_counts_the_card_actually_kept() {
    let (drawn, life, _) = starving_revenant(&["A"], &["A"]);
    assert_eq!(drawn, vec!["A".to_string()]);
    assert_eq!(life, 17);
}

// ---------------------------------------------------------------------------
// Chandra, Bold Pyromancer
// ---------------------------------------------------------------------------

const CHANDRA_BOLD_PYROMANCER: &str = "+1: Add {R}{R}. Chandra deals 2 damage to target player.\n\u{2212}3: Chandra deals 3 damage to target creature or planeswalker.\n\u{2212}7: Chandra deals 10 damage to target player and each creature and planeswalker they control.";

/// P0 activates the −7 targeting `victim`. Each player controls a 4/4 and a
/// planeswalker with 12 loyalty. Returns (life of P0, life of P1, P0's 4/4 on
/// the battlefield, P1's 4/4 on the battlefield, P0's walker loyalty, P1's
/// walker loyalty).
fn chandra_ultimate(victim: PlayerId) -> (i32, i32, bool, bool, Option<u32>, Option<u32>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chandra = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Chandra, Bold Pyromancer",
            "Chandra",
            8,
            CHANDRA_BOLD_PYROMANCER,
        )
        .id();
    let mine = scenario.add_creature(P0, "Mine", 4, 4).id();
    let theirs = scenario.add_creature(P1, "Theirs", 4, 4).id();
    let my_walker = scenario
        .add_planeswalker_from_oracle(P0, "My Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let their_walker = scenario
        .add_planeswalker_from_oracle(P1, "Their Walker", "Test", 12, "+1: You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    let ultimate = runner.state().objects[&chandra]
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, a)| matches!(a.kind, engine::types::ability::AbilityKind::Activated))
        .map(|(i, _)| i)
        .nth(2)
        .expect("Chandra has three loyalty abilities");
    runner
        .activate(chandra, ultimate)
        .target_player(victim)
        .resolve();
    drive(&mut runner, &|_| true);
    let state = runner.state();
    (
        state.players[0].life,
        state.players[1].life,
        state.battlefield.contains(&mine),
        state.battlefield.contains(&theirs),
        state.objects.get(&my_walker).and_then(|o| o.loyalty),
        state.objects.get(&their_walker).and_then(|o| o.loyalty),
    )
}

/// CR 120.3: 10 damage to the targeted opponent, and to each creature and
/// planeswalker that player controls; nothing of the controller's is hit.
#[test]
fn chandra_bold_pyromancer_ultimate_hits_the_player_and_their_permanents() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker) = chandra_ultimate(P1);
    assert_eq!(their_life, 10);
    assert_eq!(my_life, 20);
    assert!(!theirs, "their 4/4 takes 10 damage and dies");
    assert!(mine, "Chandra's controller's creature is spared");
    assert_eq!(their_walker, Some(2), "12 loyalty minus 10 damage");
    assert_eq!(my_walker, Some(12));
}

/// Control: aimed at its own controller, the population follows the target —
/// the controller's permanents are hit and the opponent's are spared.
#[test]
fn chandra_bold_pyromancer_ultimate_population_follows_the_target() {
    let (my_life, their_life, mine, theirs, my_walker, their_walker) = chandra_ultimate(P0);
    assert_eq!(my_life, 10);
    assert_eq!(their_life, 20);
    assert!(!mine);
    assert!(theirs);
    assert_eq!(my_walker, Some(2));
    assert_eq!(their_walker, Some(12));
}

// ---------------------------------------------------------------------------
// Cerebral Eruption
// ---------------------------------------------------------------------------

const CEREBRAL_ERUPTION: &str = "Target opponent reveals the top card of their library. Cerebral Eruption deals damage equal to the revealed card's mana value to that player and each creature that player controls. If a land card is revealed this way, return Cerebral Eruption to its owner's hand.";

struct EruptionOutcome {
    my_life: i32,
    their_life: i32,
    mine_alive: bool,
    their_small_alive: bool,
    their_big_alive: bool,
    eruption_in_hand: bool,
}

/// P0 casts Cerebral Eruption at P1, whose library top is `top`. P0 controls a
/// 2/2; P1 controls a 3/3 and a 4/4.
fn cerebral_eruption(top_is_land: bool) -> EruptionOutcome {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if top_is_land {
        scenario.add_land_to_library_top(P1, "Revealed Land");
    } else {
        scenario
            .add_creature_to_library_top(P1, "Revealed Three", 1, 1)
            .with_mana_cost(ManaCost::generic(3));
    }
    scenario.with_library_top(P0, &["Fundo A"]);
    let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
    let small = scenario.add_creature(P1, "Small", 3, 3).id();
    let big = scenario.add_creature(P1, "Big", 4, 4).id();
    let eruption = scenario
        .add_spell_to_hand_from_oracle(P0, "Cerebral Eruption", false, CEREBRAL_ERUPTION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(eruption).target_player(P1).resolve();
    drive(&mut runner, &|_| true);
    let state = runner.state();
    EruptionOutcome {
        my_life: state.players[0].life,
        their_life: state.players[1].life,
        mine_alive: state.battlefield.contains(&mine),
        their_small_alive: state.battlefield.contains(&small),
        their_big_alive: state.battlefield.contains(&big),
        eruption_in_hand: state.players[0].hand.contains(&eruption),
    }
}

/// CR 120.3 + CR 608.2c: a revealed card with mana value 3 — 3 damage to the
/// opponent and to each creature they control, none to the caster's creature;
/// not a land, so the sorcery stays in the graveyard.
#[test]
fn cerebral_eruption_deals_the_revealed_mana_value_to_the_player_and_their_creatures() {
    let out = cerebral_eruption(false);
    assert_eq!(out.their_life, 17);
    assert_eq!(out.my_life, 20);
    assert!(!out.their_small_alive, "the 3/3 takes 3 and dies");
    assert!(out.their_big_alive, "the 4/4 survives 3 damage");
    assert!(
        out.mine_alive,
        "the caster's creature is not in the audience"
    );
    assert!(!out.eruption_in_hand);
}

/// Control: a land (mana value 0) deals nothing, and returns the sorcery to
/// its owner's hand.
#[test]
fn cerebral_eruption_revealing_a_land_deals_nothing_and_returns_to_hand() {
    let out = cerebral_eruption(true);
    assert_eq!(out.their_life, 20);
    assert!(out.their_small_alive && out.their_big_alive && out.mine_alive);
    assert!(out.eruption_in_hand);
}

// ---------------------------------------------------------------------------
// Last One Standing
// ---------------------------------------------------------------------------

const LAST_ONE_STANDING: &str = "Choose a creature at random, then destroy the rest.";

/// P0 casts Last One Standing with `mine` creatures of its own and `theirs`
/// of P1's on the battlefield. Returns how many of those creatures survive.
fn last_one_standing(mine: usize, theirs: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut creatures = Vec::new();
    for i in 0..mine {
        creatures.push(scenario.add_creature(P0, &format!("Mine {i}"), 2, 2).id());
    }
    for i in 0..theirs {
        creatures.push(scenario.add_creature(P1, &format!("Theirs {i}"), 2, 2).id());
    }
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Last One Standing", false, LAST_ONE_STANDING)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    // CR 701.8a: no player chooses — `drive` panics on any choice prompt.
    drive(&mut runner, &|_| true);
    creatures
        .iter()
        .filter(|id| runner.state().battlefield.contains(id))
        .count()
}

/// Exactly one creature, picked at random from every creature on the
/// battlefield, survives; the rest are destroyed.
#[test]
fn last_one_standing_leaves_exactly_one_creature() {
    assert_eq!(last_one_standing(2, 3), 1);
}

/// Control: a lone creature is the one picked, so nothing is destroyed.
#[test]
fn last_one_standing_spares_a_lone_creature() {
    assert_eq!(last_one_standing(0, 1), 1);
}
