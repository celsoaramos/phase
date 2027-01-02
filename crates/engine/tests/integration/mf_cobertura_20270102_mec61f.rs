//! Cobertura 02/01, faixa C, bloco mec61: Sen Triplets — na manutenção o alvo
//! não conjura nem ativa, joga com a mão revelada, e você joga terrenos e
//! conjura mágicas da mão dele até o fim do turno. Cada teste joga a carta pelo
//! motor com o texto Oracle verbatim, em mesa de 3.

use engine::game::derived::continuously_revealed_cards;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

const SEN_TRIPLETS: &str = "At the beginning of your upkeep, choose target opponent. This turn, that player can't cast spells or activate abilities and plays with their hand revealed. You may play lands and cast spells from that player's hand this turn.";

fn give_mana(runner: &mut GameRunner, player: PlayerId, n: usize) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
}

/// Answers the upkeep trigger's target with P1 and any other prompt with the
/// first legal action.
fn answer(runner: &mut GameRunner) {
    let action = match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
            target: Some(TargetRef::Player(P1)),
        },
        WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
            attacks: vec![],
            bands: vec![],
        },
        WaitingFor::Priority { .. } => GameAction::PassPriority,
        _ => engine::ai_support::legal_actions(runner.state())
            .into_iter()
            .next()
            .expect("a legal answer"),
    };
    runner.act(action).expect("answer");
}

fn advance_to(runner: &mut GameRunner, turn: u32, phase: Phase) {
    for _ in 0..200 {
        let state = runner.state();
        if state.turn_number >= turn
            && state.phase == phase
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        answer(runner);
    }
    panic!("did not reach turn {turn} {phase:?}");
}

/// Passes priority until `player` holds it.
fn priority_to(runner: &mut GameRunner, player: PlayerId) {
    for _ in 0..12 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { player: p } if p == player) {
            return;
        }
        answer(runner);
    }
    panic!("{player:?} never received priority");
}

/// The objects the priority holder's legal actions cast, play or activate.
fn acted_on(runner: &GameRunner) -> Vec<ObjectId> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .filter_map(|action| match action {
            GameAction::CastSpell { object_id, .. } | GameAction::PlayLand { object_id, .. } => {
                Some(object_id)
            }
            GameAction::ActivateAbility { source_id, .. } => Some(source_id),
            _ => None,
        })
        .collect()
}

struct Table {
    runner: GameRunner,
    their_spell: ObjectId,
    their_instant: ObjectId,
    their_land: ObjectId,
    their_relic: ObjectId,
    bystander_instant: ObjectId,
    bystander_land: ObjectId,
}

