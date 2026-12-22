//! Cobertura (MEC, bloco mec23): custos de palavra-chave com parte não-mana.
//!
//! - **Shadowgrange Archfiend**: "Madness—{2}{B}, Pay 8 life." O custo de
//!   loucura era só mana, e a linha composta caía em `Unimplemented`. Agora o
//!   custo é um `AbilityCost`: a parte de mana vira o custo do feitiço
//!   (CR 601.2g) e a vida é paga junto (CR 601.2h, CR 119.4).
//! - **Escape Detection**: "Freerunning—Return a blue creature you control to
//!   its owner's hand." O custo de freerunning era só mana; agora é um
//!   `AbilityCost`, e um custo sem mana custa {0} de mana mais o devolver.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const SHADOWGRANGE_ARCHFIEND: &str = "When this creature enters, each opponent sacrifices a creature with the greatest power among creatures they control. You gain life equal to the greatest power among creatures sacrificed this way.\nMadness\u{2014}{2}{B}, Pay 8 life. (If you discard this card, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)";

fn give_mana(runner: &mut GameRunner, mana: &[ManaType]) {
    let pool = &mut runner.state_mut().players[0].mana_pool;
    for &m in mana {
        pool.add(ManaUnit::new(m, ObjectId(0), false, vec![]));
    }
}

/// Answers every prompt until the stack is empty and `card` has settled on the
/// battlefield or in the graveyard, taking the madness offer whenever the
/// engine lists it.
fn settle_madness(runner: &mut GameRunner, card: ObjectId) {
    for _ in 0..60 {
        let zone = runner.state().objects[&card].zone;
        let settled = runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. });
        if settled && matches!(zone, Zone::Battlefield | Zone::Graveyard) {
            return;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if let Some(cast) = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .cloned()
        {
            if runner.act(cast).is_ok() {
                continue;
            }
        }
        let next = if matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            GameAction::PassPriority
        } else {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: false }))
                .cloned()
                .or_else(|| actions.first().cloned())
                .expect("a legal answer to the prompt")
        };
        runner.act(next).expect("answer the prompt");
    }
    panic!("madness never settled: {:?}", runner.state().waiting_for);
}

struct ArchfiendOutcome {
    zone: Zone,
    life: i32,
    pool: usize,
    opponent_creatures: Vec<String>,
}