/// P0 controls Sen Triplets (or not), P1 and P2 each hold a sorcery-speed
/// card, an instant and a land; P1 also controls an artifact with a tap
/// ability. The game runs from P2's end step into P0's upkeep (turn 2).
fn table(with_triplets: bool) -> Table {
    let mut s = GameScenario::new_n_player(3, 29);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E", "F"]);
    }
    if with_triplets {
        s.add_creature_from_oracle(P0, "Sen Triplets", 3, 3, SEN_TRIPLETS);
    }
    let their_spell = s
        .add_spell_to_hand_from_oracle(P1, "Their Balm", false, "You gain 2 life.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let their_instant = s
        .add_spell_to_hand_from_oracle(P1, "Their Tonic", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let their_land = s.add_land_to_hand(P1, "Their Field").id();
    let their_relic = s
        .add_artifact_from_oracle(P1, "Their Relic", "{T}: You gain 1 life.")
        .id();
    let bystander_instant = s
        .add_spell_to_hand_from_oracle(P2, "Bystander Tonic", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let bystander_land = s.add_land_to_hand(P2, "Bystander Field").id();
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.turn_number = 1;
        state.active_player = P2;
        state.phase = Phase::End;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
    }
    advance_to(&mut runner, 2, Phase::PreCombatMain);
    Table {
        runner,
        their_spell,
        their_instant,
        their_land,
        their_relic,
        bystander_instant,
        bystander_land,
    }
}

/// CR 400.2: the chosen opponent's hand is revealed for the turn; the other
/// opponent's hand stays hidden.
#[test]
fn sen_triplets_reveals_only_the_chosen_opponents_hand() {
    let t = table(true);
    let revealed = continuously_revealed_cards(t.runner.state());
    for id in [t.their_spell, t.their_instant, t.their_land] {
        assert!(revealed.contains(&id), "P1's hand card {id:?} is revealed");
    }
    for id in [t.bystander_instant, t.bystander_land] {
        assert!(
            !revealed.contains(&id),
            "P2's hand card {id:?} stays hidden"
        );
    }

    let control = table(false);
    assert!(continuously_revealed_cards(control.runner.state()).is_empty());
}

/// CR 305.1 + CR 601.2a: P0 may play a land and cast a spell from P1's hand,
/// never from P2's; the land enters under P0's control and the spell is P0's.
#[test]
fn sen_triplets_plays_a_land_and_casts_a_spell_from_the_chosen_hand() {
    let mut t = table(true);
    let runner = &mut t.runner;
    give_mana(runner, P0, 1);
    let offered = acted_on(runner);
    assert!(
        offered.contains(&t.their_spell),
        "P1's sorcery is castable by P0"
    );
    assert!(
        offered.contains(&t.their_land),
        "P1's land is playable by P0"
    );
    assert!(
        !offered.contains(&t.bystander_instant),
        "P2's hand stays closed"
    );
    assert!(
        !offered.contains(&t.bystander_land),
        "P2's hand stays closed"
    );

    let land_card = runner.state().objects[&t.their_land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: t.their_land,
            card_id: land_card,
        })
        .expect("play P1's land");
    let land = &runner.state().objects[&t.their_land];
    assert_eq!(land.zone, Zone::Battlefield);
    assert_eq!(land.controller, P0, "the played land is P0's to control");
    assert_eq!(land.owner, P1);

    let spell_card = runner.state().objects[&t.their_spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: t.their_spell,
            card_id: spell_card,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast P1's sorcery");
    assert_eq!(runner.state().objects[&t.their_spell].controller, P0);
    advance_to(runner, 2, Phase::PreCombatMain);
    assert_eq!(runner.life(P0), 22, "P0 controlled the spell and gained 2");
    assert_eq!(runner.life(P1), 20);
    assert_eq!(runner.state().objects[&t.their_spell].zone, Zone::Graveyard);
    assert!(runner.state().players[1].graveyard.contains(&t.their_spell));

    let mut control = table(false);
    give_mana(&mut control.runner, P0, 1);
    let offered = acted_on(&control.runner);
    assert!(!offered.contains(&control.their_spell));
    assert!(!offered.contains(&control.their_land));
}

/// CR 101.2 + CR 602.5: while P0's spell is on the stack, P1 can neither cast
/// its instant nor activate its artifact; P2 can still cast its own instant.
#[test]
fn sen_triplets_stops_the_chosen_opponent_casting_and_activating() {
    let mut t = table(true);
    let runner = &mut t.runner;
    give_mana(runner, P0, 1);
    let spell_card = runner.state().objects[&t.their_spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: t.their_spell,
            card_id: spell_card,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast P1's sorcery");
    priority_to(runner, P1);
    give_mana(runner, P1, 1);
    let offered = acted_on(runner);
    assert!(!offered.contains(&t.their_instant), "P1 can't cast spells");
    assert!(
        !offered.contains(&t.their_relic),
        "P1 can't activate abilities"
    );
    priority_to(runner, P2);
    give_mana(runner, P2, 1);
    assert!(
        acted_on(runner).contains(&t.bystander_instant),
        "P2 is not the chosen opponent"
    );

    let mut control = table(false);
    let runner = &mut control.runner;
    runner.act(GameAction::PassPriority).expect("pass");
    priority_to(runner, P1);
    give_mana(runner, P1, 1);
    let offered = acted_on(runner);
    assert!(offered.contains(&control.their_instant));
    assert!(offered.contains(&control.their_relic));
}

/// CR 611.2a + CR 514.2: every part ends with the turn — on P1's own turn its
/// hand is hidden again and P0 can no longer reach into it.
#[test]
fn sen_triplets_effects_end_with_the_turn() {
    let mut t = table(true);
    advance_to(&mut t.runner, 3, Phase::PreCombatMain);
    assert_eq!(t.runner.state().active_player, P1);
    let revealed = continuously_revealed_cards(t.runner.state());
    assert!(!revealed.contains(&t.their_spell));
    let castable = engine::game::casting::spell_objects_available_to_cast(t.runner.state(), P0);
    assert!(!castable.contains(&t.their_spell));
    give_mana(&mut t.runner, P1, 1);
    let offered = acted_on(&t.runner);
    assert!(
        offered.contains(&t.their_spell),
        "P1 casts its own sorcery again"
    );
    assert!(offered.contains(&t.their_relic), "P1 activates again");
}