/// P0 (at `life`, with {B}{C}{C} floating) discards Shadowgrange Archfiend to
/// a "Discard a card." spell; P1 controls a 3/3 and a 1/1.
fn discard_archfiend(life: i32) -> ArchfiendOutcome {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Plains", "Plains", "Plains"]);
    scenario.with_library_top(P1, &["Plains", "Plains", "Plains"]);
    let archfiend = scenario
        .add_creature_to_hand(P0, "Shadowgrange Archfiend", 8, 4)
        .from_oracle_text_with_keywords(&["Madness"], SHADOWGRANGE_ARCHFIEND)
        .with_mana_cost(ManaCost::generic(7))
        .id();
    let discard = scenario
        .add_spell_to_hand_from_oracle(P0, "Discard Spell", false, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    scenario.add_creature(P1, "Big Bear", 3, 3);
    scenario.add_creature(P1, "Small Bear", 1, 1);
    let mut runner = scenario.build();
    runner.state_mut().players[0].life = life;
    give_mana(
        &mut runner,
        &[ManaType::Black, ManaType::Colorless, ManaType::Colorless],
    );
    runner.cast(discard).commit();
    settle_madness(&mut runner, archfiend);
    let state = runner.state();
    ArchfiendOutcome {
        zone: state.objects[&archfiend].zone,
        life: state.players[0].life,
        pool: state.players[0].mana_pool.units().count(),
        opponent_creatures: state
            .battlefield
            .iter()
            .filter_map(|id| state.objects.get(id))
            .filter(|o| o.controller == P1)
            .map(|o| o.name.clone())
            .collect(),
    }
}

/// CR 702.35a + CR 601.2h: discarded, the Archfiend is cast for {2}{B} and 8
/// life; it enters, the opponent sacrifices its 3/3 and P0 gains 3.
#[test]
fn shadowgrange_archfiend_is_cast_for_mana_and_eight_life_via_madness() {
    let out = discard_archfiend(20);
    assert_eq!(out.zone, Zone::Battlefield);
    assert_eq!(out.pool, 0, "the {{2}}{{B}} part is spent");
    assert_eq!(
        out.life,
        20 - 8 + 3,
        "8 life paid, 3 gained from the sacrifice"
    );
    assert_eq!(out.opponent_creatures, vec!["Small Bear".to_string()]);
}

/// Control (CR 119.4): at 7 life the "Pay 8 life" part can't be paid, so the
/// madness cast isn't available: the card goes to the graveyard, the mana stays
/// and no life changes hands.
#[test]
fn shadowgrange_archfiend_madness_needs_eight_life() {
    let out = discard_archfiend(7);
    assert_eq!(out.zone, Zone::Graveyard);
    assert_eq!(out.pool, 3);
    assert_eq!(out.life, 7);
    assert_eq!(out.opponent_creatures.len(), 2);
}

const ESCAPE_DETECTION: &str = "Freerunning\u{2014}Return a blue creature you control to its owner's hand. (You may cast this spell for its freerunning cost if you dealt combat damage to a player this turn with an Assassin or commander.)\nReturn target creature to its owner's hand.\nDraw a card.";

/// P0 has no mana, controls `own` (a 1/1 of `own_color`) and has dealt combat
/// damage with an Assassin this turn (CR 702.173a); P1 controls a 2/2.
fn escape_detection_board(own_color: ManaColor) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    scenario.with_library_top(P1, &["Island", "Island", "Island"]);
    let spell = scenario
        .add_spell_to_hand(P0, "Escape Detection", true)
        .from_oracle_text_with_keywords(&["Freerunning"], ESCAPE_DETECTION)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let own = scenario
        .add_creature(P0, "Own Creature", 1, 1)
        .with_color(vec![own_color])
        .id();
    let target = scenario.add_creature(P1, "Opposing Bear", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .assassin_or_commander_dealt_combat_damage_this_turn
        .insert(P0);
    (runner, spell, own, target)
}

/// CR 702.173a + CR 601.2h: with no mana at all, Escape Detection is cast for
/// its freerunning cost by returning P0's blue creature; it resolves, bouncing
/// the 2/2 and drawing a card.
#[test]
fn escape_detection_is_cast_by_returning_a_blue_creature() {
    let (mut runner, spell, own, target) = escape_detection_board(ManaColor::Blue);
    let hand_before = runner.state().players[0].hand.len();
    runner
        .cast(spell)
        .target_object(target)
        .pay_cost_with(&[own])
        .commit();
    runner.resolve_top();
    let state = runner.state();
    assert_eq!(state.objects[&own].zone, Zone::Hand, "the cost bounced it");
    assert_eq!(
        state.objects[&target].zone,
        Zone::Hand,
        "the effect bounced it"
    );
    assert_eq!(state.objects[&spell].zone, Zone::Graveyard);
    // -1 Escape Detection, +1 own creature, +1 drawn card.
    assert_eq!(state.players[0].hand.len(), hand_before + 1);
}

/// Control: with only a green creature the freerunning cost can't be paid, and
/// with no mana the printed {3} can't either, so Escape Detection is not a
/// legal cast.
#[test]
fn escape_detection_freerunning_needs_a_blue_creature() {
    let (runner, spell, own, _) = escape_detection_board(ManaColor::Green);
    let castable = engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == spell));
    assert!(!castable, "no legal way to pay for Escape Detection");
    assert_eq!(runner.state().objects[&own].zone, Zone::Battlefield);
}
